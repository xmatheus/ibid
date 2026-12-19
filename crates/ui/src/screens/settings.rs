//! A tela de ajustes: o que o trabalhador leu do banco (programa, modelo, orientações,
//! repositórios ligados e o tamanho do arquivo de notas) e o pedido em andamento.

use chrono::{DateTime, Utc};
use ibid_core::host::RepoRef;

/// O que `Job::Settings` lê.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SettingsData {
    /// O programa guardado (`claude`); `None` se nenhum foi escolhido.
    pub provider: Option<String>,
    /// O modelo guardado; `None`: o padrão (`DEFAULT_MODEL`).
    pub model: Option<String>,
    /// As orientações guardadas; `None`: as do ibid.
    pub guidance: Option<String>,
    /// Cada repositório ligado a algum projeto e a última leitura bem-sucedida dele.
    pub repos: Vec<(RepoRef, Option<DateTime<Utc>>)>,
    /// O tamanho do arquivo de notas; `None` se não deu para ler.
    pub db_bytes: Option<u64>,
}
