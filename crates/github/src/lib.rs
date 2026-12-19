//! Adapter of the `CodeHost` port that reads GitHub through the already-installed, logged-in `gh`.
//! Unix only.
//!
//! `gh`'s own configuration applies: with `GH_HOST`/`GH_ENTERPRISE_TOKEN` the reads go to that
//! host. The port's methods are `async` only in their signature: each one blocks the calling
//! thread for up to the deadline (`with_timeout`, default 30 s).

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
    /// Looks for `gh` in the given directories (the caller passes the PATH). None if there is
    /// none. Empty or relative entries are ignored, and only an executable file counts.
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

    /// Deadline of each call to `gh` (default 30 s).
    pub fn with_timeout(self, timeout: Duration) -> Self {
        Self { timeout, ..self }
    }

    /// The flag that cuts the read in progress (the window closing): the `gh` group is killed.
    pub fn with_cancel(self, cancel: Cancel) -> Self {
        Self { cancel, ..self }
    }

    /// `gh auth status --active`: Ok(true) gh confirmed the active account's login; Ok(false) gh
    /// did not confirm (no login, expired token or network failure: any exit code ≠ 0). Do not
    /// make reads depend on this: the real signal is `Unavailable` coming from a read.
    pub fn logged_in(&self) -> Result<bool, HostError> {
        Ok(run::run(
            &self.program,
            &["auth", "status", "--active"],
            self.timeout,
            &self.cancel,
        )?
        .ok)
    }

    /// `gh api` as GET: parameters only in the URL, never `-f`/`-F`/`--input`/`-X` (they would
    /// change the method).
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
