use crate::{ProviderKind, agents, cli, known_models};
use ibid_core::ports::Cancel;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    pub kind: ProviderKind,
    pub path: PathBuf,
    pub version: String,
}

/// Looks on the PATH for the known programs.
pub fn detect() -> Vec<Detected> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    detect_in(&std::env::split_paths(&path).collect::<Vec<_>>())
}

pub fn detect_in(dirs: &[PathBuf]) -> Vec<Detected> {
    ProviderKind::ALL
        .into_iter()
        .filter_map(|kind| detect_kind_in(dirs, kind))
        .collect()
}

/// Only the provider `kind`: runs its `--version` and no other's.
pub fn detect_kind_in(dirs: &[PathBuf], kind: ProviderKind) -> Option<Detected> {
    detect_kind_in_cancellable(dirs, kind, &Cancel::default())
}

/// `detect_kind_in` whose `--version` the flag cuts short (the window closing).
pub fn detect_kind_in_cancellable(
    dirs: &[PathBuf],
    kind: ProviderKind,
    cancel: &Cancel,
) -> Option<Detected> {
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

/// The models `path` offers to this account; Claude Code's are known without running it. None if
/// the program did not say.
pub fn list_models(kind: ProviderKind, path: &Path, cancel: &Cancel) -> Option<Vec<String>> {
    if let Some(known) = known_models(kind) {
        return Some(known);
    }
    let place = agents::place(kind).ok()?;
    let args = agents::models_args(kind);
    let limit = Duration::from_secs(20);
    let o = cli::run_raw(path, &args, "", limit, cancel, &place.cwd, &place.env).ok()?;
    let list = agents::parse_models(kind, &o.stdout);
    // Only «automatic»: nothing was read.
    (o.ok && list.len() > 1).then_some(list)
}
