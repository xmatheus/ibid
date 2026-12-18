//! Bytes dos anexos como arquivos em `<pasta>/<sha256>`.

use ibid_core::ports::StoreError;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn io(e: std::io::Error) -> StoreError {
    StoreError::Backend(e.to_string())
}

/// Nome que não sai da pasta: letras ASCII, dígitos, `-` e `_`.
pub fn valid_name(sha256: &str) -> bool {
    !sha256.is_empty()
        && sha256
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn path(dir: &Path, sha256: &str) -> Result<PathBuf, StoreError> {
    if valid_name(sha256) {
        Ok(dir.join(sha256))
    } else {
        Err(StoreError::Backend(format!(
            "nome de anexo inválido: {sha256:?}"
        )))
    }
}

/// Nome único no processo, para arquivos e pastas temporários.
pub fn unique(prefix: &str) -> String {
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

/// Grava num temporário, sincroniza e renomeia: o arquivo final nunca fica pela metade.
pub fn write(dir: &Path, sha256: &str, bytes: &[u8]) -> Result<(), StoreError> {
    let target = path(dir, sha256)?;
    let tmp = dir.join(unique(".tmp"));
    let mut f = std::fs::File::create(&tmp).map_err(io)?;
    let written = f.write_all(bytes).and_then(|()| f.sync_all());
    if let Err(e) = written.and_then(|()| std::fs::rename(&tmp, &target)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(io(e));
    }
    Ok(())
}

pub fn read(dir: &Path, sha256: &str) -> Result<Vec<u8>, StoreError> {
    std::fs::read(path(dir, sha256)?).map_err(io)
}

/// Arquivo já ausente não é erro.
pub fn remove(dir: &Path, sha256: &str) -> Result<(), StoreError> {
    match std::fs::remove_file(path(dir, sha256)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
        _ => Ok(()),
    }
}
