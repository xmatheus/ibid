//! Claude Code: `claude -p`, tools turned off, prompt on stdin.

use crate::cli::classify_failure;
use ibid_core::ports::StructurerError;
use ibid_core::prompt::RESPONSE_SCHEMA;

/// Neutral text: the model does not run under the coding-agent prompt.
const SYSTEM_PROMPT: &str =
    "Você é um assistente que só converte texto em JSON. Responda apenas com o JSON pedido.";

// Flags checked against `claude --help` (2.1.353):
// --tools ""            "Built-in tools to make available: "" for none"
// --strict-mcp-config   "Only use built-in MCP servers and those from --mcp-config"
// --safe-mode           "all customizations (CLAUDE.md, skills, installed plugins, hooks, MCP servers, ...) disabled ... Auth ... work normally"; admin-managed settings and hooks of managed plugins still apply
// --disable-slash-commands "Disable all skills and commands"
// --no-chrome           "Turn off Claude in Chrome"
// --no-session-persistence "Don't save sessions to disk"
// --permission-prompts none "anything that would prompt is denied automatically"
// --system-prompt       "System prompt to use for the session"
// --json-schema <schema>  response validated by the CLI and delivered in `structured_output` (`result` stays as a fallback)
// Without --bare: "OAuth and keychain are never read" would break the subscription login.
pub(crate) fn claude_args(model: &str) -> Vec<String> {
    [
        "-p",
        "--model",
        model,
        "--tools",
        "",
        "--strict-mcp-config",
        "--safe-mode",
        "--disable-slash-commands",
        "--no-chrome",
        "--no-session-persistence",
        "--permission-prompts",
        "none",
        "--system-prompt",
        SYSTEM_PROMPT,
        "--output-format",
        "json",
        "--json-schema",
        RESPONSE_SCHEMA,
    ]
    .map(String::from)
    .to_vec()
}

/// The reason of an `is_error: true` envelope, if `stdout` is one.
pub(crate) fn claude_error_reason(stdout: &str) -> Option<String> {
    let v: serde_json::Value =
        serde_json::from_str(stdout.trim_start_matches('\u{feff}').trim()).ok()?;
    v.get("is_error")?.as_bool()?.then(|| {
        v.get("result")
            .and_then(|r| r.as_str())
            .unwrap_or("claude: error envelope")
            .to_string()
    })
}

/// Extracts the answer from the JSON envelope: `structured_output` (object) or, without it,
/// `result`.
pub(crate) fn claude_text(stdout: &str) -> Result<String, StructurerError> {
    let bad = |m: &str| StructurerError::Failed(m.to_string());
    let v: serde_json::Value = serde_json::from_str(stdout.trim_start_matches('\u{feff}').trim())
        .map_err(|_| bad("claude: stdout is not JSON"))?;
    let result = v.get("result").and_then(|r| r.as_str());
    if v.get("is_error").and_then(|e| e.as_bool()) == Some(true) {
        // The `api_error` field gives the cause (recorded offline: `connection_failed`); the
        // `result` text stays as a fallback.
        if v.get("api_error").and_then(|e| e.as_str()) == Some("connection_failed") {
            return Err(StructurerError::Offline);
        }
        return Err(classify_failure(result.unwrap_or("claude: error envelope")));
    }
    if let Some(o) = v.get("structured_output").filter(|o| o.is_object()) {
        return Ok(o.to_string());
    }
    result
        .map(str::to_string)
        .ok_or_else(|| bad("claude: envelope without `result`"))
}
