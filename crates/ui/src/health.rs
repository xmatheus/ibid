//! How the organizer and the GitHub read are doing, and the warning banner that calls for. Pure:
//! the worker counts the failures; the window shows them.

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use ibid_core::host::RepoRef;
use ibid_core::ids::MessageId;
use ibid_core::model::StructureFailure;
use ibid_core::ports::HostError;

/// Whoever organizes the notes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ProviderHealth {
    #[default]
    Ready,
    /// No provider in the settings (`ibid config provider …`).
    NotConfigured,
    /// Configured, but its program is not on the `PATH`. `provider`: the name in the settings.
    Missing { provider: String },
    /// The program answered that it is logged out, since `since`.
    LoggedOut { since: DateTime<Utc> },
    /// The program could not reach the model over the network, since `since`.
    Offline { since: DateTime<Utc> },
    /// The model did not answer, with no known cause, since `since`.
    NoAnswer { since: DateTime<Utc> },
}

impl ProviderHealth {
    /// No answer from the model now: since when.
    pub fn down_since(&self) -> Option<DateTime<Utc>> {
        match self {
            Self::LoggedOut { since } | Self::Offline { since } | Self::NoAnswer { since } => {
                Some(*since)
            }
            Self::Ready | Self::NotConfigured | Self::Missing { .. } => None,
        }
    }
}

/// The read of GitHub issues and PRs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum HostHealth {
    /// Before the first read of this session.
    #[default]
    NotYet,
    /// Without the `gh` program: the status line stays empty.
    NoGh,
    /// No repository linked to a project: the status line stays empty.
    NoRepos,
    Reading,
    Read {
        at: DateTime<Utc>,
    },
    /// Some repository failed: each with its reason, in read order. `of`: how many were read,
    /// counting the ones that failed; `last`: when the ones that failed were last read (the oldest;
    /// if any was never read: `None`).
    Failed {
        failed: Vec<(RepoRef, HostError)>,
        of: usize,
        last: Option<DateTime<Utc>>,
    },
    /// An ibid error (the database, or the read itself) interrupted it.
    NotRead,
}

/// What «Vincular repositórios» read of its project: goes into the footer without erasing what belongs
/// to other projects.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectRead {
    /// Read now.
    pub read: Vec<RepoRef>,
    /// Unlinked now.
    pub dropped: Vec<RepoRef>,
    pub failed: Vec<(RepoRef, HostError)>,
    /// How many repositories are linked, across all projects, after linking; `None`: the
    /// database did not say, and the footer stays as it is.
    pub of: Option<usize>,
    /// The last read of the ones that failed (the oldest; if any was never read: `None`).
    pub last: Option<DateTime<Utc>>,
}

impl HostHealth {
    /// The footer after linking: the project's repositories leave it and come in as this read saw
    /// them; the others stay. `None`: stays as it is.
    pub fn with_project(&self, p: &ProjectRead, now: DateTime<Utc>) -> Option<HostHealth> {
        let of = p.of?;
        let failed_now = || HostHealth::Failed {
            failed: p.failed.clone(),
            of,
            last: p.last,
        };
        match self {
            // A read of all in progress (or without `gh`, or the ibid broke): it decides.
            HostHealth::Reading | HostHealth::NoGh | HostHealth::NotRead => None,
            _ if of == 0 => Some(HostHealth::NoRepos),
            HostHealth::Failed { failed, last, .. } => {
                let touched = |r: &RepoRef| {
                    p.read.contains(r)
                        || p.dropped.contains(r)
                        || p.failed.iter().any(|(f, _)| f == r)
                };
                let mut kept: Vec<(RepoRef, HostError)> = failed
                    .iter()
                    .filter(|(r, _)| !touched(r))
                    .cloned()
                    .collect();
                if kept.is_empty() && p.failed.is_empty() {
                    return Some(HostHealth::Read { at: now });
                }
                let last = match (kept.is_empty(), p.failed.is_empty()) {
                    (false, true) => *last,
                    (true, _) => p.last,
                    // Both: the oldest; one never read leaves it without a date.
                    (false, false) => last.zip(p.last).map(|(a, b)| a.min(b)),
                };
                kept.extend(p.failed.iter().cloned());
                Some(HostHealth::Failed {
                    failed: kept,
                    of,
                    last,
                })
            }
            _ if !p.failed.is_empty() => Some(failed_now()),
            HostHealth::NoRepos => Some(HostHealth::Read { at: now }),
            _ => None,
        }
    }
}

/// Trying again may give another result: not for the repository that does not exist or changed its
/// name (only by linking another).
pub fn retry_helps(e: &HostError) -> bool {
    match e {
        HostError::NotFound | HostError::Renamed { .. } => false,
        HostError::Unavailable
        | HostError::NoAccount(_)
        | HostError::CannotRun
        | HostError::Timeout
        | HostError::Offline
        | HostError::RateLimited
        | HostError::BadResponse
        | HostError::Cancelled
        | HostError::Failed(_) => true,
    }
}

/// The top banner: a problem of the whole app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Banner {
    NotConfigured,
    Missing { provider: String },
    LoggedOut,
    Offline,
    NoAnswer,
}

/// The model not answering: the cause of the most recent failure and since when (the first of the
/// run).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Down {
    pub why: StructureFailure,
    pub since: DateTime<Utc>,
}

/// After an organizing failure at `at`: the organizer's failures continue (or start) the outage.
/// Taking too long (`Timeout`) continues an outage; alone it starts none, but right after another
/// one (`timeout_before`, with no answer between the two) it starts the outage with no known cause,
/// since the first one: it is the network down without the model's program noticing. Any other
/// failure is an answer, and ends it.
pub fn after_failure(
    down: Option<Down>,
    why: StructureFailure,
    at: DateTime<Utc>,
    timeout_before: Option<DateTime<Utc>>,
) -> Option<Down> {
    if why == StructureFailure::Timeout {
        return down.or(timeout_before.map(|since| Down { why, since }));
    }
    let provider = matches!(
        why,
        StructureFailure::ProviderUnavailable
            | StructureFailure::ProviderLoggedOut
            | StructureFailure::ProviderOffline
    );
    provider.then(|| Down {
        why,
        since: down.map_or(at, |d| d.since),
    })
}

/// `configured`: the provider in the settings; `found`: its program was found.
pub fn provider_health(
    down: Option<Down>,
    configured: Option<&str>,
    found: bool,
) -> ProviderHealth {
    let Some(provider) = configured else {
        return ProviderHealth::NotConfigured;
    };
    if !found {
        return ProviderHealth::Missing {
            provider: provider.to_owned(),
        };
    }
    match down {
        None => ProviderHealth::Ready,
        Some(Down { why, since }) => match why {
            StructureFailure::ProviderLoggedOut => ProviderHealth::LoggedOut { since },
            StructureFailure::ProviderOffline => ProviderHealth::Offline { since },
            _ => ProviderHealth::NoAnswer { since },
        },
    }
}

/// How long to wait since the last attempt, with no answer from the model, to try again: 1, 2 and 5
/// minutes, then every 15. `probes`: how many there have been in this outage.
pub fn probe_gap(probes: u32) -> Duration {
    Duration::minutes(match probes {
        0 => 1,
        1 => 2,
        2 => 5,
        _ => 15,
    })
}

/// How many times per session a message with no answer from the model is retried on its own.
pub const MAX_RETRIES: u32 = 5;

/// What the organizing thread does on each warning, before organizing the queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// These stalled ones go back to the queue; then the queue is organized.
    Requeue(Vec<MessageId>),
    /// While down, one note goes to see whether it is back: the oldest in the queue (`None`) or,
    /// with none waiting, this stalled one, which goes back to the queue.
    Probe(Option<MessageId>),
    /// Down and with no probe: no one is called.
    Stop,
}

/// What the organizing thread knows on each warning.
#[derive(Debug, Clone, Copy)]
pub struct Poked<'a> {
    /// No answer from the model now (any cause).
    pub down: bool,
    /// There is a note in the queue.
    pub waiting: bool,
    /// The ones stalled for lack of a model answer, from oldest to newest.
    pub stalled: &'a [MessageId],
    /// The warning asks to try the stalled ones (the 60 s one, on opening or "Tentar agora").
    pub retry: bool,
    /// Down, the probe is due or the person asked.
    pub probe: bool,
}

/// While down, only the probe calls the model, and a waiting note goes before a stalled one (the
/// stalled one may be the one that takes long, and the new one may answer). While up, the request
/// to try returns the stalled ones to the queue, each up to `MAX_RETRIES` times.
pub fn plan(p: &Poked, tries: &mut HashMap<MessageId, u32>) -> Plan {
    if p.down {
        return match (p.retry && p.probe, p.waiting, p.stalled.last()) {
            (false, _, _) => Plan::Stop,
            (true, true, _) => Plan::Probe(None),
            (true, false, Some(newest)) => Plan::Probe(Some(*newest)),
            (true, false, None) => Plan::Stop,
        };
    }
    if !p.retry {
        return Plan::Requeue(vec![]);
    }
    Plan::Requeue(count_tries(p.stalled.iter().copied(), tries))
}

/// The ones that still have an attempt, counting this one.
fn count_tries(
    ids: impl Iterator<Item = MessageId>,
    tries: &mut HashMap<MessageId, u32>,
) -> Vec<MessageId> {
    ids.filter(|id| {
        let n = tries.entry(*id).or_default();
        let left = *n < MAX_RETRIES;
        if left {
            *n += 1;
        }
        left
    })
    .collect()
}

/// The model is back: the stalled ones go back to the queue. `stalled`: each one and whether the
/// most recent failure was taking too long; those keep their attempts, so a note that always takes
/// long does not restart the outage on every return without limit. The others restart the count.
pub fn recovered(
    stalled: &[(MessageId, bool)],
    tries: &mut HashMap<MessageId, u32>,
) -> Vec<MessageId> {
    tries.retain(|id, _| stalled.iter().any(|(s, slow)| s == id && *slow));
    count_tries(stalled.iter().map(|(id, _)| *id), tries)
}

/// Keep organizing the queue: while down (any cause), only the probe's note goes.
pub fn keep_draining(down: bool, probing: bool) -> bool {
    probing || !down
}

/// The database failed to save what the model answered for `id`: the second time the note leaves
/// the queue as an ibid error, so the model is not called again on every warning.
pub fn give_up(errors: &mut HashMap<MessageId, u32>, id: MessageId) -> bool {
    let n = errors.entry(id).or_default();
    *n += 1;
    *n >= 2
}

/// At most one banner; the organizer's problems come first. GitHub's go in the sidebar status line,
/// not in a banner.
pub fn banner(p: &ProviderHealth) -> Option<Banner> {
    match p {
        ProviderHealth::Ready => None,
        ProviderHealth::NotConfigured => Some(Banner::NotConfigured),
        ProviderHealth::Missing { provider } => Some(Banner::Missing {
            provider: provider.clone(),
        }),
        ProviderHealth::LoggedOut { .. } => Some(Banner::LoggedOut),
        ProviderHealth::Offline { .. } => Some(Banner::Offline),
        ProviderHealth::NoAnswer { .. } => Some(Banner::NoAnswer),
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_link_changes_only_the_repositories_of_its_project_in_the_footer() {
        let at = |s: &str| chrono::DateTime::parse_from_rfc3339(s).unwrap().to_utc();
        let r = |s: &str| -> RepoRef { s.parse().unwrap() };
        let now = at("2026-12-18T15:00:00Z");
        let old = at("2026-12-18T14:00:00Z");
        let other = (r("cooperativa-sul/portal"), HostError::Offline);
        let gone = (
            r("cooperativa-sul/site"),
            HostError::Renamed {
                now: "cooperativa-sul/site-novo".into(),
            },
        );
        let before = HostHealth::Failed {
            failed: vec![other.clone(), gone.clone()],
            of: 5,
            last: Some(old),
        };
        // Linked the new name and unlinked the old one: the other project's failure stays, this
        // one's leaves.
        let read = ProjectRead {
            read: vec![r("cooperativa-sul/site-novo")],
            dropped: vec![r("cooperativa-sul/site")],
            failed: vec![],
            of: Some(5),
            last: None,
        };
        assert_eq!(
            before.with_project(&read, now),
            Some(HostHealth::Failed {
                failed: vec![other.clone()],
                of: 5,
                last: Some(old),
            })
        );
        // It was the only failure: the footer goes back to «lido».
        let only = HostHealth::Failed {
            failed: vec![gone.clone()],
            of: 4,
            last: Some(old),
        };
        assert_eq!(
            only.with_project(&read, now),
            Some(HostHealth::Read { at: now })
        );
        // Read before and this read failed on one: the failure comes in with the total of all
        // projects.
        let fresh = HostHealth::Read { at: old };
        let bad = ProjectRead {
            read: vec![],
            dropped: vec![],
            failed: vec![other.clone()],
            of: Some(6),
            last: None,
        };
        assert_eq!(
            fresh.with_project(&bad, now),
            Some(HostHealth::Failed {
                failed: vec![other],
                of: 6,
                last: None,
            })
        );
        // Read and nothing failed: stays as it was; the last one unlinked: none linked.
        assert_eq!(fresh.with_project(&read, now), None);
        let none = ProjectRead {
            of: Some(0),
            ..read.clone()
        };
        assert_eq!(only.with_project(&none, now), Some(HostHealth::NoRepos));
        // The database did not say how many are linked: the footer stays, never «nenhum vinculado».
        let unknown = ProjectRead {
            of: None,
            ..read.clone()
        };
        assert_eq!(only.with_project(&unknown, now), None);
        assert_eq!(HostHealth::Reading.with_project(&bad, now), None);
    }

    use super::*;

    fn t(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    const CLAUDE: Option<&str> = Some("claude");

    fn down(why: StructureFailure, since: &str) -> Option<Down> {
        Some(Down {
            why,
            since: t(since),
        })
    }

    #[test]
    fn without_a_provider_setting_it_is_not_configured_even_if_found_or_down() {
        assert_eq!(
            provider_health(None, None, false),
            ProviderHealth::NotConfigured
        );
        let d = down(StructureFailure::ProviderOffline, "2026-12-18T17:20:00Z");
        assert_eq!(
            provider_health(d, None, true),
            ProviderHealth::NotConfigured
        );
    }

    #[test]
    fn configured_and_not_found_is_missing_with_the_provider_even_if_down() {
        let missing = ProviderHealth::Missing {
            provider: "claude".into(),
        };
        assert_eq!(provider_health(None, CLAUDE, false), missing);
        let d = down(StructureFailure::ProviderLoggedOut, "2026-12-18T17:20:00Z");
        assert_eq!(provider_health(d, CLAUDE, false), missing);
    }

    #[test]
    fn each_cause_has_its_state_and_keeps_the_start_of_the_outage() {
        let since = t("2026-12-18T17:20:00Z");
        for (why, want) in [
            (
                StructureFailure::ProviderLoggedOut,
                ProviderHealth::LoggedOut { since },
            ),
            (
                StructureFailure::ProviderOffline,
                ProviderHealth::Offline { since },
            ),
            (
                StructureFailure::ProviderUnavailable,
                ProviderHealth::NoAnswer { since },
            ),
        ] {
            let d = after_failure(None, why, since, None);
            let d = after_failure(d, why, t("2026-12-18T17:31:00Z"), None);
            assert_eq!(provider_health(d, CLAUDE, true), want, "{why:?}");
        }
        assert_eq!(provider_health(None, CLAUDE, true), ProviderHealth::Ready);
    }

    #[test]
    fn the_newest_cause_wins_and_the_outage_keeps_its_start() {
        let d = after_failure(
            None,
            StructureFailure::ProviderOffline,
            t("2026-12-18T17:20:00Z"),
            None,
        );
        let d = after_failure(
            d,
            StructureFailure::ProviderLoggedOut,
            t("2026-12-18T17:31:00Z"),
            None,
        );
        assert_eq!(
            provider_health(d, CLAUDE, true),
            ProviderHealth::LoggedOut {
                since: t("2026-12-18T17:20:00Z")
            }
        );
    }

    #[test]
    fn a_failure_that_is_an_answer_ends_the_outage() {
        // An unreadable answer was an answer; the ibid's error is not the model's.
        for other in [
            StructureFailure::InvalidResponse,
            StructureFailure::Internal,
        ] {
            let d = down(StructureFailure::ProviderOffline, "2026-12-18T17:20:00Z");
            assert_eq!(
                after_failure(d, other, t("2026-12-18T17:31:00Z"), None),
                None,
                "{other:?}"
            );
        }
    }

    #[test]
    fn two_timeouts_in_a_row_start_the_no_answer_outage_and_one_does_not() {
        let first = t("2026-12-18T17:20:00Z");
        let second = t("2026-12-18T17:22:00Z");
        let timeout = StructureFailure::Timeout;
        assert_eq!(after_failure(None, timeout, first, None), None, "just one");
        let d = after_failure(None, timeout, second, Some(first));
        assert_eq!(
            provider_health(d, CLAUDE, true),
            ProviderHealth::NoAnswer { since: first },
            "two in a row: since the first"
        );
        // While down, taking long is not an answer: the outage continues, with the cause it had.
        let offline = down(StructureFailure::ProviderOffline, "2026-12-18T17:10:00Z");
        assert_eq!(after_failure(offline, timeout, second, None), offline);
    }

    fn id(n: i64) -> MessageId {
        MessageId::new(t("2026-12-18T17:00:00Z") + Duration::seconds(n))
    }

    /// Each row: down, note waiting, stalled, request to try the stalled, probe (due or asked) and
    /// what to do.
    #[test]
    fn each_poke_decides_what_goes_to_the_model() {
        let (a, b) = (id(1), id(2));
        let none = HashMap::new();
        type Row<'a> = (bool, bool, &'a [MessageId], bool, bool, Plan);
        let rows: &[Row] = &[
            // Up: the queue goes on; with the request, the stalled ones go back.
            (false, false, &[], false, false, Plan::Requeue(vec![])),
            (false, true, &[a, b], false, false, Plan::Requeue(vec![])),
            (
                false,
                false,
                &[a, b],
                true,
                false,
                Plan::Requeue(vec![a, b]),
            ),
            // Down, with no probe: no one is called, not even the new note.
            (true, true, &[a, b], false, false, Plan::Stop),
            (true, true, &[a, b], true, false, Plan::Stop),
            // Probe: the waiting one goes before any stalled one.
            (true, true, &[a, b], true, true, Plan::Probe(None)),
            // With none waiting, the newest stalled one goes back to the queue.
            (true, false, &[a, b], true, true, Plan::Probe(Some(b))),
            (true, false, &[], true, true, Plan::Stop),
        ];
        for (down, waiting, stalled, retry, probe, want) in rows {
            let mut tries = none.clone();
            let p = Poked {
                down: *down,
                waiting: *waiting,
                stalled,
                retry: *retry,
                probe: *probe,
            };
            assert_eq!(
                &plan(&p, &mut tries),
                want,
                "{down} {waiting} {stalled:?} {retry} {probe}"
            );
        }
    }

    #[test]
    fn a_stalled_note_goes_back_at_most_max_retries_times() {
        let a = id(1);
        let mut tries = HashMap::new();
        let p = Poked {
            down: false,
            waiting: false,
            stalled: &[a],
            retry: true,
            probe: false,
        };
        for _ in 0..MAX_RETRIES {
            assert_eq!(plan(&p, &mut tries), Plan::Requeue(vec![a]));
        }
        assert_eq!(plan(&p, &mut tries), Plan::Requeue(vec![]));
    }

    #[test]
    fn on_recovery_the_slow_notes_keep_their_tries_and_the_others_start_over() {
        let (slow, offline) = (id(1), id(2));
        let mut tries = HashMap::from([(slow, MAX_RETRIES), (offline, MAX_RETRIES)]);
        let back = recovered(&[(slow, true), (offline, false)], &mut tries);
        assert_eq!(
            back,
            [offline],
            "the one that took long already used its attempts"
        );
        assert_eq!(tries[&slow], MAX_RETRIES);
        assert_eq!(tries[&offline], 1);
    }

    #[test]
    fn the_queue_drains_only_while_up_or_for_the_probe() {
        assert!(keep_draining(false, false));
        assert!(keep_draining(true, true));
        assert!(!keep_draining(true, false), "down (any cause), stop");
    }

    #[test]
    fn a_note_whose_store_fails_twice_is_given_up() {
        let a = id(1);
        let mut errors = HashMap::new();
        assert!(
            !give_up(&mut errors, a),
            "the first one: tries on the next warning"
        );
        assert!(
            give_up(&mut errors, a),
            "the second one: ibid error, the queue goes on"
        );
    }

    #[test]
    fn probes_wait_one_two_five_then_fifteen_minutes() {
        let gaps: Vec<i64> = (0..6).map(|n| probe_gap(n).num_minutes()).collect();
        assert_eq!(gaps, [1, 2, 5, 15, 15, 15]);
    }

    #[test]
    fn each_provider_problem_has_its_banner() {
        let since = t("2026-12-18T17:20:00Z");
        assert_eq!(banner(&ProviderHealth::Ready), None);
        assert_eq!(
            banner(&ProviderHealth::NotConfigured),
            Some(Banner::NotConfigured)
        );
        assert_eq!(
            banner(&ProviderHealth::Missing {
                provider: "claude".into()
            }),
            Some(Banner::Missing {
                provider: "claude".into()
            })
        );
        assert_eq!(
            banner(&ProviderHealth::LoggedOut { since }),
            Some(Banner::LoggedOut)
        );
        assert_eq!(
            banner(&ProviderHealth::Offline { since }),
            Some(Banner::Offline)
        );
        assert_eq!(
            banner(&ProviderHealth::NoAnswer { since }),
            Some(Banner::NoAnswer)
        );
    }
}
