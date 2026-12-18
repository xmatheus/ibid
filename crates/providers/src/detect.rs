use crate::{ProviderKind, cli};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    pub kind: ProviderKind,
    pub path: PathBuf,
    pub version: String,
}

/// Procura no PATH os provedores habilitados (hoje só `claude`).
pub fn detect() -> Vec<Detected> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    detect_in(&std::env::split_paths(&path).collect::<Vec<_>>())
}

pub fn detect_in(dirs: &[PathBuf]) -> Vec<Detected> {
    [
        ProviderKind::Claude,
        ProviderKind::OpenCode,
        ProviderKind::Cursor,
    ]
    .into_iter()
    .filter(|k| k.unsupported_reason().is_none())
    .filter_map(|kind| {
        let found = dirs
            .iter()
            .map(|d| d.join(kind.program()))
            .find(|p| p.is_file())?;
        let version = cli::run(&found, &["--version".into()], "", Duration::from_secs(10)).ok()?;
        Some(Detected {
            kind,
            path: found,
            version: version.trim().to_string(),
        })
    })
    .collect()
}
