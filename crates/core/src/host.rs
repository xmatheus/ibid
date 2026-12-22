//! Types for GitHub (read-only) and the rule of the "possivelmente vencido" warning.

use crate::model::{Entity, EntityKind};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HostRefError {
    #[error("invalid repository reference")]
    Repo,
    #[error("invalid item reference")]
    Item,
}

/// An account signed in to `gh`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostAccount {
    pub login: String,
    /// The one `gh` uses when no account is named.
    pub active: bool,
}

/// "dono/nome": two non-empty parts of ASCII letters, digits, `-`, `_`, `.`; neither is `.` or
/// `..`. Canonical lowercase form (GitHub is case-insensitive): a single spelling per repository.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RepoRef(String);

impl RepoRef {
    pub fn owner(&self) -> &str {
        self.0.split_once('/').map_or("", |(o, _)| o)
    }

    pub fn name(&self) -> &str {
        self.0.split_once('/').map_or("", |(_, n)| n)
    }
}

impl fmt::Display for RepoRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for RepoRef {
    type Err = HostRefError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        // `.` and `..` are reserved by GitHub (and would travel in a path like `repos/../user`).
        let part_ok = |p: &str| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        match s.split_once('/') {
            Some((o, n)) if part_ok(o) && part_ok(n) => Ok(Self(s.to_ascii_lowercase())),
            _ => Err(HostRefError::Repo),
        }
    }
}

impl TryFrom<String> for RepoRef {
    type Error = HostRefError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl From<RepoRef> for String {
    fn from(r: RepoRef) -> Self {
        r.0
    }
}

/// "dono/nome#12"; number > 0.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ItemRef {
    pub repo: RepoRef,
    pub number: u64,
}

impl fmt::Display for ItemRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.repo, self.number)
    }
}

impl FromStr for ItemRef {
    type Err = HostRefError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (repo, number) = s.split_once('#').ok_or(HostRefError::Item)?;
        // ASCII digits only, without sign and without leading zero.
        if number.starts_with('0') || !number.bytes().all(|b| b.is_ascii_digit()) {
            return Err(HostRefError::Item);
        }
        let number: u64 = number.parse().map_err(|_| HostRefError::Item)?;
        Ok(Self {
            repo: repo.parse().map_err(|_| HostRefError::Item)?,
            number,
        })
    }
}

impl TryFrom<String> for ItemRef {
    type Error = HostRefError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl From<ItemRef> for String {
    fn from(r: ItemRef) -> Self {
        r.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostItemKind {
    Issue,
    PullRequest,
}

impl HostItemKind {
    pub fn entity_kind(self) -> EntityKind {
        match self {
            Self::Issue => EntityKind::Issue,
            Self::PullRequest => EntityKind::PullRequest,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostState {
    Open,
    Closed,
    /// Only for PullRequest.
    Merged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostItem {
    pub at: ItemRef,
    pub kind: HostItemKind,
    pub title: String,
    pub state: HostState,
    pub url: String,
    pub updated_at: DateTime<Utc>,
    /// Some when `state` != Open.
    pub closed_at: Option<DateTime<Utc>>,
}

/// "Possivelmente vencido" warning: the GitHub item is not open and closed after `claim_created`
/// (or it is not known when it closed).
pub fn stale(item: &HostItem, claim_created: DateTime<Utc>) -> bool {
    item.state != HostState::Open && item.closed_at.is_none_or(|c| c > claim_created)
}

/// The item an entity refers to: Issue or PullRequest named "dono/repo#número".
pub fn item_ref_of(e: &Entity) -> Option<ItemRef> {
    match e.kind {
        EntityKind::Issue | EntityKind::PullRequest => e.name.parse().ok(),
        _ => None,
    }
}

/// The first read of a repository takes at most this many open items, the most recently updated.
pub const FIRST_READ_CAP: usize = 300;
/// A later read takes at most this many changed items; reaching it falls back to a first read.
pub const CHANGED_READ_CAP: usize = 500;
/// A first read (or a fallback) reads at most this many cached open items alone that did not come
/// back in its lists; the others are forgotten.
pub const ALONE_READ_CAP: usize = 30;

/// A first read stopped at `FIRST_READ_CAP` with open items left on GitHub.
/// What a project page shows of one repository (`Repos::host_summary`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HostSummary {
    /// The first open items, most recently updated first.
    pub open: Vec<HostItem>,
    /// Open issues and open PRs in the cache.
    pub issues: usize,
    pub prs: usize,
    /// The first of those closed since the instant asked, most recently closed first.
    pub closed: Vec<HostItem>,
    pub closed_n: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capped {
    /// How many items GitHub says are open; None if that count could not be read.
    pub open: Option<u64>,
}

/// How many cited items one note reads alone before it goes to the model.
pub const MENTION_READ_CAP: usize = 10;

/// How many open items the prompt lists besides the mentioned ones.
pub const HOST_ITEM_CAP: usize = 12;

/// Words that say nothing about an item, folded (lowercase, no accents); only ≥3 letters matter.
const STOPWORDS: &[&str] = &[
    "que", "nao", "com", "para", "por", "uma", "uns", "umas", "das", "dos", "nas", "nos", "mas",
    "como", "mais", "menos", "sem", "sobre", "isso", "isto", "esse", "essa", "este", "esta",
    "aquele", "aquela", "pelo", "pela", "pelos", "pelas", "ate", "entre", "ainda", "depois",
    "antes", "tambem", "muito", "foi", "ser", "tem", "sao", "ele", "ela", "eles", "elas", "seu",
    "sua", "meu", "minha", "aqui", "the", "and", "for", "with", "from", "this", "that", "not",
    "are", "was", "into", "when", "but", "you", "all", "any", "can", "has", "have",
];

/// The words of a text that can match: runs of letters, lowercase, accents folded, ≥3 letters,
/// minus the stopwords. A store that keeps the words of each cached title keeps these.
pub fn title_words(text: &str) -> HashSet<String> {
    let folded: String = text
        .chars()
        // Combining accents (NFD text): the letter before them stays.
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect();
    folded
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() >= 3 && !STOPWORDS.contains(w))
        .map(str::to_owned)
        .collect()
}

/// What the weight of a shared word depends on: how many cached items there are, and how many of
/// them have each word in their title (`title_words`; a word missing from `titles_with` is in none).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TitleStats {
    pub items: usize,
    pub titles_with: HashMap<String, usize>,
}

impl TitleStats {
    /// Over these items, counting each item once (by `at`), for the given words only.
    pub fn of<'a>(items: impl IntoIterator<Item = &'a HostItem>, words: &HashSet<String>) -> Self {
        let mut seen = HashSet::new();
        let mut stats = Self::default();
        for i in items {
            if !seen.insert(&i.at) {
                continue;
            }
            stats.items += 1;
            for w in title_words(&i.title).intersection(words) {
                *stats.titles_with.entry(w.clone()).or_default() += 1;
            }
        }
        stats
    }

    /// Adds the counts of `other`, items no other part counted.
    pub fn add(&mut self, other: &TitleStats) {
        self.items += other.items;
        for (w, n) in &other.titles_with {
            *self.titles_with.entry(w.clone()).or_default() += n;
        }
    }

    /// The weight of a shared word, smoothed idf: always > 0, larger for rarer words.
    pub fn weight(&self, word: &str) -> f64 {
        let n = self.items as f64;
        let df = self.titles_with.get(word).copied().unwrap_or(0) as f64;
        ((1.0 + n) / (1.0 + df)).ln() + 1.0
    }
}

/// A title's score: the weights of the words it shares, rounded so the order of the sum never
/// decides a tie (the same rounding a store that ranks by weight uses: `SCORE_DIGITS`).
fn score(shared: impl Iterator<Item = f64>) -> i64 {
    (shared.sum::<f64>() * 10f64.powi(SCORE_DIGITS)).round() as i64
}

/// Decimal places a score keeps.
pub const SCORE_DIGITS: i32 = 9;

/// The items for the prompt: first those mentioned in the text (`mentioned`, in their order, any
/// state), then up to `cap` open ones whose title shares words with `note_text`, each shared word
/// weighing more the fewer cached titles have it; ties go to the most recently updated. An item
/// that shares no word does not enter. No repeats.
pub fn pick_host_items(
    cached: Vec<HostItem>,
    mentioned: &[ItemRef],
    note_text: &str,
    cap: usize,
) -> Vec<HostItem> {
    let note = title_words(note_text);
    let stats = TitleStats::of(&cached, &note);
    rank_host_items(cached, mentioned, &note, cap, &stats)
}

/// `pick_host_items` for the note's `title_words`, with the weights of `stats` (computed over every
/// cached item, even those not in `cached`): `cached` may then hold only the mentioned items and
/// the open ones that share a word, which is all the choice can take.
pub fn rank_host_items(
    cached: Vec<HostItem>,
    mentioned: &[ItemRef],
    note: &HashSet<String>,
    cap: usize,
    stats: &TitleStats,
) -> Vec<HostItem> {
    let mut seen = HashSet::new();
    let (mut first, mut ranked) = (Vec::new(), Vec::new());
    for item in cached {
        if !seen.insert(item.at.clone()) {
            continue;
        }
        if let Some(at) = mentioned.iter().position(|m| *m == item.at) {
            first.push((at, item));
            continue;
        }
        if item.state != HostState::Open {
            continue;
        }
        let title = title_words(&item.title);
        let score = score(title.intersection(note).map(|w| stats.weight(w)));
        if score > 0 {
            ranked.push((score, item));
        }
    }
    first.sort_by_key(|(at, _)| *at);
    ranked.sort_by(|(a, x), (b, y)| {
        b.cmp(a)
            .then(y.updated_at.cmp(&x.updated_at))
            .then(y.at.number.cmp(&x.at.number))
    });
    first
        .into_iter()
        .map(|(_, i)| i)
        .chain(ranked.into_iter().take(cap).map(|(_, i)| i))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    #[test]
    fn repo_ref_accepts_owner_and_name() {
        for (ok, canonical) in [
            ("acme/site", "acme/site"),
            ("Acme-Org/api_de.notas", "acme-org/api_de.notas"),
        ] {
            let r: RepoRef = ok.parse().unwrap();
            assert_eq!(r.to_string(), canonical);
        }
        let r: RepoRef = "acme/site".parse().unwrap();
        assert_eq!((r.owner(), r.name()), ("acme", "site"));
        for bad in [
            "",
            "acme",
            "acme/",
            "/site",
            "a/b/c",
            "acme/si te",
            "acme/site#1",
        ] {
            assert_eq!(bad.parse::<RepoRef>(), Err(HostRefError::Repo), "{bad:?}");
        }
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(json, "\"acme/site\"");
        assert_eq!(serde_json::from_str::<RepoRef>(&json).unwrap(), r);
        assert!(serde_json::from_str::<RepoRef>("\"acme/si te\"").is_err());
        // A single spelling: lowercase, also when coming from JSON.
        let upper: RepoRef = "Acme/Site".parse().unwrap();
        assert_eq!(upper, r);
        assert_eq!(upper.to_string(), "acme/site");
        let from_json: RepoRef = serde_json::from_str("\"ACME/Site\"").unwrap();
        assert_eq!(serde_json::to_string(&from_json).unwrap(), "\"acme/site\"");
        let item: ItemRef = "Acme/Site#12".parse().unwrap();
        assert_eq!(item.to_string(), "acme/site#12");
    }

    #[test]
    fn repo_ref_rejects_dot_parts() {
        for bad in ["../user", "./x", "acme/..", "acme/.", "./.", "../.."] {
            assert_eq!(bad.parse::<RepoRef>(), Err(HostRefError::Repo), "{bad:?}");
        }
        assert!("../user#1".parse::<ItemRef>().is_err());
        for ok in ["acme/.github", "a.b/c.d", "acme/..x", ".acme/x"] {
            assert!(ok.parse::<RepoRef>().is_ok(), "{ok:?}");
        }
    }

    #[test]
    fn item_ref_round_trips() {
        let i: ItemRef = "acme/site#12".parse().unwrap();
        assert_eq!((i.repo.to_string(), i.number), ("acme/site".into(), 12));
        assert_eq!(i.to_string(), "acme/site#12");
        for bad in [
            "acme/site#0",
            "acme/site#x",
            "#12",
            "acme/site",
            "acme#12",
            "acme/site#+12",
            "acme/site#012",
            "acme/site#",
        ] {
            assert_eq!(bad.parse::<ItemRef>(), Err(HostRefError::Item), "{bad:?}");
        }
        let json = serde_json::to_string(&i).unwrap();
        assert_eq!(json, "\"acme/site#12\"");
        assert_eq!(serde_json::from_str::<ItemRef>(&json).unwrap(), i);
    }

    #[test]
    fn stale_only_when_closed_after_the_item() {
        let item = |state, closed: Option<&str>| HostItem {
            at: "acme/site#12".parse().unwrap(),
            kind: HostItemKind::PullRequest,
            title: "Migração".into(),
            state,
            url: "https://github.com/acme/site/pull/12".into(),
            updated_at: t("2026-12-18T15:00:00Z"),
            closed_at: closed.map(t),
        };
        let claim = t("2026-12-18T14:00:00Z");
        assert!(!stale(&item(HostState::Open, None), claim));
        assert!(stale(
            &item(HostState::Closed, Some("2026-12-18T15:00:00Z")),
            claim
        ));
        assert!(!stale(
            &item(HostState::Closed, Some("2026-12-18T13:00:00Z")),
            claim
        ));
        assert!(stale(
            &item(HostState::Merged, Some("2026-12-18T15:00:00Z")),
            claim
        ));
        assert!(!stale(
            &item(HostState::Merged, Some("2026-12-18T13:00:00Z")),
            claim
        ));
        assert!(stale(&item(HostState::Closed, None), claim));
        assert!(!stale(
            &item(HostState::Closed, Some("2026-12-18T14:00:00Z")),
            claim
        ));
    }

    fn cached(at: &str, state: HostState, updated: &str, title: &str) -> HostItem {
        HostItem {
            at: at.parse().unwrap(),
            kind: HostItemKind::Issue,
            title: title.into(),
            state,
            url: String::new(),
            updated_at: t(updated),
            closed_at: None,
        }
    }

    fn refs(items: &[HostItem]) -> Vec<String> {
        items.iter().map(|i| i.at.to_string()).collect()
    }

    fn mention(s: &[&str]) -> Vec<ItemRef> {
        s.iter().map(|m| m.parse().unwrap()).collect()
    }

    const DAY1: &str = "2026-12-01T10:00:00Z";
    const DAY2: &str = "2026-12-02T10:00:00Z";
    const DAY3: &str = "2026-12-03T10:00:00Z";

    #[test]
    fn mentioned_items_come_first_in_any_state_then_matching_open_ones() {
        let items = vec![
            cached("acme/site#1", HostState::Open, DAY1, "Migração do banco"),
            cached("acme/site#2", HostState::Merged, DAY2, "Tela de login"),
            cached("acme/site#3", HostState::Open, DAY3, "Relatório mensal"),
            cached("acme/site#4", HostState::Closed, DAY3, "Migração do banco"),
        ];
        let got = pick_host_items(
            items,
            &mention(&["acme/site#2", "acme/site#99"]),
            "a migração do banco não é só cópia",
            HOST_ITEM_CAP,
        );
        // #4 matches but is closed and not mentioned; #3 shares no word.
        assert_eq!(refs(&got), ["acme/site#2", "acme/site#1"]);
    }

    #[test]
    fn without_a_shared_word_only_the_mentioned_ones_enter() {
        let items = vec![
            cached("acme/site#1", HostState::Open, DAY1, "Migração do banco"),
            cached("acme/site#2", HostState::Open, DAY2, "Tela de login"),
        ];
        assert!(pick_host_items(items.clone(), &[], "comprar pão", HOST_ITEM_CAP).is_empty());
        assert_eq!(
            refs(&pick_host_items(
                items,
                &mention(&["acme/site#2"]),
                "comprar pão",
                HOST_ITEM_CAP
            )),
            ["acme/site#2"]
        );
    }

    #[test]
    fn words_match_without_case_or_accents() {
        for (note, title) in [
            ("a migração", "MIGRACAO do servidor"),
            ("revisar a ação", "Acao de exportar"),
            ("água viva", "Ícone da agua some"),
            ("Exportação", "exportacao lenta"),
            // Accents typed as combining marks (NFD, as macOS and some pages paste them).
            ("a migrac\u{327}a\u{303}o", "Migração do servidor"),
            ("revisar a ação", "Ac\u{327}a\u{303}o de exportar"),
        ] {
            let items = vec![cached("acme/site#1", HostState::Open, DAY1, title)];
            assert_eq!(
                refs(&pick_host_items(items, &[], note, HOST_ITEM_CAP)),
                ["acme/site#1"],
                "{note:?} should match {title:?}"
            );
        }
    }

    #[test]
    fn short_words_and_stopwords_do_not_match() {
        let items = vec![cached(
            "acme/site#1",
            HostState::Open,
            DAY1,
            "Não é só para nós, com ele e the app",
        )];
        let got = pick_host_items(items, &[], "não é só para nós com a the e o", HOST_ITEM_CAP);
        assert!(got.is_empty(), "{:?}", refs(&got));
    }

    #[test]
    fn a_rare_shared_word_weighs_more_than_a_common_one() {
        let items = vec![
            cached("acme/site#1", HostState::Open, DAY3, "Banco lento no login"),
            cached(
                "acme/site#2",
                HostState::Open,
                DAY1,
                "Banco lento na exportação",
            ),
            cached("acme/site#3", HostState::Open, DAY2, "Banco lento na busca"),
        ];
        let got = pick_host_items(items, &[], "a exportação do banco", HOST_ITEM_CAP);
        // #2 shares the rare word; the others share only «banco», newest first.
        assert_eq!(refs(&got), ["acme/site#2", "acme/site#1", "acme/site#3"]);
    }

    #[test]
    fn the_cap_keeps_the_best_and_ties_go_to_the_most_recently_updated() {
        let items: Vec<HostItem> = (1..=20)
            .map(|n| {
                let mut i = cached(
                    &format!("acme/site#{n}"),
                    HostState::Open,
                    DAY1,
                    "Migração do banco",
                );
                i.updated_at += chrono::Duration::minutes(n);
                i
            })
            .collect();
        let got = pick_host_items(items, &mention(&["acme/site#1"]), "migração", HOST_ITEM_CAP);
        let expected: Vec<String> = std::iter::once(1)
            .chain((9..=20).rev())
            .map(|n| format!("acme/site#{n}"))
            .collect();
        assert_eq!(refs(&got), expected);
    }

    #[test]
    fn five_hundred_cached_items_are_picked_quickly() {
        let items: Vec<HostItem> = (1..=500)
            .map(|n| {
                let title = format!("Migração número {n} do banco de dados da cooperativa {n}");
                cached(&format!("acme/site#{n}"), HostState::Open, DAY1, &title)
            })
            .collect();
        let start = std::time::Instant::now();
        let got = pick_host_items(items, &[], "migração do banco da cooperativa", 12);
        assert_eq!(got.len(), 12);
        assert!(start.elapsed() < std::time::Duration::from_millis(200));
    }

    #[test]
    fn item_ref_of_reads_issue_and_pull_request_names() {
        let entity = |kind, name: &str| Entity {
            id: crate::ids::EntityId::new(t("2026-12-18T10:00:00Z")),
            kind,
            name: name.into(),
        };
        assert_eq!(
            item_ref_of(&entity(EntityKind::Issue, "acme/site#12")),
            Some("acme/site#12".parse().unwrap())
        );
        assert_eq!(
            item_ref_of(&entity(EntityKind::PullRequest, "Acme/Site#7")),
            Some("acme/site#7".parse().unwrap())
        );
        assert_eq!(
            item_ref_of(&entity(EntityKind::Topic, "acme/site#12")),
            None
        );
        assert_eq!(item_ref_of(&entity(EntityKind::Issue, "texto")), None);
    }
}
