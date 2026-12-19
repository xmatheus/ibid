use crate::host::{HostItem, ItemRef, RepoRef};
use crate::ports::{Clock, CodeHost, HostError, Structurer, StructurerError};
use chrono::{DateTime, Duration, FixedOffset, NaiveDate, Utc};
use std::collections::VecDeque;
use std::sync::Mutex;

/// Relógio parado; só anda com `advance`. Fuso UTC, salvo `with_offset`.
#[derive(Debug)]
pub struct FixedClock {
    now: Mutex<DateTime<Utc>>,
    offset: FixedOffset,
}

impl FixedClock {
    /// `rfc3339` inválido é erro do teste: entra em pânico.
    pub fn at(rfc3339: &str) -> Self {
        let t = DateTime::parse_from_rfc3339(rfc3339)
            .expect("FixedClock::at: data RFC 3339")
            .to_utc();
        Self {
            now: Mutex::new(t),
            offset: FixedOffset::east_opt(0).expect("UTC"),
        }
    }

    /// Fuso do usuário, em segundos a leste do UTC (-3h = `-10800`). Fora de ±24h entra em pânico.
    pub fn with_offset(mut self, secs: i32) -> Self {
        self.offset = FixedOffset::east_opt(secs).expect("FixedClock::with_offset: fuso válido");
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

/// Modelo de mentira: devolve as respostas dadas, em ordem, e guarda os prompts.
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

    /// Passa a aceitar imagens (o padrão é só texto).
    pub fn accepting_images(mut self) -> Self {
        self.accepts_images = true;
        self
    }

    /// Quantas imagens cada chamada recebeu, em ordem.
    pub fn images_received(&self) -> Vec<usize> {
        self.images
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Os prompts recebidos, em ordem.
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
            .expect("FakeStructurer: mais chamadas do que respostas")
    }

    fn identity(&self) -> (String, String) {
        ("fake".into(), "fake".into())
    }

    fn accepts_images(&self) -> bool {
        self.accepts_images
    }
}

/// GitHub de mentira: repositórios, itens abertos e erros por repositório dados na construção.
#[derive(Debug, Default)]
pub struct FakeHost {
    repos: Vec<RepoRef>,
    items: Vec<HostItem>,
    errors: Vec<(RepoRef, HostError)>,
    down: bool,
    calls: Mutex<Vec<String>>,
}

impl FakeHost {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_repos(mut self, repos: Vec<RepoRef>) -> Self {
        self.repos = repos;
        self
    }

    /// Itens, abertos ou não, de qualquer repositório; `open_items` devolve só os abertos.
    pub fn with_items(mut self, items: Vec<HostItem>) -> Self {
        self.items = items;
        self
    }

    /// `open_items` e `item` desse repositório falham com `error`.
    pub fn failing(mut self, repo: RepoRef, error: HostError) -> Self {
        self.errors.push((repo, error));
        self
    }

    /// Toda chamada falha com `HostError::Unavailable` (sem `gh` ou sem login).
    pub fn unavailable(mut self) -> Self {
        self.down = true;
        self
    }

    /// `"repos"`, `"open_items acme/site"`, `"item acme/site#12"`, em ordem.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn record(&self, call: String) {
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call);
    }

    fn error_of(&self, repo: &RepoRef) -> Option<HostError> {
        self.errors
            .iter()
            .find(|(r, _)| r == repo)
            .map(|(_, e)| e.clone())
    }
}

impl CodeHost for FakeHost {
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError> {
        self.record("repos".into());
        if self.down {
            return Err(HostError::Unavailable);
        }
        Ok(self.repos.clone())
    }

    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        self.record(format!("open_items {repo}"));
        if self.down {
            return Err(HostError::Unavailable);
        }
        if let Some(e) = self.error_of(repo) {
            return Err(e);
        }
        Ok(self
            .items
            .iter()
            .filter(|i| i.at.repo == *repo && i.state == crate::host::HostState::Open)
            .cloned()
            .collect())
    }

    async fn item(&self, at: &ItemRef) -> Result<HostItem, HostError> {
        self.record(format!("item {at}"));
        if self.down {
            return Err(HostError::Unavailable);
        }
        if let Some(e) = self.error_of(&at.repo) {
            return Err(e);
        }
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
        use crate::host::{HostItemKind, HostState};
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
