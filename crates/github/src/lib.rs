//! Adapter of the `CodeHost` port that reads GitHub through the already-installed, logged-in `gh`.
//! Unix only.
//!
//! `gh`'s own configuration applies: with `GH_HOST`/`GH_ENTERPRISE_TOKEN` the reads go to that
//! host. The port's methods are `async` only in their signature: each one blocks the calling
//! thread for up to the deadline (`with_timeout`, default 30 s).

mod parse;
mod run;

use chrono::{DateTime, SecondsFormat, Utc};
use ibid_core::host::{CHANGED_READ_CAP, FIRST_READ_CAP, HostAccount, HostItem, ItemRef, RepoRef};
use ibid_core::ports::{Cancel, CodeHost, HostError};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct GhHost {
    program: PathBuf,
    timeout: Duration,
    cancel: Cancel,
    /// The login the reads go with; None = the active account. Never its token.
    account: Option<String>,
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
            account: None,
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
            None,
            self.timeout,
            &self.cancel,
        )?
        .ok)
    }

    /// The token of a chosen account: `gh api` has no option to name one, so its token goes to
    /// that single call in the environment (`run::run`). Asked again on every call and dropped
    /// after it: never kept, written, shown or put in an argument or an error.
    fn token(&self, login: &str) -> Result<String, HostError> {
        let user = format!("--user={login}");
        let args = ["auth", "token", "--hostname", GITHUB, &user];
        let o = run::run(&self.program, &args, None, self.timeout, &self.cancel)?;
        let token = o.stdout.trim();
        if !o.ok || token.is_empty() {
            return Err(HostError::NoAccount(login.to_owned()));
        }
        Ok(token.to_owned())
    }

    /// `gh api` as GET: parameters only in the URL, never `-f`/`-F`/`--input`/`-X` (they would
    /// change the method).
    fn api(&self, path: &str, paginate: bool) -> Result<String, HostError> {
        let args: &[&str] = if paginate {
            &["api", "--paginate", path]
        } else {
            &["api", path]
        };
        let token = self.account.as_deref().map(|a| self.token(a)).transpose()?;
        let o = run::run(
            &self.program,
            args,
            token.as_deref(),
            self.timeout,
            &self.cancel,
        )?;
        if o.ok {
            Ok(o.stdout)
        } else {
            Err(run::api_failure(&o.stderr))
        }
    }

    /// Items of the `issues` endpoint, page by page, until a short page or `cap` items: never
    /// `--paginate`, which would read every page. GitHub pages by offset, so an item that leaves
    /// the list between two pages (closed) would shift the next one back onto a page already read:
    /// page k asks `PER_PAGE + 1 - k` per page, which starts it k - 1 items before the previous
    /// page ended, and the repeats are dropped.
    fn pages(&self, path: &str, cap: usize, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        let mut all: Vec<HostItem> = Vec::new();
        for page in 1..=cap.div_ceil(PER_PAGE) + 1 {
            let per_page = PER_PAGE + 1 - page;
            let url = format!("{path}&per_page={per_page}&page={page}");
            let got = parse::items(&self.api(&url, false)?, repo)?;
            let short = got.len() < per_page;
            for i in got {
                if all.len() < cap && !all.iter().any(|a| a.at == i.at) {
                    all.push(i);
                }
            }
            if short || all.len() >= cap {
                break;
            }
        }
        Ok(all)
    }
}

/// The host of the accounts one can choose between. shortcut: accounts of a GitHub Enterprise host
/// are not offered (the active one is used); take the host from `gh` when someone needs it.
pub(crate) const GITHUB: &str = "github.com";

/// `per_page` of the paged reads (GitHub's maximum).
const PER_PAGE: usize = 100;

impl CodeHost for GhHost {
    /// `gh auth status --json hosts`, which never prints a token. A `gh` too old for `--json`
    /// gives no accounts: the active one is used, as before.
    async fn accounts(&self) -> Result<Vec<HostAccount>, HostError> {
        if std::env::var_os("GH_HOST").is_some_and(|h| h != GITHUB) {
            return Ok(Vec::new());
        }
        let args = ["auth", "status", "--json", "hosts"];
        let o = run::run(&self.program, &args, None, self.timeout, &self.cancel)?;
        Ok(parse::accounts(&o.stdout).unwrap_or_default())
    }

    fn account(&self) -> Option<&str> {
        self.account.as_deref()
    }

    fn as_account(&self, login: Option<&str>) -> Self {
        let account = login.map(str::to_owned);
        Self {
            account,
            ..self.clone()
        }
    }

    async fn repos(&self) -> Result<Vec<RepoRef>, HostError> {
        parse::repos(&self.api("user/repos?per_page=100&sort=pushed", true)?)
    }

    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        let path = format!(
            "repos/{}/{}/issues?state=open&sort=updated&direction=desc",
            repo.owner(),
            repo.name()
        );
        self.pages(&path, FIRST_READ_CAP, repo)
    }

    async fn changed_items(
        &self,
        repo: &RepoRef,
        since: DateTime<Utc>,
    ) -> Result<Vec<HostItem>, HostError> {
        let path = format!(
            "repos/{}/{}/issues?state=all&since={}&sort=updated",
            repo.owner(),
            repo.name(),
            since.to_rfc3339_opts(SecondsFormat::Secs, true)
        );
        self.pages(&path, CHANGED_READ_CAP, repo)
    }

    async fn open_count(&self, repo: &RepoRef) -> Result<u64, HostError> {
        let path = format!("repos/{}/{}", repo.owner(), repo.name());
        parse::open_count(&self.api(&path, false)?)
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
