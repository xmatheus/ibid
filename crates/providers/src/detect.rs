use crate::{ProviderKind, cli};
use ibid_core::ports::Cancel;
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
    .filter_map(|kind| detect_kind_in(dirs, kind))
    .collect()
}

/// Só o provedor `kind`, se habilitado: roda o `--version` dele e de nenhum outro.
pub fn detect_kind_in(dirs: &[PathBuf], kind: ProviderKind) -> Option<Detected> {
    detect_kind_in_cancellable(dirs, kind, &Cancel::default())
}

/// `detect_kind_in` cujo `--version` a bandeira corta (a janela fechando).
pub fn detect_kind_in_cancellable(
    dirs: &[PathBuf],
    kind: ProviderKind,
    cancel: &Cancel,
) -> Option<Detected> {
    if kind.unsupported_reason().is_some() {
        return None;
    }
    let found = dirs
        .iter()
        .map(|d| d.join(kind.program()))
        .find(|p| p.is_file())?;
    let version = cli::run_until(
        &found,
        &["--version".into()],
        "",
        Duration::from_secs(10),
        cancel,
    )
    .ok()?;
    Some(Detected {
        kind,
        path: found,
        version: version.trim().to_string(),
    })
}
