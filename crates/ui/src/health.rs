//! Como estão quem organiza e a leitura do GitHub, e a faixa de aviso que isso pede. Puro: quem
//! conta as falhas é o trabalhador; quem mostra é a janela.

use chrono::{DateTime, Utc};
use ibid_core::model::StructureFailure;
use ibid_core::ports::HostError;
use ibid_core::usecases::FailureDetail;

/// Quem organiza as notas.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ProviderHealth {
    #[default]
    Ready,
    /// Nenhum provedor nas configurações (`ibid config provider …`).
    NotConfigured,
    /// Configurado, mas o programa dele não está no `PATH`.
    Missing,
    /// O programa respondeu que está sem login.
    LoggedOut,
    /// O programa não respondeu desde `since`.
    Offline { since: DateTime<Utc> },
}

/// A leitura de issues e PRs do GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum HostHealth {
    /// Sem o programa `gh`: a linha de estado fica vazia.
    #[default]
    NoGh,
    /// Nenhum repositório ligado, ou ainda não lido nesta sessão.
    NeverRead,
    Reading,
    Read {
        at: DateTime<Utc>,
    },
    /// A última leitura não deu; `last`: quando os repositórios que falharam foram lidos pela
    /// última vez (nenhuma vez: `None`).
    Failed {
        why: HostError,
        last: Option<DateTime<Utc>>,
    },
}

/// A faixa do topo: um problema do app inteiro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Banner {
    NotConfigured,
    LoggedOut,
    Offline { since: DateTime<Utc> },
}

/// Uma falha de organizar, com quando aconteceu.
pub type Failure = (StructureFailure, Option<FailureDetail>, DateTime<Utc>);

/// `last`: as falhas desde a última nota organizada, da mais antiga para a mais nova.
/// `configured`: há provedor nas configurações; `found`: o programa dele foi achado.
pub fn provider_health(last: &[Failure], configured: bool, found: bool) -> ProviderHealth {
    if !configured {
        return ProviderHealth::NotConfigured;
    }
    if !found {
        return ProviderHealth::Missing;
    }
    // shortcut: o provedor junta "sem login" e "sem rede" em `Unavailable`, sem texto; LoggedOut
    // só aparece quando o core passar a distinguir os dois.
    let down = |f: &&Failure| {
        matches!(
            f.0,
            StructureFailure::ProviderUnavailable
                | StructureFailure::ProviderLoggedOut
                | StructureFailure::ProviderOffline
        )
    };
    let run: Vec<&Failure> = last.iter().rev().take_while(down).collect();
    match run.last() {
        Some((.., since)) => ProviderHealth::Offline { since: *since },
        None => ProviderHealth::Ready,
    }
}

/// No máximo uma faixa; os problemas de quem organiza vêm antes. Os do GitHub ficam na linha de
/// estado da barra lateral, não numa faixa.
pub fn banner(p: &ProviderHealth, _h: &HostHealth) -> Option<Banner> {
    match p {
        ProviderHealth::NotConfigured => Some(Banner::NotConfigured),
        ProviderHealth::LoggedOut => Some(Banner::LoggedOut),
        ProviderHealth::Offline { since } => Some(Banner::Offline { since: *since }),
        ProviderHealth::Ready | ProviderHealth::Missing => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    const DOWN: StructureFailure = StructureFailure::ProviderUnavailable;

    #[test]
    fn without_a_provider_setting_it_is_not_configured_even_if_found() {
        assert_eq!(
            provider_health(&[], false, false),
            ProviderHealth::NotConfigured
        );
        assert_eq!(
            provider_health(&[(DOWN, None, t("2026-12-18T17:20:00Z"))], false, true),
            ProviderHealth::NotConfigured
        );
    }

    #[test]
    fn configured_and_not_found_is_missing() {
        assert_eq!(provider_health(&[], true, false), ProviderHealth::Missing);
    }

    #[test]
    fn a_trailing_run_of_no_answer_is_offline_since_its_first_failure() {
        let failures = [
            (
                StructureFailure::InvalidResponse,
                None,
                t("2026-12-18T17:00:00Z"),
            ),
            (DOWN, None, t("2026-12-18T17:20:00Z")),
            (DOWN, None, t("2026-12-18T17:31:00Z")),
        ];
        assert_eq!(
            provider_health(&failures, true, true),
            ProviderHealth::Offline {
                since: t("2026-12-18T17:20:00Z")
            }
        );
    }

    #[test]
    fn ready_when_the_newest_failure_is_not_a_missing_answer() {
        assert_eq!(provider_health(&[], true, true), ProviderHealth::Ready);
        for other in [
            StructureFailure::Timeout,
            StructureFailure::InvalidResponse,
            StructureFailure::Internal,
        ] {
            let failures = [
                (DOWN, None, t("2026-12-18T17:20:00Z")),
                (other, None, t("2026-12-18T17:31:00Z")),
            ];
            assert_eq!(
                provider_health(&failures, true, true),
                ProviderHealth::Ready,
                "{other:?}"
            );
        }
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
            banner(&ProviderHealth::LoggedOut, &h),
            Some(Banner::LoggedOut)
        );
        assert_eq!(
            banner(&ProviderHealth::Offline { since }, &h),
            Some(Banner::Offline { since })
        );
        // Sem faixa desenhada para o programa que sumiu do PATH: as notas dizem "Na fila".
        assert_eq!(banner(&ProviderHealth::Missing, &h), None);
    }

    #[test]
    fn github_problems_never_take_the_banner_and_provider_problems_win() {
        let failed = HostHealth::Failed {
            why: HostError::Offline,
            last: Some(t("2026-12-18T17:18:00Z")),
        };
        for h in [
            HostHealth::NoGh,
            HostHealth::NeverRead,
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
