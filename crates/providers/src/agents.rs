//! OpenCode, Cursor and Antigravity: how each one runs with its tools off, away from the person's
//! own configuration (hooks, plugins, MCP servers, rules), the prompt on stdin and never in argv.
//!
//! Checked on 2026-12-22 with opencode 2.5.1, cursor-agent 2026.12.15 and agy 1.6.1, by asking each
//! to read, search, write, run a command, fetch a page and search the web beside a bait file:
//! OpenCode and Antigravity had no such tool, Cursor refused every one. `real_tools_stay_off`
//! (ignored test) repeats it.

use crate::cli::{cap, classify_failure, isolated_dir};
use crate::{AUTO_MODEL, ProviderKind};
use ibid_core::ports::StructurerError;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

const SYSTEM_PROMPT: &str =
    "Você é um assistente que só converte texto em JSON. Responda apenas com o JSON pedido.";
const AGENT: &str = "ibid";

pub(crate) type Env = Vec<(&'static str, OsString)>;

/// The permission rules are the second lock: the `ibid` agent already has no tools.
fn opencode_config() -> String {
    let deny = json!([{ "action": "*", "resource": "*", "effect": "deny" }]);
    json!({
        "permissions": deny,
        "agents": { AGENT: { "mode": "primary", "system": SYSTEM_PROMPT, "permissions": deny } },
    })
    .to_string()
}

const CURSOR_CONFIG: &str = r#"{"version":1,"editor":{"vimMode":false},"permissions":{"allow":[],"deny":["Shell(*)","Shell(**)","Read(**)","Write(**)","WebFetch(*)","Mcp(*:*)"]}}"#;

const AGY_AGENT: &str = "---\nname: ibid\ndescription: Turns text into JSON\ntools: []\nexcludeDefaultComponents: true\n---\n";
/// Denies hold even if the agent file stops being read.
const AGY_SETTINGS: &str = r#"{"permissions":{"allow":[],"ask":[],"deny":["read_file(*)","write_file(*)","read_url(*)","execute_url(*)","download_url(*)","command(*)","mcp(*)"]}}"#;

fn failed(e: std::io::Error) -> StructurerError {
    StructurerError::Failed(cap(&e.to_string()))
}

/// Replaces the file whole, so a call running beside this one never reads half of it.
fn put(dir: &Path, name: &str, text: &str) -> Result<(), StructurerError> {
    std::fs::create_dir_all(dir).map_err(failed)?;
    let mut f = tempfile::NamedTempFile::new_in(dir).map_err(failed)?;
    std::io::Write::write_all(&mut f, text.as_bytes()).map_err(failed)?;
    f.persist(dir.join(name)).map_err(|e| failed(e.error))?;
    Ok(())
}

/// The folders and variables of one program: the call and the list of models use the same.
pub(crate) struct Place {
    pub cwd: PathBuf,
    pub env: Env,
}

/// Prepares the isolated folders of `kind`. The login stays reachable: OpenCode keeps it in its
/// data folder, Cursor in `XDG_CONFIG_HOME`, Antigravity in the system's keyring.
pub(crate) fn place(kind: ProviderKind) -> Result<Place, StructurerError> {
    let base = isolated_dir()?.join(kind.name());
    let (cwd, home) = (base.join("cwd"), base.join("home"));
    std::fs::create_dir_all(&cwd).map_err(failed)?;
    std::fs::create_dir_all(&home).map_err(failed)?;
    let env: Env = match kind {
        ProviderKind::Claude => vec![],
        ProviderKind::OpenCode => vec![
            ("XDG_CONFIG_HOME", home.into()),
            ("OPENCODE_CONFIG_CONTENT", opencode_config().into()),
            ("OPENCODE_CONFIG_PROJECT_DISABLE", "1".into()),
            ("OPENCODE_DISABLE_CLAUDE_CODE", "1".into()),
            ("OPENCODE_DISABLE_AUTOUPDATE", "1".into()),
        ],
        ProviderKind::Cursor => {
            // The configuration folder also gets the chats: they go away with it.
            let config = base.join("config");
            put(&config, "cli-config.json", CURSOR_CONFIG)?;
            let login = std::env::var_os("XDG_CONFIG_HOME")
                .filter(|v| !v.is_empty())
                .or_else(|| {
                    std::env::var_os("HOME").map(|h| Path::new(&h).join(".config").into_os_string())
                });
            let mut env: Env = vec![("HOME", home.into()), ("CURSOR_CONFIG_DIR", config.into())];
            env.extend(login.map(|l| ("XDG_CONFIG_HOME", l)));
            env
        }
        ProviderKind::Antigravity => {
            put(
                &home.join(".gemini/config/agents"),
                "ibid.md",
                &format!("{AGY_AGENT}{SYSTEM_PROMPT}\n"),
            )?;
            vec![("HOME", home.into())]
        }
    };
    Ok(Place { cwd, env })
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| a.to_string()).collect()
}

/// The arguments of one call. `AUTO_MODEL` leaves the choice to the program.
pub(crate) fn args(kind: ProviderKind, model: &str) -> Vec<String> {
    let mut a = match kind {
        ProviderKind::Claude => return crate::claude::claude_args(model),
        // --standalone: the shared background server would not read our configuration.
        ProviderKind::OpenCode => strings(&[
            "run",
            "--standalone",
            "--agent",
            AGENT,
            "--archived",
            "--format",
            "json",
        ]),
        ProviderKind::Cursor => {
            strings(&["-p", "--mode", "ask", "--trust", "--output-format", "json"])
        }
        ProviderKind::Antigravity => strings(&[
            "--no-server",
            "--disable-slash-commands",
            "--agent",
            AGENT,
            "--settings",
            AGY_SETTINGS,
            "--sandbox",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            // `--print` wants a value; with stream-json the prompt comes from stdin.
            "--print",
            "",
        ]),
    };
    if model != AUTO_MODEL {
        a.extend(strings(&["--model", model]));
    }
    a
}

pub(crate) fn stdin(kind: ProviderKind, prompt: &str) -> String {
    match kind {
        ProviderKind::Antigravity => format!(
            "{}\n",
            json!({ "event": "user", "message": { "content": prompt } })
        ),
        _ => prompt.to_string(),
    }
}

fn lines(stdout: &str) -> impl DoubleEndedIterator<Item = Value> {
    stdout.lines().filter_map(|l| serde_json::from_str(l).ok())
}

fn text_of(v: &Value) -> Option<&str> {
    v.as_str().filter(|t| !t.trim().is_empty())
}

/// The answer in `stdout`, or why there is none. `None`: nothing the program is known to say.
pub(crate) fn answer(kind: ProviderKind, stdout: &str) -> Option<Result<String, StructurerError>> {
    match kind {
        ProviderKind::Claude => Some(crate::claude::claude_text(stdout)),
        ProviderKind::OpenCode => {
            let mut text = String::new();
            for e in lines(stdout) {
                match e["type"].as_str() {
                    Some("error") => {
                        let why = text_of(&e["error"]["message"]).unwrap_or("opencode: error");
                        return Some(Err(classify_failure(why)));
                    }
                    Some("text") => text.push_str(e["part"]["text"].as_str().unwrap_or_default()),
                    _ => {}
                }
            }
            (!text.trim().is_empty()).then_some(Ok(text))
        }
        ProviderKind::Cursor => {
            let e = lines(stdout).rfind(|e| e["type"] == "result")?;
            let text = text_of(&e["result"]);
            if e["is_error"] == true {
                return Some(Err(classify_failure(text.unwrap_or("cursor: error"))));
            }
            text.map(|t| Ok(t.to_string()))
        }
        ProviderKind::Antigravity => {
            let e = lines(stdout).rfind(|e| e["event"] == "result")?;
            let r = &e["result"];
            if r["status"] != "SUCCESS" {
                let why = text_of(&r["error"]).unwrap_or("antigravity: error");
                return Some(Err(classify_failure(why)));
            }
            text_of(&r["response"]).map(|t| Ok(t.to_string()))
        }
    }
}

pub(crate) fn models_args(kind: ProviderKind) -> Vec<String> {
    match kind {
        ProviderKind::OpenCode => strings(&["models", "--standalone"]),
        _ => strings(&["models"]),
    }
}

/// The ids in what `models` prints: `id`, `id - Name` (Cursor) or `id<TAB>Name` (Antigravity).
/// Titles and tips are left out.
pub(crate) fn parse_models(kind: ProviderKind, stdout: &str) -> Vec<String> {
    let mut out = vec![AUTO_MODEL.to_string()];
    for line in stdout.lines() {
        let id = match kind {
            ProviderKind::Claude | ProviderKind::OpenCode => Some(line),
            ProviderKind::Cursor => line.split_once(" - ").map(|(id, _)| id),
            ProviderKind::Antigravity => line.split_once('\t').map(|(id, _)| id),
        };
        let Some(id) = id.map(str::trim).filter(|id| is_model_id(id)) else {
            continue;
        };
        if !out.iter().any(|m| m == id) {
            out.push(id.to_string());
        }
    }
    out
}

/// Safe as the value of `--model`: one word, never read as another option.
pub(crate) fn is_model_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:@#+".contains(c))
}
