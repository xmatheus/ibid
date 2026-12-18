use crate::ports::{Clock, Structurer, StructurerError};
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
}
