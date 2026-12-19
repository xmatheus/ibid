//! Como estão quem organiza e a leitura do GitHub, e a faixa de aviso que isso pede. Puro: quem
//! conta as falhas é o trabalhador; quem mostra é a janela.

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use ibid_core::host::RepoRef;
use ibid_core::ids::MessageId;
use ibid_core::model::StructureFailure;
use ibid_core::ports::HostError;

/// Quem organiza as notas.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ProviderHealth {
    #[default]
    Ready,
    /// Nenhum provedor nas configurações (`ibid config provider …`).
    NotConfigured,
    /// Configurado, mas o programa dele não está no `PATH`. `provider`: o nome nas configurações.
    Missing { provider: String },
    /// O programa respondeu que está sem login, desde `since`.
    LoggedOut { since: DateTime<Utc> },
    /// O programa não conseguiu falar com o modelo pela rede, desde `since`.
    Offline { since: DateTime<Utc> },
    /// O modelo não respondeu, sem causa conhecida, desde `since`.
    NoAnswer { since: DateTime<Utc> },
}

impl ProviderHealth {
    /// Sem resposta do modelo agora: desde quando.
    pub fn down_since(&self) -> Option<DateTime<Utc>> {
        match self {
            Self::LoggedOut { since } | Self::Offline { since } | Self::NoAnswer { since } => {
                Some(*since)
            }
            Self::Ready | Self::NotConfigured | Self::Missing { .. } => None,
        }
    }
}

/// A leitura de issues e PRs do GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum HostHealth {
    /// Antes da primeira leitura desta sessão.
    #[default]
    NotYet,
    /// Sem o programa `gh`: a linha de estado fica vazia.
    NoGh,
    /// Nenhum repositório ligado a um projeto: a linha de estado fica vazia.
    NoRepos,
    Reading,
    Read {
        at: DateTime<Utc>,
    },
    /// Algum repositório não deu: cada um com o motivo, na ordem da leitura. `of`: quantos foram
    /// lidos, contando os que falharam; `last`: quando os que falharam foram lidos pela última
    /// vez (o mais antigo; algum nunca: `None`).
    Failed {
        failed: Vec<(RepoRef, HostError)>,
        of: usize,
        last: Option<DateTime<Utc>>,
    },
    /// Um erro do ibid (o banco, ou a própria leitura) a interrompeu.
    NotRead,
}

/// O que «Ligar repositórios» leu do projeto dele: entra no rodapé sem apagar o que é de outros
/// projetos.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectRead {
    /// Lidos agora.
    pub read: Vec<RepoRef>,
    /// Desligados agora.
    pub dropped: Vec<RepoRef>,
    pub failed: Vec<(RepoRef, HostError)>,
    /// Quantos repositórios estão ligados, a todos os projetos, depois de ligar.
    pub of: usize,
    /// A última leitura dos que falharam (o mais antigo; algum nunca: `None`).
    pub last: Option<DateTime<Utc>>,
}

impl HostHealth {
    /// O rodapé depois de ligar: os repositórios do projeto saem dele e entram como esta leitura
    /// os viu; os outros ficam. `None`: fica como está.
    pub fn with_project(&self, p: &ProjectRead, now: DateTime<Utc>) -> Option<HostHealth> {
        let failed_now = || HostHealth::Failed {
            failed: p.failed.clone(),
            of: p.of,
            last: p.last,
        };
        match self {
            // Uma leitura de todos em curso (ou sem `gh`, ou o ibid quebrou): ela decide.
            HostHealth::Reading | HostHealth::NoGh | HostHealth::NotRead => None,
            _ if p.of == 0 => Some(HostHealth::NoRepos),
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
                    // Os dois: o mais antigo; um nunca lido deixa sem data.
                    (false, false) => last.zip(p.last).map(|(a, b)| a.min(b)),
                };
                kept.extend(p.failed.iter().cloned());
                Some(HostHealth::Failed {
                    failed: kept,
                    of: p.of,
                    last,
                })
            }
            _ if !p.failed.is_empty() => Some(failed_now()),
            HostHealth::NoRepos => Some(HostHealth::Read { at: now }),
            _ => None,
        }
    }
}

/// Tentar de novo pode dar outro resultado: não para o repositório que não existe ou mudou de
/// nome (só ligando outro).
pub fn retry_helps(e: &HostError) -> bool {
    match e {
        HostError::NotFound | HostError::Renamed { .. } => false,
        HostError::Unavailable
        | HostError::CannotRun
        | HostError::Timeout
        | HostError::Offline
        | HostError::RateLimited
        | HostError::BadResponse
        | HostError::Cancelled
        | HostError::Failed(_) => true,
    }
}

/// A faixa do topo: um problema do app inteiro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Banner {
    NotConfigured,
    Missing { provider: String },
    LoggedOut,
    Offline,
    NoAnswer,
}

/// O modelo sem responder: a causa da falha mais recente e desde quando (a primeira seguida).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Down {
    pub why: StructureFailure,
    pub since: DateTime<Utc>,
}

/// Depois de uma falha de organizar em `at`: as de quem organiza continuam (ou começam) a queda.
/// Demorar demais (`Timeout`) continua uma queda; sozinho não começa nenhuma, mas logo depois de
/// outro (`timeout_before`, sem resposta entre os dois) começa a queda sem causa conhecida, desde
/// o primeiro: é a rede caída sem o programa do modelo perceber. Qualquer outra falha é uma
/// resposta, e acaba com ela.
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

/// `configured`: o provedor nas configurações; `found`: o programa dele foi achado.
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

/// Quanto esperar desde a última tentativa, sem resposta do modelo, para tentar de novo: 1, 2 e 5
/// minutos, depois de 15 em 15. `probes`: quantas já houve nesta queda.
pub fn probe_gap(probes: u32) -> Duration {
    Duration::minutes(match probes {
        0 => 1,
        1 => 2,
        2 => 5,
        _ => 15,
    })
}

/// Quantas vezes por sessão uma mensagem sem resposta do modelo é tentada de novo sozinha.
pub const MAX_RETRIES: u32 = 5;

/// O que a thread de organizar faz a cada aviso, antes de organizar a fila.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// Estas paradas voltam para a fila; depois a fila é organizada.
    Requeue(Vec<MessageId>),
    /// Fora do ar, uma nota vai para ver se voltou: a mais antiga na fila (`None`) ou, sem
    /// nenhuma esperando, esta parada, que volta para a fila.
    Probe(Option<MessageId>),
    /// Fora do ar e sem sondagem: ninguém é chamado.
    Stop,
}

/// O que a thread de organizar sabe a cada aviso.
#[derive(Debug, Clone, Copy)]
pub struct Poked<'a> {
    /// Sem resposta do modelo agora (qualquer causa).
    pub down: bool,
    /// Há nota na fila.
    pub waiting: bool,
    /// As paradas por falta de resposta do modelo, da mais antiga para a mais nova.
    pub stalled: &'a [MessageId],
    /// O aviso pede para tentar as paradas (o de 60 s, ao abrir ou "Tentar agora").
    pub retry: bool,
    /// Fora do ar, a sondagem está na hora ou a pessoa pediu.
    pub probe: bool,
}

/// Fora do ar, só a sondagem chama o modelo, e uma nota que espera vai antes de uma parada (a
/// parada pode ser a que demora, e a nova talvez responda). No ar, o pedido de tentar devolve as
/// paradas à fila, cada uma até `MAX_RETRIES` vezes.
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

/// As que ainda têm tentativa, contando esta.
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

/// O modelo voltou: as paradas voltam para a fila. `stalled`: cada uma e se a falha mais recente
/// foi demorar demais; essas guardam as tentativas, para que uma nota que sempre demora não
/// recomece a queda a cada volta sem limite. As outras recomeçam a conta.
pub fn recovered(
    stalled: &[(MessageId, bool)],
    tries: &mut HashMap<MessageId, u32>,
) -> Vec<MessageId> {
    tries.retain(|id, _| stalled.iter().any(|(s, slow)| s == id && *slow));
    count_tries(stalled.iter().map(|(id, _)| *id), tries)
}

/// Seguir organizando a fila: fora do ar (qualquer causa), só a nota da sondagem vai.
pub fn keep_draining(down: bool, probing: bool) -> bool {
    probing || !down
}

/// O banco falhou ao guardar o que o modelo respondeu para `id`: na segunda vez a nota sai da
/// fila como erro do ibid, para o modelo não ser chamado de novo a cada aviso.
pub fn give_up(errors: &mut HashMap<MessageId, u32>, id: MessageId) -> bool {
    let n = errors.entry(id).or_default();
    *n += 1;
    *n >= 2
}

/// No máximo uma faixa; os problemas de quem organiza vêm antes. Os do GitHub ficam na linha de
/// estado da barra lateral, não numa faixa.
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
        // Ligou o nome novo e desligou o velho: a falha do outro projeto fica, a deste sai.
        let read = ProjectRead {
            read: vec![r("cooperativa-sul/site-novo")],
            dropped: vec![r("cooperativa-sul/site")],
            failed: vec![],
            of: 5,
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
        // Era a única falha: o rodapé volta a «lido».
        let only = HostHealth::Failed {
            failed: vec![gone.clone()],
            of: 4,
            last: Some(old),
        };
        assert_eq!(
            only.with_project(&read, now),
            Some(HostHealth::Read { at: now })
        );
        // Lido antes e esta leitura falhou num: a falha entra com o total de todos os projetos.
        let fresh = HostHealth::Read { at: old };
        let bad = ProjectRead {
            read: vec![],
            dropped: vec![],
            failed: vec![other.clone()],
            of: 6,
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
        // Lido e nada falhou: fica como estava; desligado o último: nenhum ligado.
        assert_eq!(fresh.with_project(&read, now), None);
        let none = ProjectRead {
            of: 0,
            ..read.clone()
        };
        assert_eq!(only.with_project(&none, now), Some(HostHealth::NoRepos));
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
        // Uma resposta ilegível foi uma resposta; o erro do ibid não é do modelo.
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
        assert_eq!(after_failure(None, timeout, first, None), None, "uma só");
        let d = after_failure(None, timeout, second, Some(first));
        assert_eq!(
            provider_health(d, CLAUDE, true),
            ProviderHealth::NoAnswer { since: first },
            "duas seguidas: desde a primeira"
        );
        // Fora do ar, demorar não é resposta: a queda continua, com a causa que tinha.
        let offline = down(StructureFailure::ProviderOffline, "2026-12-18T17:10:00Z");
        assert_eq!(after_failure(offline, timeout, second, None), offline);
    }

    fn id(n: i64) -> MessageId {
        MessageId::new(t("2026-12-18T17:00:00Z") + Duration::seconds(n))
    }

    /// Cada linha: fora do ar, nota esperando, paradas, pedido de tentar as paradas, sondagem
    /// (devida ou pedida) e o que fazer.
    #[test]
    fn each_poke_decides_what_goes_to_the_model() {
        let (a, b) = (id(1), id(2));
        let none = HashMap::new();
        type Row<'a> = (bool, bool, &'a [MessageId], bool, bool, Plan);
        let rows: &[Row] = &[
            // No ar: a fila segue; com o pedido, as paradas voltam.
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
            // Fora do ar, sem sondagem: ninguém é chamado, nem a nota nova.
            (true, true, &[a, b], false, false, Plan::Stop),
            (true, true, &[a, b], true, false, Plan::Stop),
            // Sondagem: a que espera vai antes de qualquer parada.
            (true, true, &[a, b], true, true, Plan::Probe(None)),
            // Sem nenhuma esperando, a parada mais nova volta para a fila.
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
        assert_eq!(back, [offline], "a que demorou já usou as tentativas");
        assert_eq!(tries[&slow], MAX_RETRIES);
        assert_eq!(tries[&offline], 1);
    }

    #[test]
    fn the_queue_drains_only_while_up_or_for_the_probe() {
        assert!(keep_draining(false, false));
        assert!(keep_draining(true, true));
        assert!(
            !keep_draining(true, false),
            "fora do ar (qualquer causa), para"
        );
    }

    #[test]
    fn a_note_whose_store_fails_twice_is_given_up() {
        let a = id(1);
        let mut errors = HashMap::new();
        assert!(
            !give_up(&mut errors, a),
            "a primeira: tenta no próximo aviso"
        );
        assert!(
            give_up(&mut errors, a),
            "a segunda: erro do ibid, segue a fila"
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
