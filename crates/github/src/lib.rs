//! Adaptador da porta `CodeHost` que lê o GitHub pelo `gh` já instalado e logado. Só Unix.
//!
//! A configuração do próprio `gh` vale: com `GH_HOST`/`GH_ENTERPRISE_TOKEN` as leituras vão para
//! aquele host. Os métodos da porta são `async` só na assinatura: cada um bloqueia a thread que
//! chama por até o prazo (`with_timeout`, padrão 30 s).

mod parse;
mod run;

use ibid_core::host::{HostItem, ItemRef, RepoRef};
use ibid_core::ports::{Cancel, CodeHost, HostError};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct GhHost {
    program: PathBuf,
    timeout: Duration,
    cancel: Cancel,
}

impl GhHost {
    /// Procura `gh` nos diretórios dados (o chamador passa o PATH). None se não há. Entradas vazias
    /// ou relativas são ignoradas, e só vale um arquivo executável.
    pub fn find_in(dirs: &[PathBuf]) -> Option<Self> {
        let program = dirs
            .iter()
            .filter(|d| d.is_absolute())
            .map(|d| d.join("gh"))
            .find(|p| {
                p.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })?;
        Some(Self {
            program,
            timeout: Duration::from_secs(30),
            cancel: Cancel::default(),
        })
    }

    /// Prazo de cada chamada ao `gh` (padrão 30 s).
    pub fn with_timeout(self, timeout: Duration) -> Self {
        Self { timeout, ..self }
    }

    /// A bandeira que corta a leitura em curso (a janela fechando): o grupo do `gh` é morto.
    pub fn with_cancel(self, cancel: Cancel) -> Self {
        Self { cancel, ..self }
    }

    /// `gh auth status --active`: Ok(true) o gh confirmou o login da conta ativa; Ok(false) o gh
    /// não confirmou (sem login, token vencido ou falha de rede: qualquer saída ≠ 0). Não condicione
    /// leituras a isto: o sinal real é `Unavailable` vindo de uma leitura.
    pub fn logged_in(&self) -> Result<bool, HostError> {
        Ok(run::run(
            &self.program,
            &["auth", "status", "--active"],
            self.timeout,
            &self.cancel,
        )?
        .ok)
    }

    /// `gh api` em GET: parâmetros só na URL, nunca `-f`/`-F`/`--input`/`-X` (mudariam o método).
    fn api(&self, path: &str, paginate: bool) -> Result<String, HostError> {
        let args: &[&str] = if paginate {
            &["api", "--paginate", path]
        } else {
            &["api", path]
        };
        let o = run::run(&self.program, args, self.timeout, &self.cancel)?;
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
        parse::item(&self.api(&path, false)?, at)
    }
}

#[cfg(test)]
mod tests;
