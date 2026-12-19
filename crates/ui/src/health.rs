//! Como estão quem organiza e a leitura do GitHub, e a faixa de aviso que isso pede. Puro: quem
//! conta as falhas é o trabalhador; quem mostra é a janela.

use chrono::{DateTime, Duration, Utc};
use ibid_core::host::RepoRef;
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

/// No máximo uma faixa; os problemas de quem organiza vêm antes. Os do GitHub ficam na linha de
/// estado da barra lateral, não numa faixa.
pub fn banner(p: &ProviderHealth, _h: &HostHealth) -> Option<Banner> {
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

    #[test]
    fn probes_wait_one_two_five_then_fifteen_minutes() {
        let gaps: Vec<i64> = (0..6).map(|n| probe_gap(n).num_minutes()).collect();
        assert_eq!(gaps, [1, 2, 5, 15, 15, 15]);
    }

    #[test]
    fn each_provider_problem_has_its_banner() {
        let since = t("2026-12-18T17:20:00Z");
        let h = HostHealth::NoGh;
        assert_eq!(banner(&ProviderHealth::Ready, &h), None);
        assert_eq!(
            banner(&ProviderHealth::NotConfigured, &h),
            Some(Banner::NotConfigured)
        );
        assert_eq!(
            banner(
                &ProviderHealth::Missing {
                    provider: "claude".into()
                },
                &h
            ),
            Some(Banner::Missing {
                provider: "claude".into()
            })
        );
        assert_eq!(
            banner(&ProviderHealth::LoggedOut { since }, &h),
            Some(Banner::LoggedOut)
        );
        assert_eq!(
            banner(&ProviderHealth::Offline { since }, &h),
            Some(Banner::Offline)
        );
        assert_eq!(
            banner(&ProviderHealth::NoAnswer { since }, &h),
            Some(Banner::NoAnswer)
        );
    }

    #[test]
    fn github_problems_never_take_the_banner_and_provider_problems_win() {
        let failed = HostHealth::Failed {
            failed: vec![("cooperativa-sul/site".parse().unwrap(), HostError::Offline)],
            of: 1,
            last: Some(t("2026-12-18T17:18:00Z")),
        };
        for h in [
            HostHealth::NotYet,
            HostHealth::NoGh,
            HostHealth::NoRepos,
            HostHealth::NotRead,
            HostHealth::Reading,
            HostHealth::Read {
                at: t("2026-12-18T17:18:00Z"),
            },
            failed.clone(),
        ] {
            assert_eq!(banner(&ProviderHealth::Ready, &h), None, "{h:?}");
        }
        assert_eq!(
            banner(&ProviderHealth::NotConfigured, &failed),
            Some(Banner::NotConfigured)
        );
    }
}
