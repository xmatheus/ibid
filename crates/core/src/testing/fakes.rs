use crate::ports::{Clock, Structurer, StructurerError};
use chrono::{DateTime, Duration, Utc};
use std::collections::VecDeque;
use std::sync::Mutex;

/// Relógio parado; só anda com `advance`.
#[derive(Debug)]
pub struct FixedClock(Mutex<DateTime<Utc>>);

impl FixedClock {
    /// `rfc3339` inválido é erro do teste: entra em pânico.
    pub fn at(rfc3339: &str) -> Self {
        let t = DateTime::parse_from_rfc3339(rfc3339)
            .expect("FixedClock::at: data RFC 3339")
            .to_utc();
        Self(Mutex::new(t))
    }

    pub fn advance(&self, secs: i64) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) += Duration::seconds(secs);
    }
}

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Modelo de mentira: devolve as respostas dadas, em ordem, e guarda os prompts.
#[derive(Debug)]
pub struct FakeStructurer {
    replies: Mutex<VecDeque<Result<String, StructurerError>>>,
    calls: Mutex<Vec<String>>,
}

impl FakeStructurer {
    pub fn replying(replies: Vec<Result<&str, StructurerError>>) -> Self {
        Self {
            replies: Mutex::new(replies.into_iter().map(|r| r.map(str::to_owned)).collect()),
            calls: Mutex::new(Vec::new()),
        }
    }

    /// Os prompts recebidos, em ordem.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Structurer for FakeStructurer {
    async fn complete(&self, prompt: &str, _images: &[Vec<u8>]) -> Result<String, StructurerError> {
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
        false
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

        let s = FakeStructurer::replying(vec![Ok("{}"), Err(StructurerError::Unavailable)]);
        assert_eq!(pollster::block_on(s.complete("ação", &[])), Ok("{}".into()));
        assert_eq!(
            pollster::block_on(s.complete("não é só", &[])),
            Err(StructurerError::Unavailable)
        );
        assert_eq!(s.calls(), vec!["ação", "não é só"]);
    }
}
