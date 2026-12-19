//! Bytes dos anexos como arquivos em `<pasta>/<sha256>`.

use crate::codec::backend;
use ibid_core::ports::StoreError;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn io(e: std::io::Error) -> StoreError {
    backend(e.to_string())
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
        Err(backend(format!("nome de anexo inválido: {sha256:?}")))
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

/// Grava num temporário, sincroniza e renomeia, e sincroniza a pasta: o arquivo final nunca
/// fica pela metade e o nome sobrevive a uma queda.
pub fn write(dir: &Path, sha256: &str, bytes: &[u8]) -> Result<(), StoreError> {
    let target = path(dir, sha256)?;
    let tmp = dir.join(unique(".tmp"));
    let mut f = std::fs::File::create(&tmp).map_err(io)?;
    let written = f.write_all(bytes).and_then(|()| f.sync_all());
    if let Err(e) = written.and_then(|()| std::fs::rename(&tmp, &target)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(io(e));
    }
    // shortcut: fsync de pasta só existe no Unix; em outras plataformas o nome pode não
    // sobreviver a uma queda logo após a gravação. Tratar ao portar para Windows.
    #[cfg(unix)]
    std::fs::File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(io)?;
    Ok(())
}

pub fn exists(dir: &Path, sha256: &str) -> Result<bool, StoreError> {
    Ok(path(dir, sha256)?.is_file())
}

/// Arquivo ausente: NotFound (a linha sem arquivo se cura regravando o mesmo anexo).
pub fn read(dir: &Path, sha256: &str) -> Result<Vec<u8>, StoreError> {
    std::fs::read(path(dir, sha256)?).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => StoreError::NotFound,
        _ => io(e),
    })
}

/// Melhor esforço: o que sobrar é varrido na próxima abertura.
pub fn remove(dir: &Path, sha256: &str) {
    if let Ok(p) = path(dir, sha256) {
        let _ = std::fs::remove_file(p);
    }
}

/// Apaga todo arquivo da pasta que não é um anexo vivo (`live` diz se o nome tem linha):
/// temporários esquecidos, restos de uma gravação que falhou e órfãos de uma queda.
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
