//! A faixa do topo (`.banner` de `components.css`): só para um problema do app inteiro, uma de
//! cada vez. Fundo neutro; só o ícone leva a cor do aviso.

use rune::{El, col, icon, row, text};

use super::parts::Button;
use crate::health::{Banner, banner};
use crate::i18n::T;
use crate::icons;
use crate::state::{Chat, State};
use crate::theme::{Theme, size, space, type_};
use crate::worker::Job;

/// A frase da faixa `which`: a da janela e a que o leitor de tela ouve.
pub(crate) fn sentence(chat: &Chat, which: &Banner, tr: &T) -> String {
    match which {
        Banner::NotConfigured => tr.banner_not_configured().to_owned(),
        Banner::Missing { provider } => tr.banner_missing(provider),
        Banner::LoggedOut => tr.banner_logged_out(chat.shell.provider.as_deref()),
        Banner::Offline => tr.banner_offline().to_owned(),
        Banner::NoAnswer => tr.banner_no_answer().to_owned(),
    }
}

/// A faixa que o estado de quem organiza pede, se pede.
/// `in_settings`: a tela de ajustes aberta, onde escolher o programa já está à vista; a faixa
/// de «nenhum programa» não se repete nela.
/// `setup_shown`: o que resolve já está na tela (os ajustes, ou o cartão da primeira abertura):
/// as faixas de configurar não aparecem.
pub(crate) fn view(chat: &Chat, t: &Theme, tr: &T, setup_shown: bool) -> Option<El> {
    let which = banner(&chat.shell.health)?;
    if setup_shown && matches!(which, Banner::NotConfigured | Banner::Missing { .. }) {
        return None;
    }
    let (ic, ink) = match which {
        Banner::Offline | Banner::NoAnswer => (&icons::OFFLINE, t.text_muted),
        Banner::NotConfigured | Banner::Missing { .. } | Banner::LoggedOut => {
            (&icons::WARN, t.warn_text)
        }
    };
    let sentence = sentence(chat, &which, tr);
    let body = col().grow(1.0).min_w(0.0).child(
        text(sentence)
            .key("banner-text")
            .font(type_::SMALL)
            .color(t.text)
            .wrap(),
    );
    // O que resolve fica nos ajustes, dentro da janela: o botão leva lá, com o foco no controle
    // que resolve (a lista de programas; a explicação do login).
    let settings = match &which {
        Banner::NotConfigured | Banner::Missing { .. } | Banner::LoggedOut => Some(
            Button::new("banner-settings", tr.open_settings())
                .on_press(|s: &mut State, tx: &mut rune::Tx| match settings_focus(s) {
                    Some(to) => crate::nav::settings_at(s, tx, &to),
                    None => crate::nav::go(s, tx, crate::nav::Dest::Settings),
                })
                .el(t),
        ),
        Banner::Offline | Banner::NoAnswer => None,
    };
    let mut bar = row()
        .key("banner")
        .w_full()
        .min_h(size::BANNER)
        .py(space::S4)
        .pl(space::S24)
        .pr(space::S16)
        .gap(space::S8)
        .items_center()
        .fill(t.fill_1)
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider)
        .child(icon(ic, size::ICON).color(ink))
        .child(body)
        .children(settings);
    if chat.shell.health.down_since().is_some() {
        if let Some(at) = chat.shell.retried_at {
            bar = bar.child(
                text(tr.retried(at.with_timezone(&chat.shell.tz).time(), &chat.shell.health))
                    .key("banner-retried")
                    .font(type_::SMALL)
                    .color(t.text_muted),
            );
        }
        bar = bar.child(
            Button::new("banner-retry", tr.try_now())
                .disabled(chat.shell.retrying.is_some())
                .on_press(try_now)
                .el(t),
        );
    }
    Some(bar)
}

/// Quem fica com o foco nos ajustes, pelo estado de quem organiza: no login do Claude Code, o
/// primeiro comando para copiar; senão, o programa que dá para escolher (ou «Procurar de novo»).
/// `None`: a procura ainda não terminou, e o foco vai quando ela chegar.
fn settings_focus(s: &mut State) -> Option<String> {
    use crate::health::ProviderHealth;
    if matches!(s.chat.shell.health, ProviderHealth::LoggedOut { .. })
        && s.chat.shell.provider.as_deref() == Some("claude")
    {
        return Some("login-program-copy".into());
    }
    if s.settings.installed.is_none() {
        crate::screens::settings::focus_program_later(s);
        return None;
    }
    Some(crate::view::settings::first_program(s).unwrap_or_else(|| "look-again".into()))
}

/// "Tentar agora": um pedido de cada vez; a resposta (`Done`) religa o botão.
fn try_now(s: &mut State) {
    let State {
        screen,
        chat,
        worker,
        ..
    } = s;
    let (true, c, Some(w)) = (screen.live(), chat, worker.as_ref()) else {
        return;
    };
    if c.shell.retrying.is_none()
        && let Ok(seq) = w.send(Job::RetryNow)
    {
        c.shell.retrying = Some(seq);
        c.shell.retried_at = None;
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};

    use crate::health::{HostHealth, ProviderHealth};
    use crate::sample::board_01;
    use crate::state::Chat;
    use crate::testing::{chat_rt, click, el, key, text_of};
    use crate::worker::{Event, Job, Worker};

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    fn with(health: ProviderHealth) -> Chat {
        let mut chat = board_01().chat();
        chat.shell.health = health;
        chat
    }

    /// Sem rede, o Claude Code leva uns 185 s para desistir, e o ibid espera 90: a nota termina
    /// em "demorou demais", que o cartão diz como "sem resposta do Claude Code"; nenhuma faixa
    /// diz uma causa que não se sabe (nem rede, nem login).
    #[test]
    fn a_model_that_takes_too_long_gets_no_banner_and_the_card_says_there_was_no_answer() {
        let notes = crate::sample::Notes::new();
        notes.project("notas");
        let id = notes.note(
            "migração do importador, não é só a rede",
            Some(Err(ibid_core::ports::StructurerError::Timeout)),
        );
        let mut chat = notes.chat();
        chat.shell.health = crate::health::after_failure(
            None,
            ibid_core::model::StructureFailure::Timeout,
            at("2026-12-18T17:20:00Z"),
            None,
        )
        .map_or(ProviderHealth::Ready, |_| {
            unreachable!("demorar não é queda")
        });
        let rt = chat_rt(chat);
        assert!(rt.find("banner").is_none(), "sem faixa");
        assert_eq!(
            text_of(&rt, &key("reason", id)),
            "sem resposta do Claude Code"
        );
        assert!(rt.find(&key("retry", id)).is_some(), "com «Tentar de novo»");
    }

    /// Duas seguidas sem resposta (a rede caída sem o Claude Code saber): é a queda sem causa
    /// conhecida, desde a primeira, e as duas notas esperam na fila.
    #[test]
    fn two_timeouts_in_a_row_are_the_no_answer_outage_and_the_notes_wait_in_line() {
        use ibid_core::model::StructureFailure::Timeout;
        let notes = crate::sample::Notes::new();
        notes.project("notas");
        let timeout = || Some(Err(ibid_core::ports::StructurerError::Timeout));
        let ids = [
            notes.note("migração do importador, não é só a rede", timeout()),
            notes.note("ação do deploy ficou para amanhã", timeout()),
            // A que chegou na queda não vai ao modelo: espera também, sem o anel.
            notes.note("não é só a rede", None),
        ];
        let mut chat = notes.chat();
        let (first, second) = (at("2026-12-18T17:20:00Z"), at("2026-12-18T17:22:00Z"));
        let down = crate::health::after_failure(None, Timeout, first, None);
        let down = crate::health::after_failure(down, Timeout, second, Some(first));
        chat.shell.health = crate::health::provider_health(down, Some("claude"), true);
        let rt = chat_rt(chat);
        assert_eq!(
            text_of(&rt, "banner-text"),
            "O modelo não respondeu. Suas notas ficam guardadas e são organizadas quando ele voltar a responder."
        );
        assert_eq!(text_of(&rt, "banner-retry"), "Tentar agora");
        for id in ids {
            assert_eq!(text_of(&rt, &key("queued", id)), "Na fila");
            assert_eq!(
                text_of(&rt, &key("offline-since", id)),
                "sem resposta desde 14h20"
            );
        }
    }

    /// Enter em «Abrir ajustes» (pelo teclado) e alguns quadros: a tela e quem ficou com o foco.
    fn open_settings_by_keyboard(chat: Chat) -> rune::Runtime<crate::state::State> {
        let mut rt = chat_rt(chat);
        crate::testing::tab_to(&mut rt, "banner-settings");
        crate::testing::press(&mut rt, rune::Key::Enter, rune::Mods::default());
        let found = crate::sample::programs(true);
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Installed(found)));
        // E o banco responde (sem trabalhador, nenhum pedido: a resposta vale).
        let data = Box::new(crate::screens::settings::SettingsData {
            provider: rt.state.chat.shell.provider.clone(),
            ..Default::default()
        });
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Settings(1, data)));
        for _ in 0..4 {
            rt.frame(0.016);
        }
        assert!(
            matches!(rt.state.screen, crate::state::Screen::Settings(_)),
            "foi aos ajustes"
        );
        rt
    }

    fn focused(rt: &rune::Runtime<crate::state::State>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
    }

    /// Nenhum comando do ibid na faixa: os ajustes resolvem dentro da janela.
    fn no_command_in(rt: &rune::Runtime<crate::state::State>) {
        let banner = el(rt, "banner").path;
        let all: Vec<String> = rt
            .elements()
            .into_iter()
            .filter(|e| e.path.starts_with(&banner))
            .filter_map(|e| e.text)
            .collect();
        for t in &all {
            assert!(!t.contains("ibid "), "{all:?}");
            assert!(!t.contains("/login") && t != "claude", "{all:?}");
        }
        assert!(rt.find("banner-command").is_none());
    }

    #[test]
    fn not_configured_says_so_and_opens_settings_on_the_programs() {
        let rt = chat_rt(with(ProviderHealth::NotConfigured));
        assert_eq!(
            text_of(&rt, "banner-text"),
            "Nenhum modelo configurado. Suas notas ficam guardadas, sem organizar."
        );
        assert_eq!(text_of(&rt, "banner-settings"), "Abrir ajustes");
        assert_eq!(el(&rt, "banner-settings").role, "button");
        no_command_in(&rt);
        assert!(rt.find("banner-retry").is_none());
        let rt = open_settings_by_keyboard(with(ProviderHealth::NotConfigured));
        assert_eq!(focused(&rt).as_deref(), Some("program-claude"), "na lista");
    }

    #[test]
    fn the_logged_out_banner_opens_settings() {
        let logged_out = || {
            let mut chat = with(ProviderHealth::LoggedOut {
                since: at("2026-12-18T17:20:00Z"),
            });
            chat.shell.provider = Some("claude".into());
            chat
        };
        let rt = chat_rt(logged_out());
        assert_eq!(
            text_of(&rt, "banner-text"),
            "O Claude Code está deslogado. Suas notas ficam guardadas, sem organizar."
        );
        assert_eq!(text_of(&rt, "banner-settings"), "Abrir ajustes");
        no_command_in(&rt);
        assert_eq!(text_of(&rt, "banner-retry"), "Tentar agora");
        // Nos ajustes, o foco no que explica o login: o primeiro comando para copiar.
        let rt = open_settings_by_keyboard(logged_out());
        assert_eq!(focused(&rt).as_deref(), Some("login-program-copy"));
        assert_eq!(text_of(&rt, "login-program-text"), "claude");
        assert_eq!(text_of(&rt, "login-inside-text"), "/login");
    }

    #[test]
    fn a_missing_program_is_named_by_the_provider_setting() {
        let rt = chat_rt(with(ProviderHealth::Missing {
            provider: "claude".into(),
        }));
        assert_eq!(
            text_of(&rt, "banner-text"),
            "O Claude Code não foi encontrado neste computador. Suas notas ficam guardadas, sem organizar."
        );
        assert!(
            rt.find("banner-retry").is_none(),
            "tentar não acha o programa"
        );
        assert_eq!(text_of(&rt, "banner-settings"), "Abrir ajustes");
        no_command_in(&rt);
        let rt = chat_rt(with(ProviderHealth::Missing {
            provider: "opencode".into(),
        }));
        assert!(text_of(&rt, "banner-text").starts_with("O OpenCode não foi encontrado"));
        let rt = open_settings_by_keyboard(with(ProviderHealth::Missing {
            provider: "claude".into(),
        }));
        assert_eq!(focused(&rt).as_deref(), Some("program-claude"), "na lista");
    }

    #[test]
    fn offline_and_no_answer_banners_do_not_open_settings() {
        for h in [
            ProviderHealth::Offline {
                since: at("2026-12-18T17:20:00Z"),
            },
            ProviderHealth::NoAnswer {
                since: at("2026-12-18T17:20:00Z"),
            },
        ] {
            assert!(chat_rt(with(h)).find("banner-settings").is_none());
        }
    }

    #[test]
    fn no_answer_without_a_known_cause_never_says_no_network() {
        let mut chat = crate::sample::offline();
        chat.shell.health = ProviderHealth::NoAnswer {
            since: at("2026-12-18T17:20:00Z"),
        };
        let waiting: Vec<_> = chat
            .stream
            .cards
            .iter()
            .filter(|c| c.state != ibid_core::model::MessageState::Structured)
            .map(|c| c.message.id)
            .collect();
        let rt = chat_rt(chat);
        assert_eq!(
            text_of(&rt, "banner-text"),
            "O modelo não respondeu. Suas notas ficam guardadas e são organizadas quando ele voltar a responder."
        );
        assert_eq!(text_of(&rt, "banner-retry"), "Tentar agora");
        for id in waiting {
            assert_eq!(text_of(&rt, &key("queued", id)), "Na fila");
            assert_eq!(
                text_of(&rt, &key("offline-since", id)),
                "sem resposta desde 14h20"
            );
        }
        let all: String = rt.elements().into_iter().filter_map(|e| e.text).collect();
        assert!(!all.contains("rede"), "{all}");
    }

    #[test]
    fn offline_has_try_now_and_sits_above_the_stream() {
        let rt = chat_rt(with(ProviderHealth::Offline {
            since: at("2026-12-18T17:20:00Z"),
        }));
        assert_eq!(
            text_of(&rt, "banner-text"),
            "Sem rede. Suas notas ficam guardadas e são organizadas quando a rede voltar."
        );
        assert_eq!(text_of(&rt, "banner-retry"), "Tentar agora");
        assert_eq!(el(&rt, "banner-retry").role, "button");
        let banner = el(&rt, "banner").rect;
        let stream = el(&rt, "stream").rect;
        assert!(
            banner[1] + banner[3] <= stream[1] + 0.5,
            "{banner:?} acima de {stream:?}"
        );
        assert!(banner[3] >= 40.0, "min-height 40");
    }

    #[test]
    fn no_banner_when_ready_and_only_github_fails() {
        let mut chat = with(ProviderHealth::Ready);
        chat.shell.host = crate::sample::failed_read(ibid_core::ports::HostError::Offline, None);
        assert!(chat_rt(chat).find("banner").is_none());
    }

    #[test]
    fn try_now_asks_once_is_off_while_it_runs_and_says_what_happened() {
        let (worker, inbox) = Worker::idle();
        let mut chat = with(ProviderHealth::Offline {
            since: at("2026-12-18T17:20:00Z"),
        });
        chat.shell.wall = at("2026-12-18T17:35:00Z");
        chat.shell.tz = chrono::FixedOffset::west_opt(3 * 3600).unwrap();
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            ..crate::testing::chat_state(chat)
        });
        click(&mut rt, "banner-retry");
        click(&mut rt, "banner-retry");
        let asked: Vec<_> = inbox
            .try_iter()
            .filter(|(_, j)| *j == Job::RetryNow)
            .map(|(s, _)| s)
            .collect();
        assert_eq!(asked.len(), 1, "um pedido só");
        assert!(el(&rt, "banner-retry").disabled, "desligado enquanto tenta");
        let seq = asked[0];
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Done(seq)));
        rt.frame(0.016);
        assert!(!el(&rt, "banner-retry").disabled);
        assert_eq!(
            text_of(&rt, "banner-retried"),
            "Tentado às 14h35: continua sem rede."
        );
        // A rede voltou: a faixa sai.
        rt.update(|s, tx| crate::events::apply(s, tx, Event::Provider(ProviderHealth::Ready)));
        rt.frame(0.016);
        assert!(rt.find("banner").is_none());
    }

    #[test]
    fn a_retry_that_ended_the_outage_says_nothing_about_the_next_one() {
        let (worker, inbox) = Worker::idle();
        let mut chat = with(ProviderHealth::Offline {
            since: at("2026-12-18T17:20:00Z"),
        });
        chat.shell.wall = at("2026-12-18T17:35:00Z");
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            ..crate::testing::chat_state(chat)
        });
        click(&mut rt, "banner-retry");
        let seq = inbox
            .try_iter()
            .find(|(_, j)| *j == Job::RetryNow)
            .map(|(s, _)| s)
            .expect("o pedido");
        let tell = |rt: &mut rune::Runtime<crate::state::State>, ev: Event| {
            rt.update(move |s, tx| crate::events::apply(s, tx, ev));
            rt.frame(0.016);
        };
        // A tentativa deu certo: o modelo respondeu antes de o pedido terminar.
        tell(&mut rt, Event::Provider(ProviderHealth::Ready));
        tell(&mut rt, Event::Done(seq));
        assert_eq!(
            crate::testing::chat_of(&rt).shell.retried_at,
            None,
            "voltou: nada a dizer"
        );
        // Outra queda, mais tarde: a faixa nova não fala de uma tentativa que não houve.
        tell(
            &mut rt,
            Event::Provider(ProviderHealth::Offline {
                since: at("2026-12-18T18:10:00Z"),
            }),
        );
        assert!(rt.find("banner").is_some());
        assert!(rt.find("banner-retried").is_none());
    }

    #[test]
    fn a_new_outage_forgets_the_try_made_in_the_last_one() {
        let (worker, inbox) = Worker::idle();
        let mut chat = with(ProviderHealth::Offline {
            since: at("2026-12-18T17:20:00Z"),
        });
        chat.shell.wall = at("2026-12-18T17:35:00Z");
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            ..crate::testing::chat_state(chat)
        });
        click(&mut rt, "banner-retry");
        let seq = inbox
            .try_iter()
            .find(|(_, j)| *j == Job::RetryNow)
            .map(|(s, _)| s)
            .expect("o pedido");
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Done(seq)));
        rt.frame(0.016);
        assert!(rt.find("banner-retried").is_some(), "ainda sem rede");
        // Sem passar por "pronto" (nenhuma nota organizada entre as duas): outra queda.
        rt.update(|s, tx| {
            crate::events::apply(
                s,
                tx,
                Event::Provider(ProviderHealth::LoggedOut {
                    since: at("2026-12-18T18:10:00Z"),
                }),
            )
        });
        rt.frame(0.016);
        assert!(rt.find("banner-retried").is_none());
    }

    #[test]
    fn a_note_that_failed_for_its_own_reason_keeps_not_organized_and_try_again_under_the_banner() {
        let n = crate::sample::Notes::new();
        n.project("api");
        let id = n.note(
            "cliente pediu export em csv #api",
            Some(Ok("isso não é json".into())),
        );
        let mut chat = n.chat();
        chat.shell.health = ProviderHealth::Offline {
            since: at("2026-12-18T17:20:00Z"),
        };
        let rt = chat_rt(chat);
        assert!(rt.find("banner").is_some());
        assert_eq!(text_of(&rt, &key("failed", id)), "Não organizada");
        assert!(rt.find(&key("retry", id)).is_some(), "Tentar de novo");
        assert!(rt.find(&key("queued", id)).is_none());
    }

    #[test]
    fn notes_waiting_because_of_no_network_read_queued_with_since_and_no_try_again() {
        let chat = crate::sample::offline();
        let waiting: Vec<_> = chat
            .stream
            .cards
            .iter()
            .filter(|c| c.state != ibid_core::model::MessageState::Structured)
            .map(|c| c.message.id)
            .collect();
        assert_eq!(waiting.len(), 2);
        let rt = chat_rt(chat);
        for id in waiting {
            assert_eq!(text_of(&rt, &key("queued", id)), "Na fila");
            assert_eq!(
                text_of(&rt, &key("offline-since", id)),
                "sem rede desde 14h20"
            );
            assert!(
                rt.find(&key("failed", id)).is_none(),
                "não diz Não organizada"
            );
            assert!(
                rt.find(&key("retry", id)).is_none(),
                "a faixa tem o Tentar agora"
            );
        }
    }

    #[test]
    fn a_note_that_cites_a_closed_issue_shows_the_warn_tag() {
        let (chat, [a, b]) = crate::sample::closed_issue();
        let warn = crate::theme::theme(false).warn_bg.hex();
        let rt = chat_rt(chat);
        for id in [a, b] {
            let k = key("stale-0", id);
            assert_eq!(
                text_of(&rt, &k),
                "Issue 14 foi fechada: 2 notas possivelmente vencidas"
            );
            assert_eq!(el(&rt, &k).fill.hex(), warn);
        }
    }

    #[test]
    fn two_closed_issues_with_the_same_number_name_their_repositories() {
        let (mut chat, [a, b]) = crate::sample::closed_issue();
        let mut twin = chat.shell.stale[0].0.clone();
        twin.at = "cooperativa-sul/api-de-notas#14".parse().unwrap();
        chat.shell.stale.push((twin, vec![b]));
        let rt = chat_rt(chat);
        assert_eq!(
            text_of(&rt, &key("stale-0", a)),
            format!(
                "Issue {}#14 foi fechada: 2 notas possivelmente vencidas",
                crate::sample::REPO
            )
        );
        assert_eq!(
            text_of(&rt, &key("stale-1", b)),
            "Issue cooperativa-sul/api-de-notas#14 foi fechada: 1 nota possivelmente vencida"
        );
    }

    /// O board 01 com `typed` no campo, a lista de exemplo e a última leitura do GitHub falhada.
    fn popup_with(typed: &str) -> rune::Runtime<crate::state::State> {
        popup_on(
            typed,
            crate::sample::failed_read(
                ibid_core::ports::HostError::Offline,
                Some(at("2026-12-18T17:18:00Z")),
            ),
        )
    }

    fn popup_on(typed: &str, host: HostHealth) -> rune::Runtime<crate::state::State> {
        popup_sized(typed, host, vec![], (1280.0, 800.0))
    }

    /// `popup_on` numa janela de `size`, com mais ligações repositório→projeto.
    fn popup_sized(
        typed: &str,
        host: HostHealth,
        linked: Vec<(ibid_core::host::RepoRef, String)>,
        size: (f32, f32),
    ) -> rune::Runtime<crate::state::State> {
        let mut chat = board_01().chat();
        chat.composer.source = crate::sample::mentions();
        chat.composer.field = rune::TextEdit::new(typed).rich();
        chat.composer.field.set_caret(typed.len());
        chat.composer.field.focused = true;
        chat.shell.host = host;
        chat.shell.wall = at("2026-12-18T17:20:00Z");
        chat.composer.source.linked.extend(linked);
        crate::view::composer::sync_popup(&mut chat, None);
        crate::testing::rt_sized(crate::testing::chat_state(chat), size, false)
    }

    /// Board 07 com um, dois e três repositórios renomeados: a nota tem todas as frases, mas
    /// para numa altura e rola (Page Down, com o foco no campo); a lista guarda três linhas, e
    /// nada passa da lista nem cobre o campo.
    #[test]
    fn renamed_repositories_never_squeeze_the_hash_list_or_cover_the_field() {
        use crate::theme::size;
        for window in [(1280.0, 800.0), size::MIN_WINDOW] {
            for n in 1..=3 {
                let (host, linked) = crate::sample::renamed(n);
                let rt = popup_sized("rever o #", host, linked, window);
                let at = format!("{window:?}, {n} renomeados");
                let list = el(&rt, "popup-list").rect;
                assert!(list[3] >= 3.0 * size::ROW - 0.5, "{at}: lista {list:?}");
                let popup = el(&rt, "popup").rect;
                let field = el(&rt, "field").rect;
                assert!(popup[1] + popup[3] <= field[1] + 0.5, "{at}: sobre o campo");
                assert!(popup[1] >= -0.5, "{at}: acima da janela");
                let note = el(&rt, "popup-host-notes");
                assert!(
                    note.visible[3] >= 3.0 * crate::theme::type_::SMALL.line_height - 0.5,
                    "{at}: três linhas da nota à mostra: {:?}",
                    note.visible
                );
                assert!(
                    note.rect[3] <= 3.0 * size::ROW + 0.5,
                    "{at}: a nota tem teto"
                );
                assert!(
                    note.visible[1] + note.visible[3] <= popup[1] + popup[3] + 0.5,
                    "{at}: a nota passa da lista"
                );
                let all = text_of(&rt, "popup-host-note");
                assert!(all.contains("site-institucional-um"), "{at}: {all}");
                if n == 3 {
                    assert!(
                        all.contains("site-institucional-tres"),
                        "{at}: todas: {all}"
                    );
                }
            }
        }
    }

    /// Page Up e Page Down só ficam com a nota quando ela passa do teto e rola; uma nota curta
    /// os deixa para o campo. (No headless o campo não mostra o que faz com eles, então o teste
    /// confere a decisão.)
    #[test]
    fn page_keys_go_to_the_github_note_only_when_it_scrolls() {
        let rt = popup_on("rever o #", HostHealth::NoGh);
        assert!(rt.find("popup-host-note").is_some(), "a nota curta está lá");
        assert!(!crate::view::popup::note_scrolls(crate::testing::chat_of(
            &rt
        )));
        let (host, linked) = crate::sample::renamed(3);
        let rt = popup_sized("rever o #", host, linked, crate::theme::size::MIN_WINDOW);
        assert!(crate::view::popup::note_scrolls(crate::testing::chat_of(
            &rt
        )));
    }

    /// O leitor de tela ouve uma lista de opções e qual está escolhida.
    #[test]
    fn the_hash_list_is_a_listbox_with_one_selected_option() {
        let rt = popup_with("rever o #");
        assert_eq!(el(&rt, "popup-list").role, "listbox");
        assert_eq!(el(&rt, "opt-0").role, "option");
        let tree = rt.accessibility_tree();
        let options: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, n)| format!("{:?}", n.role()) == "ListBoxOption")
            .collect();
        assert!(options.len() > 1, "{}", options.len());
        let chosen: Vec<_> = options
            .iter()
            .filter(|(_, n)| n.is_selected() == Some(true))
            .collect();
        assert_eq!(chosen.len(), 1, "uma escolhida");
    }

    #[test]
    fn page_down_in_the_field_scrolls_the_long_github_note_of_the_hash_list() {
        let (host, linked) = crate::sample::renamed(3);
        let mut rt = popup_sized("rever o #", host, linked, crate::theme::size::MIN_WINDOW);
        let before = el(&rt, "popup-host-note").rect[1];
        crate::testing::press(&mut rt, rune::Key::PageDown, rune::Mods::default());
        assert!(
            el(&rt, "popup-host-note").rect[1] < before - 0.5,
            "a nota rolou"
        );
        assert!(
            crate::testing::chat_of(&rt).composer.field.focused,
            "o foco fica no campo"
        );
        assert!(rt.find("popup").is_some(), "a lista continua aberta");
    }

    #[test]
    fn the_hash_list_notes_when_the_last_github_reading_failed() {
        let rt = popup_with("rever o #");
        assert_eq!(
            text_of(&rt, "popup-host-note"),
            format!(
                "Não foi possível ler {}: o GitHub não respondeu. Confira a internet e tente de novo. Lidos pela última vez às 14h18.",
                crate::sample::REPO
            )
        );
        let note = el(&rt, "popup-host-note").rect;
        let popup = el(&rt, "popup").rect;
        assert!(
            note[1] + note[3] <= popup[1] + popup[3] + 0.5,
            "dentro da lista"
        );
        let rt = popup_with("falar com @");
        assert!(rt.find("popup").is_some());
        assert!(rt.find("popup-host-note").is_none(), "@ é de pessoas");
    }

    /// A lista de `#` não tem bloco de copiar (ficaria abaixo da dobra, fora do Tab): a frase
    /// diz onde o bloco está, e cabe na lista nas duas janelas.
    #[test]
    fn the_hash_list_note_points_to_settings_instead_of_a_copy_block() {
        for size in [crate::app::SIZE, crate::theme::size::MIN_WINDOW] {
            let host = crate::sample::failed_read(ibid_core::ports::HostError::Unavailable, None);
            let rt = popup_sized("rever o #", host, vec![], size);
            // O que houve e onde resolver; o comando fica nos ajustes, não na frase.
            assert_eq!(
                text_of(&rt, "popup-host-note"),
                format!(
                    "Não foi possível ler {}: o gh está sem login. Veja em Ajustes › GitHub.",
                    crate::sample::REPO
                ),
                "{size:?}"
            );
            assert!(rt.find("popup-host-cmd-0").is_none(), "{size:?}: sem bloco");
            // A parte visível da nota (o texto rola dentro dela, como antes).
            let (n, p) = (el(&rt, "popup-host-notes").rect, el(&rt, "popup").rect);
            assert!(
                n[1] >= p[1] - 0.5 && n[1] + n[3] <= p[1] + p[3] + 0.5,
                "{size:?}: a nota {n:?} dentro da lista {p:?}"
            );
        }
        let rt = popup_with("rever o #");
        assert!(
            !text_of(&rt, "popup-host-note").contains("Ajustes"),
            "sem comando, sem o caminho"
        );
    }

    #[test]
    fn without_gh_or_a_linked_repository_the_hash_list_says_why_it_has_no_issues() {
        let rt = popup_on("rever o #", HostHealth::NoGh);
        assert_eq!(
            text_of(&rt, "popup-host-note"),
            "Sem issues e PRs: o gh não foi encontrado."
        );
        let rt = popup_on("rever o #", HostHealth::NoRepos);
        assert_eq!(
            text_of(&rt, "popup-host-note"),
            "Sem issues e PRs: nenhum repositório ligado a um projeto."
        );
        for h in [
            HostHealth::NotYet,
            HostHealth::Reading,
            HostHealth::Read {
                at: at("2026-12-18T17:18:00Z"),
            },
        ] {
            assert!(popup_on("rever o #", h).find("popup-host-note").is_none());
        }
    }
}
