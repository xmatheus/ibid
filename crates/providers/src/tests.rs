use crate::claude::{claude_args, claude_text};
use crate::cli::run;
use crate::{CliStructurer, ProviderKind, models};
use ibid_core::ports::{Structurer, StructurerError};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn fixture(name: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

/// Executável falso: grava argv (um por linha) e stdin em `dir`, depois roda `body`.
fn fake(dir: &Path, body: &str) -> PathBuf {
    let p = dir.join("fake-cli");
    let d = dir.display();
    fs::write(
        &p,
        format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{d}/argv'\ncat > '{d}/stdin'\n{body}\n"),
    )
    .unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn structurer(p: &Path) -> CliStructurer {
    CliStructurer::with_program(ProviderKind::Claude, p, "sonnet")
}

#[test]
fn run_returns_stdout() {
    let args = ["-c".to_string(), "cat".to_string()];
    let out = run(Path::new("sh"), &args, "ação", Duration::from_secs(5)).unwrap();
    assert_eq!(out, "ação");
}

#[test]
fn run_times_out_and_kills_the_child() {
    let args = ["-c".to_string(), "exec sleep 5".to_string()];
    let t = Instant::now();
    let r = run(Path::new("sh"), &args, "", Duration::from_millis(200));
    assert_eq!(r, Err(StructurerError::Timeout));
    assert!(t.elapsed() < Duration::from_secs(1));
}

#[test]
fn missing_program_is_unavailable() {
    let r = run(
        Path::new("/nonexistent/ibid-cli"),
        &[],
        "",
        Duration::from_secs(1),
    );
    assert_eq!(r, Err(StructurerError::Unavailable));
}

#[test]
fn nonzero_exit_is_failed_with_stderr() {
    let args = ["-c".to_string(), "echo quebrou >&2; exit 3".to_string()];
    let r = run(Path::new("sh"), &args, "", Duration::from_secs(5));
    assert_eq!(r, Err(StructurerError::Failed("quebrou".into())));
}

#[test]
fn login_or_network_stderr_is_unavailable() {
    let args = [
        "-c".to_string(),
        "echo 'Not logged in' >&2; exit 1".to_string(),
    ];
    let r = run(Path::new("sh"), &args, "", Duration::from_secs(5));
    assert_eq!(r, Err(StructurerError::Unavailable));
}

#[test]
fn claude_args_disable_tools() {
    let a = claude_args("haiku");
    assert!(a.windows(2).any(|w| w == ["--tools", ""]));
    assert!(a.contains(&"--strict-mcp-config".to_string()));
    assert!(a.windows(2).any(|w| w == ["--model", "haiku"]));
    assert!(a.windows(2).any(|w| w == ["--output-format", "json"]));
    assert!(a.contains(&"-p".to_string()));
}

#[test]
fn claude_text_reads_the_result_field() {
    let t = claude_text(&fixture("claude-envelope-synthetic-ok.json")).unwrap();
    assert!(t.starts_with(r#"{"claims":[{"label":"c1""#) && t.contains("não é só ação"));
}

#[test]
fn claude_error_envelope_is_failed() {
    let r = claude_text(&fixture("claude-envelope-synthetic-error.json"));
    assert!(matches!(r, Err(StructurerError::Failed(m)) if m.contains("selected model")));
}

#[test]
fn claude_text_malformed_stdout_is_failed() {
    for f in [
        "claude-stdout-synthetic-empty.txt",
        "claude-stdout-synthetic-not-json.txt",
        "claude-envelope-synthetic-no-result.json",
    ] {
        assert!(
            matches!(claude_text(&fixture(f)), Err(StructurerError::Failed(_))),
            "{f}"
        );
    }
}

#[test]
fn claude_text_tolerates_bom_and_keeps_fence_for_the_parser() {
    assert!(claude_text(&fixture("claude-envelope-synthetic-bom.json")).is_ok());
    let fenced = claude_text(&fixture("claude-envelope-synthetic-fenced.json")).unwrap();
    assert!(fenced.starts_with("```json"));
    assert!(ibid_core::response::parse_response(&fenced, 0, &["notas", "inbox"]).is_ok());
}

#[test]
fn complete_sends_prompt_on_stdin_and_exact_args() {
    let dir = tempfile::tempdir().unwrap();
    let envelope = fixture("claude-envelope-synthetic-ok.json");
    let p = fake(dir.path(), &format!("printf '%s' '{envelope}'"));
    let prompt = "ação — não é só isso\nmigração";
    let out = pollster::block_on(structurer(&p).complete(prompt, &[])).unwrap();
    assert!(out.contains("migração"));
    assert_eq!(
        fs::read(dir.path().join("stdin")).unwrap(),
        prompt.as_bytes()
    );
    let argv = fs::read_to_string(dir.path().join("argv")).unwrap();
    let expected = claude_args("sonnet").join("\n") + "\n";
    assert_eq!(argv, expected);
}

#[test]
fn complete_maps_exit_missing_and_hang() {
    let dir = tempfile::tempdir().unwrap();
    let failing = fake(dir.path(), "echo boom >&2; exit 2");
    let r = pollster::block_on(structurer(&failing).complete("x", &[]));
    assert_eq!(r, Err(StructurerError::Failed("boom".into())));

    let missing = structurer(&dir.path().join("nope"));
    assert_eq!(
        pollster::block_on(missing.complete("x", &[])),
        Err(StructurerError::Unavailable)
    );

    let hang = fake(dir.path(), "exec sleep 5");
    let s = structurer(&hang).with_timeout(Duration::from_millis(200));
    let t = Instant::now();
    assert_eq!(
        pollster::block_on(s.complete("x", &[])),
        Err(StructurerError::Timeout)
    );
    assert!(t.elapsed() < Duration::from_secs(1));
}

#[test]
fn unsupported_providers_never_run() {
    for k in [ProviderKind::OpenCode, ProviderKind::Cursor] {
        let s = CliStructurer::with_program(k, "/bin/false", "m");
        assert!(matches!(
            pollster::block_on(s.complete("x", &[])),
            Err(StructurerError::Failed(_))
        ));
        assert!(models(k).is_err());
    }
    assert_eq!(
        models(ProviderKind::Claude).unwrap(),
        ["sonnet", "haiku", "opus"]
    );
    assert!(!structurer(Path::new("claude")).accepts_images());
}

#[test]
#[ignore = "chama o claude de verdade (gasta a assinatura)"]
fn real_claude_structures_a_note() {
    let s = CliStructurer::new(ProviderKind::Claude, "haiku");
    let prompt = format!(
        "{}\n\nMensagem: mudamos pra sqlite #notas",
        ibid_core::prompt::DEFAULT_PROMPT
    );
    let raw = pollster::block_on(s.complete(&prompt, &[])).unwrap();
    ibid_core::response::parse_response(&raw, 0, &["notas", "inbox"]).unwrap();
}
