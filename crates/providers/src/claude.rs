//! Claude Code: `claude -p`, ferramentas desligadas, prompt no stdin.

use crate::cli::classify_failure;
use ibid_core::ports::StructurerError;

// `--tools ""` = "none" e `--strict-mcp-config` = ignora MCPs configurados (claude --help, 2.1.353).
pub(crate) fn claude_args(model: &str) -> Vec<String> {
    [
        "-p",
        "--model",
        model,
        "--tools",
        "",
        "--strict-mcp-config",
        "--output-format",
        "json",
    ]
    .map(String::from)
    .to_vec()
}

/// Extrai o campo `result` do envelope JSON.
pub(crate) fn claude_text(stdout: &str) -> Result<String, StructurerError> {
    let bad = |m: &str| StructurerError::Failed(m.to_string());
    let v: serde_json::Value = serde_json::from_str(stdout.trim_start_matches('\u{feff}').trim())
        .map_err(|_| bad("claude: stdout is not JSON"))?;
    let result = v.get("result").and_then(|r| r.as_str());
    if v.get("is_error").and_then(|e| e.as_bool()) == Some(true) {
        return Err(classify_failure(result.unwrap_or("claude: error envelope")));
    }
    result
        .map(str::to_string)
        .ok_or_else(|| bad("claude: envelope without `result`"))
}
