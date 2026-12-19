//! Adaptador da porta `CodeHost` que lê o GitHub pelo `gh` já instalado e logado. Só Unix.

mod parse;
mod run;

use ibid_core::host::{HostItem, ItemRef, RepoRef};
use ibid_core::ports::{CodeHost, HostError};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct GhHost {
    program: PathBuf,
    timeout: Duration,
}

impl GhHost {
    /// Procura `gh` nos diretórios dados (o chamador passa o PATH). None se não há.
    pub fn find_in(dirs: &[PathBuf]) -> Option<Self> {
        let program = dirs.iter().map(|d| d.join("gh")).find(|p| p.is_file())?;
        Some(Self {
            program,
            timeout: Duration::from_secs(30),
        })
    }

    /// Prazo de cada chamada ao `gh` (padrão 30 s).
    pub fn with_timeout(self, timeout: Duration) -> Self {
        Self { timeout, ..self }
    }

    /// `gh auth status`: Ok(true) logado, Ok(false) sem login (qualquer saída ≠ 0).
    pub fn logged_in(&self) -> Result<bool, HostError> {
        Ok(run::run(&self.program, &["auth", "status"], self.timeout)?.ok)
    }

    /// `gh api` em GET: parâmetros só na URL, nunca `-f`/`-F`/`--input`/`-X` (mudariam o método).
    fn api(&self, path: &str, paginate: bool) -> Result<String, HostError> {
        let args: &[&str] = if paginate {
            &["api", "--paginate", path]
        } else {
            &["api", path]
        };
        let o = run::run(&self.program, args, self.timeout)?;
        if o.ok {
            Ok(o.stdout)
        } else {
            Err(run::api_failure(&o.stderr))
        }
    }
}

impl CodeHost for GhHost {
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError> {
        parse::repos(&self.api("user/repos?per_page=100&sort=pushed", true)?)
    }

    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        let path = format!(
            "repos/{}/{}/issues?state=open&per_page=100",
            repo.owner(),
            repo.name()
        );
        parse::items(&self.api(&path, true)?, repo)
    }

    async fn item(&self, at: &ItemRef) -> Result<HostItem, HostError> {
        let path = format!(
            "repos/{}/{}/issues/{}",
            at.repo.owner(),
            at.repo.name(),
            at.number
        );
        parse::item(&self.api(&path, false)?, &at.repo)
    }
}

#[cfg(test)]
mod tests;
