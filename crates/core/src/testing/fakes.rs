use crate::host::{
    CHANGED_READ_CAP, FIRST_READ_CAP, HostAccount, HostItem, HostState, ItemRef, RepoRef,
};
use crate::ports::{Clock, CodeHost, HostError, Structurer, StructurerError};
use chrono::{DateTime, Duration, FixedOffset, NaiveDate, Utc};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Stopped clock; only moves with `advance`. UTC time zone, unless `with_offset`.
#[derive(Debug)]
pub struct FixedClock {
    now: Mutex<DateTime<Utc>>,
    offset: FixedOffset,
}

impl FixedClock {
    /// An invalid `rfc3339` is a test error: it panics.
    pub fn at(rfc3339: &str) -> Self {
        let t = DateTime::parse_from_rfc3339(rfc3339)
            .expect("FixedClock::at: RFC 3339 date")
            .to_utc();
        Self {
            now: Mutex::new(t),
            offset: FixedOffset::east_opt(0).expect("UTC"),
        }
    }

    /// The user's time zone, in seconds east of UTC (-3h = `-10800`). Outside ±24h it panics.
    pub fn with_offset(mut self, secs: i32) -> Self {
        self.offset = FixedOffset::east_opt(secs).expect("FixedClock::with_offset: valid offset");
        self
    }

    pub fn advance(&self, secs: i64) {
        *self.now.lock().unwrap_or_else(|e| e.into_inner()) += Duration::seconds(secs);
    }
}

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        *self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn local_date(&self, at: DateTime<Utc>) -> NaiveDate {
        at.with_timezone(&self.offset).date_naive()
    }
}

/// Fake model: returns the given responses, in order, and records the prompts.
#[derive(Debug)]
pub struct FakeStructurer {
    replies: Mutex<VecDeque<Result<String, StructurerError>>>,
    calls: Mutex<Vec<String>>,
    images: Mutex<Vec<usize>>,
    accepts_images: bool,
}

impl FakeStructurer {
    pub fn replying(replies: Vec<Result<&str, StructurerError>>) -> Self {
        Self {
            replies: Mutex::new(replies.into_iter().map(|r| r.map(str::to_owned)).collect()),
            calls: Mutex::new(Vec::new()),
            images: Mutex::new(Vec::new()),
            accepts_images: false,
        }
    }

    /// Starts accepting images (the default is text only).
    pub fn accepting_images(mut self) -> Self {
        self.accepts_images = true;
        self
    }

    /// How many images each call received, in order.
    pub fn images_received(&self) -> Vec<usize> {
        self.images
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The prompts received, in order.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Structurer for FakeStructurer {
    async fn complete(&self, prompt: &str, images: &[Vec<u8>]) -> Result<String, StructurerError> {
        self.images
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(images.len());
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(prompt.to_owned());
        self.replies
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front()
            .expect("FakeStructurer: more calls than responses")
    }

    fn identity(&self) -> (String, String) {
        ("fake".into(), "fake".into())
    }

    fn accepts_images(&self) -> bool {
        self.accepts_images
    }
}

/// Fake GitHub: repositories, open items and per-repository errors given at construction.
#[derive(Debug, Clone, Default)]
pub struct FakeHost {
    repos: Vec<RepoRef>,
    accounts: Vec<(HostAccount, Vec<RepoRef>)>,
    account: Option<String>,
    items: Vec<HostItem>,
    errors: Vec<(RepoRef, HostError)>,
    down: bool,
    calls: Arc<Mutex<Vec<String>>>,
}

impl FakeHost {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_repos(mut self, repos: Vec<RepoRef>) -> Self {
        self.repos = repos;
        self
    }

    /// Another account signed in and the repositories it lists (the first one is the active one).
    /// With accounts, each repository is only visible to those that list it, and the calls of a
    /// named one are recorded with ` @login` at the end.
    pub fn with_account(mut self, login: &str, repos: Vec<RepoRef>) -> Self {
        let active = self.accounts.is_empty();
        let login = login.to_owned();
        self.accounts.push((HostAccount { login, active }, repos));
        self
    }

    /// The repositories the account in use lists; None: this fake has no accounts.
    fn mine(&self) -> Result<Option<&Vec<RepoRef>>, HostError> {
        let found = self.accounts.iter().find(|(a, _)| match &self.account {
            Some(login) => a.login == *login,
            None => a.active,
        });
        match (&self.account, found) {
            (_, Some((_, repos))) => Ok(Some(repos)),
            (Some(login), None) => Err(HostError::NoAccount(login.clone())),
            (None, None) => Ok(None),
        }
    }

    /// Items, open or not, of any repository; `open_items` returns only the open ones and
    /// `changed_items` those updated since the instant asked, newest first, each up to its cap.
    pub fn with_items(mut self, items: Vec<HostItem>) -> Self {
        self.items = items;
        self
    }

    /// Every read of that repository fails with `error`.
    pub fn failing(mut self, repo: RepoRef, error: HostError) -> Self {
        self.errors.push((repo, error));
        self
    }

    /// Every call fails with `HostError::Unavailable` (no `gh` or not logged in).
    pub fn unavailable(mut self) -> Self {
        self.down = true;
        self
    }

    /// `"repos"`, `"open_items acme/site"`, `"changed_items acme/site <rfc3339>"`,
    /// `"open_count acme/site"`, `"item acme/site#12"`, in order.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn record(&self, mut call: String) {
        if let Some(login) = &self.account {
            call += &format!(" @{login}");
        }
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call);
    }

    fn check(&self, repo: &RepoRef) -> Result<(), HostError> {
        if self.down {
            return Err(HostError::Unavailable);
        }
        if self.mine()?.is_some_and(|r| !r.contains(repo)) {
            return Err(HostError::NotFound);
        }
        self.error_of(repo).map_or(Ok(()), Err)
    }

    /// The repository's items that pass `keep`, newest first (as GitHub sorts), at most `cap`.
    fn newest(
        &self,
        repo: &RepoRef,
        keep: impl Fn(&HostItem) -> bool,
        cap: usize,
    ) -> Vec<HostItem> {
        let mut v: Vec<HostItem> = self
            .items
            .iter()
            .filter(|i| i.at.repo == *repo && keep(i))
            .cloned()
            .collect();
        v.sort_by_key(|i| std::cmp::Reverse(i.updated_at));
        v.truncate(cap);
        v
    }

    fn error_of(&self, repo: &RepoRef) -> Option<HostError> {
        self.errors
            .iter()
            .find(|(r, _)| r == repo)
            .map(|(_, e)| e.clone())
    }
}

impl CodeHost for FakeHost {
    async fn accounts(&self) -> Result<Vec<HostAccount>, HostError> {
        Ok(self.accounts.iter().map(|(a, _)| a.clone()).collect())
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
        self.record("repos".into());
        if self.down {
            return Err(HostError::Unavailable);
        }
        Ok(self.mine()?.unwrap_or(&self.repos).clone())
    }

    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        self.record(format!("open_items {repo}"));
        self.check(repo)?;
        Ok(self.newest(repo, |i| i.state == HostState::Open, FIRST_READ_CAP))
    }

    async fn changed_items(
        &self,
        repo: &RepoRef,
        since: DateTime<Utc>,
    ) -> Result<Vec<HostItem>, HostError> {
        self.record(format!("changed_items {repo} {}", since.to_rfc3339()));
        self.check(repo)?;
        Ok(self.newest(repo, |i| i.updated_at >= since, CHANGED_READ_CAP))
    }

    async fn open_count(&self, repo: &RepoRef) -> Result<u64, HostError> {
        self.record(format!("open_count {repo}"));
        self.check(repo)?;
        let open = self
            .items
            .iter()
            .filter(|i| i.at.repo == *repo && i.state == HostState::Open);
        Ok(open.count() as u64)
    }

    async fn item(&self, at: &ItemRef) -> Result<HostItem, HostError> {
        self.record(format!("item {at}"));
        self.check(&at.repo)?;
        self.items
            .iter()
            .find(|i| i.at == *at)
            .cloned()
            .ok_or(HostError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_advances_and_structurer_replies_in_order() {
        let c = FixedClock::at("2026-12-18T14:02:00Z");
        c.advance(60);
        assert_eq!(c.now().to_rfc3339(), "2026-12-18T14:03:00+00:00");
        let late = DateTime::parse_from_rfc3339("2026-12-19T01:30:00Z")
            .unwrap()
            .to_utc();
        assert_eq!(c.local_date(late).to_string(), "2026-12-19");
        let brt = FixedClock::at("2026-12-18T14:02:00Z").with_offset(-3 * 3600);
        assert_eq!(brt.local_date(late).to_string(), "2026-12-18");

        let s = FakeStructurer::replying(vec![Ok("{}"), Err(StructurerError::Unavailable)]);
        assert_eq!(pollster::block_on(s.complete("ação", &[])), Ok("{}".into()));
        assert_eq!(
            pollster::block_on(s.complete("não é só", &[])),
            Err(StructurerError::Unavailable)
        );
        assert_eq!(s.calls(), vec!["ação", "não é só"]);
        assert!(!s.accepts_images());
    }

    #[test]
    fn structurer_can_accept_images_and_counts_them() {
        let s = FakeStructurer::replying(vec![Ok("{}"), Ok("{}")]).accepting_images();
        assert!(s.accepts_images());
        pollster::block_on(s.complete("ação", &[vec![1], vec![2]])).unwrap();
        pollster::block_on(s.complete("não é só", &[])).unwrap();
        assert_eq!(s.images_received(), vec![2, 0]);
    }

    #[test]
    fn host_records_calls_and_fails_per_repo() {
        use crate::host::HostItemKind;
        let repo: RepoRef = "acme/site".parse().unwrap();
        let item = |n: u64, state| HostItem {
            at: format!("acme/site#{n}").parse().unwrap(),
            kind: HostItemKind::Issue,
            title: "Ação".into(),
            state,
            url: String::new(),
            updated_at: DateTime::UNIX_EPOCH,
            closed_at: None,
        };
        let h = FakeHost::new()
            .with_repos(vec![repo.clone()])
            .with_items(vec![item(1, HostState::Open), item(2, HostState::Closed)])
            .failing("acme/api".parse().unwrap(), HostError::Timeout);
        assert_eq!(pollster::block_on(h.repos()).unwrap(), vec![repo.clone()]);
        assert_eq!(pollster::block_on(h.open_items(&repo)).unwrap().len(), 1);
        assert_eq!(
            pollster::block_on(h.item(&"acme/site#2".parse().unwrap()))
                .unwrap()
                .state,
            HostState::Closed
        );
        assert_eq!(
            pollster::block_on(h.open_items(&"acme/api".parse().unwrap())),
            Err(HostError::Timeout)
        );
        let down = FakeHost::new().unavailable();
        assert_eq!(
            pollster::block_on(down.repos()),
            Err(HostError::Unavailable)
        );
        assert_eq!(
            h.calls(),
            vec![
                "repos",
                "open_items acme/site",
                "item acme/site#2",
                "open_items acme/api"
            ]
        );
    }
}
