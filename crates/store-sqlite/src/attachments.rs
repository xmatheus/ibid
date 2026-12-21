//! Attachment bytes as files in `<folder>/<sha256>`.

use crate::codec::backend;
use ibid_core::ports::StoreError;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn io(e: std::io::Error) -> StoreError {
    backend(e.to_string())
}

/// A name that cannot leave the folder: ASCII letters, digits, `-` and `_`.
pub fn valid_name(sha256: &str) -> bool {
    !sha256.is_empty()
        && sha256
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub(crate) fn path(dir: &Path, sha256: &str) -> Result<PathBuf, StoreError> {
    if valid_name(sha256) {
        Ok(dir.join(sha256))
    } else {
        Err(backend(format!("invalid attachment name: {sha256:?}")))
    }
}

/// A name unique within the process, for temporary files and folders.
pub fn unique(prefix: &str) -> String {
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

/// Writes to a temporary file, syncs, renames, and syncs the folder: the final file is never
/// left half-written and the name survives a crash.
pub fn write(dir: &Path, sha256: &str, bytes: &[u8]) -> Result<(), StoreError> {
    let target = path(dir, sha256)?;
    let tmp = dir.join(unique(".tmp"));
    let mut f = std::fs::File::create(&tmp).map_err(io)?;
    let written = f.write_all(bytes).and_then(|()| f.sync_all());
    if let Err(e) = written.and_then(|()| std::fs::rename(&tmp, &target)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(io(e));
    }
    // shortcut: directory fsync only exists on Unix; on other platforms the name may not
    // survive a crash right after the write. Handle this when porting to Windows.
    #[cfg(unix)]
    std::fs::File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(io)?;
    Ok(())
}

pub fn exists(dir: &Path, sha256: &str) -> Result<bool, StoreError> {
    Ok(path(dir, sha256)?.is_file())
}

/// Missing file: NotFound (a row without a file heals by rewriting the same attachment).
pub fn read(dir: &Path, sha256: &str) -> Result<Vec<u8>, StoreError> {
    std::fs::read(path(dir, sha256)?).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => StoreError::NotFound,
        _ => io(e),
    })
}

/// Best effort: whatever is left over is swept on the next open.
pub fn remove(dir: &Path, sha256: &str) {
    if let Ok(p) = path(dir, sha256) {
        let _ = std::fs::remove_file(p);
    }
}

/// Deletes every file in the folder that is not a live attachment (`live` says whether the name
/// has a row): forgotten temporaries, leftovers of a failed write and orphans from a crash.
pub fn sweep(
    dir: &Path,
    mut live: impl FnMut(&str) -> Result<bool, StoreError>,
) -> Result<(), StoreError> {
    for entry in std::fs::read_dir(dir).map_err(io)? {
        let entry = entry.map_err(io)?;
        let keep = match entry.file_name().to_str() {
            Some(name) if valid_name(name) => live(name)?,
            _ => false,
        };
        if !keep && entry.file_type().map_err(io)?.is_file() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    Ok(())
}
