//! The top strip (`.banner` of `components.css`): only for a whole-app problem, one at a
//! time. Neutral background; only the icon carries the notice color.

use rune::{El, col, icon, row, text};

use super::parts::Button;
use crate::health::{Banner, banner};
use crate::i18n::T;
use crate::icons;
use crate::screens::settings::Section;
use crate::state::{Chat, State};
use crate::theme::{Theme, size, space, type_};
use crate::worker::Job;

/// The strip's sentence for `which`: the window's and the one the screen reader hears.
pub(crate) fn sentence(chat: &Chat, which: &Banner, tr: &T) -> String {
    match which {
        Banner::NotConfigured => tr.banner_not_configured().to_owned(),
        Banner::Missing { provider } => tr.banner_missing(provider),
        Banner::LoggedOut => tr.banner_logged_out(chat.shell.provider.as_deref()),
        Banner::Offline => tr.banner_offline().to_owned(),
        Banner::NoAnswer => tr.banner_no_answer().to_owned(),
    }
}

/// The strip the organizer's state calls for, if it does.
/// `setup_shown`: what fixes it is already on screen (settings, or the first-run card):
/// the setup strips do not appear.
/// `in_settings`: the settings screen is open: «Abrir configurações» would lead where the person is.
pub(crate) fn view(
    chat: &Chat,
    t: &Theme,
    tr: &T,
    setup_shown: bool,
    in_settings: bool,
) -> Option<El> {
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
    // What fixes it is in settings, inside the window: the button leads there, with focus on the
    // control that fixes it (the program list; the login explanation).
    let settings = match &which {
        _ if in_settings => None,
        Banner::NotConfigured | Banner::Missing { .. } | Banner::LoggedOut => Some(
            Button::new("banner-settings", tr.open_settings())
                .on_press(|s: &mut State, tx: &mut rune::Tx| match settings_focus(s) {
                    Some(to) => crate::nav::settings_at(s, tx, Section::Model, &to),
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

/// Who gets focus in settings, by the organizer's state: in Claude Code's login, the
/// first command to copy; otherwise, the program that can be chosen (or «Verificar de novo»).
/// `None`: the search has not finished yet, and focus goes when it arrives.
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

/// "Tentar agora": one request at a time; the answer (`Done`) re-enables the button.
pub(crate) fn try_now(s: &mut State) {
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

    /// With no network, Claude Code takes about 185 s to give up, and ibid waits 90: the note ends
    /// in "demorou demais", which the card says as "sem resposta do Claude Code"; no strip
    /// states a cause that is not known (neither network nor login).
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
            unreachable!("a delay is not a drop")
        });
        let rt = chat_rt(chat);
        assert!(rt.find("banner").is_none(), "no strip");
        assert_eq!(
            text_of(&rt, &key("reason", id)),
            "sem resposta do Claude Code"
        );
        assert!(
            rt.find(&key("retry", id)).is_some(),
            "with «Tentar de novo»"
        );
    }

    /// Two in a row with no answer (the network down without Claude Code knowing): it is the drop
    /// with no known cause, since the first, and both notes wait in the queue.
    #[test]
    fn two_timeouts_in_a_row_are_the_no_answer_outage_and_the_notes_wait_in_line() {
        use ibid_core::model::StructureFailure::Timeout;
        let notes = crate::sample::Notes::new();
        notes.project("notas");
        let timeout = || Some(Err(ibid_core::ports::StructurerError::Timeout));
        let ids = [
            notes.note("migração do importador, não é só a rede", timeout()),
            notes.note("ação do deploy ficou para amanhã", timeout()),
            // The one that arrived during the drop does not go to the model: it waits too, without
            // the ring.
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
            "O modelo não respondeu. As notas são salvas e organizadas quando ele voltar a responder."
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

    /// Enter on «Abrir configurações» (by keyboard) and a few frames: the screen and who got focus.
    fn open_settings_by_keyboard(chat: Chat) -> rune::Runtime<crate::state::State> {
        let mut rt = chat_rt(chat);
        crate::testing::tab_to(&mut rt, "banner-settings");
        crate::testing::press(&mut rt, rune::Key::Enter, rune::Mods::default());
        let found = crate::sample::programs(true);
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Installed(found)));
        // And the database answers (without a worker, no request: the answer holds).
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
            "it went to settings"
        );
        rt
    }

    fn focused(rt: &rune::Runtime<crate::state::State>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
    }

    /// No ibid command in the strip: settings fix it inside the window.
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
            "Nenhum modelo configurado. As notas são salvas, mas não organizadas."
        );
        assert_eq!(text_of(&rt, "banner-settings"), "Abrir configurações");
        assert_eq!(el(&rt, "banner-settings").role, "button");
        no_command_in(&rt);
        assert!(rt.find("banner-retry").is_none());
        let rt = open_settings_by_keyboard(with(ProviderHealth::NotConfigured));
        assert_eq!(
            focused(&rt).as_deref(),
            Some("program-claude"),
            "in the list"
        );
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
            "O Claude Code está sem login. As notas são salvas, mas não organizadas."
        );
        assert_eq!(text_of(&rt, "banner-settings"), "Abrir configurações");
        no_command_in(&rt);
        assert_eq!(text_of(&rt, "banner-retry"), "Tentar agora");
        // In settings, focus on what explains the login: the first command to copy.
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
            "O Claude Code não está instalado neste computador. As notas são salvas, mas não organizadas."
        );
        assert!(
            rt.find("banner-retry").is_none(),
            "trying does not find the program"
        );
        assert_eq!(text_of(&rt, "banner-settings"), "Abrir configurações");
        no_command_in(&rt);
        let rt = chat_rt(with(ProviderHealth::Missing {
            provider: "opencode".into(),
        }));
        assert!(text_of(&rt, "banner-text").starts_with("O OpenCode não está instalado"));
        let rt = open_settings_by_keyboard(with(ProviderHealth::Missing {
            provider: "claude".into(),
        }));
        assert_eq!(
            focused(&rt).as_deref(),
            Some("program-claude"),
            "in the list"
        );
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
            "O modelo não respondeu. As notas são salvas e organizadas quando ele voltar a responder."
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
            "Sem rede. As notas são salvas e organizadas quando a rede voltar."
        );
        assert_eq!(text_of(&rt, "banner-retry"), "Tentar agora");
        assert_eq!(el(&rt, "banner-retry").role, "button");
        let banner = el(&rt, "banner").rect;
        let stream = el(&rt, "stream").rect;
        assert!(
            banner[1] + banner[3] <= stream[1] + 0.5,
            "{banner:?} above {stream:?}"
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
        assert_eq!(asked.len(), 1, "a single request");
        assert!(el(&rt, "banner-retry").disabled, "disabled while it tries");
        let seq = asked[0];
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Done(seq)));
        rt.frame(0.016);
        assert!(!el(&rt, "banner-retry").disabled);
        assert_eq!(
            text_of(&rt, "banner-retried"),
            "Tentado às 14h35: continua sem rede."
        );
        // The network came back: the strip leaves.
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
            .expect("the request");
        let tell = |rt: &mut rune::Runtime<crate::state::State>, ev: Event| {
            rt.update(move |s, tx| crate::events::apply(s, tx, ev));
            rt.frame(0.016);
        };
        // The attempt worked: the model answered before the request finished.
        tell(&mut rt, Event::Provider(ProviderHealth::Ready));
        tell(&mut rt, Event::Done(seq));
        assert_eq!(
            crate::testing::chat_of(&rt).shell.retried_at,
            None,
            "it came back: nothing to say"
        );
        // Another drop, later: the new strip does not talk about an attempt that did not happen.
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
            .expect("the request");
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Done(seq)));
        rt.frame(0.016);
        assert!(rt.find("banner-retried").is_some(), "still offline");
        // Without going through "pronto" (no note organized between the two): another drop.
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
                "does not say Não organizada"
            );
            assert!(
                rt.find(&key("retry", id)).is_none(),
                "the strip has Tentar agora"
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
                "Issue 14 foi fechada: 2 notas podem estar desatualizadas"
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
                "Issue {}#14 foi fechada: 2 notas podem estar desatualizadas",
                crate::sample::REPO
            )
        );
        assert_eq!(
            text_of(&rt, &key("stale-1", b)),
            "Issue cooperativa-sul/api-de-notas#14 foi fechada: 1 nota pode estar desatualizada"
        );
    }

    /// Board 01 with `typed` in the field, the example list and the last GitHub read failed.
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

    /// `popup_on` in a window of `size`, with more repository→project links.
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

    /// Board 07 with one, two and three renamed repositories: the note spells out the first
    /// sentence whole (never cut), counts the rest, stops at one height; the list keeps three
    /// lines, and nothing goes past the list or covers the field.
    #[test]
    fn renamed_repositories_never_squeeze_the_hash_list_or_cover_the_field() {
        use crate::theme::size;
        for window in [(1280.0, 800.0), size::MIN_WINDOW] {
            for n in 1..=3 {
                let (host, linked) = crate::sample::renamed(n);
                let rt = popup_sized("rever o #", host, linked, window);
                let at = format!("{window:?}, {n} renomeados");
                let list = el(&rt, "popup-list").rect;
                assert!(list[3] >= 3.0 * size::ROW - 0.5, "{at}: list {list:?}");
                let popup = el(&rt, "popup").rect;
                let field = el(&rt, "field").rect;
                assert!(
                    popup[1] + popup[3] <= field[1] + 0.5,
                    "{at}: over the field"
                );
                assert!(popup[1] >= -0.5, "{at}: above the window");
                let note = el(&rt, "popup-host-notes");
                let text = el(&rt, "popup-host-note");
                assert!(
                    note.visible[3] >= text.rect[3] - 0.5,
                    "{at}: the note is cut: {:?} of {:?}",
                    note.visible,
                    text.rect
                );
                assert!(
                    note.rect[3] <= 5.0 * size::ROW + 0.5,
                    "{at}: the note has a ceiling"
                );
                assert!(
                    note.visible[1] + note.visible[3] <= popup[1] + popup[3] + 0.5,
                    "{at}: the note goes past the list"
                );
                let all = text_of(&rt, "popup-host-note");
                assert!(all.contains("site-institucional-um"), "{at}: {all}");
                assert!(
                    all.contains("No projeto «notas»"),
                    "{at}: names the project: {all}"
                );
                assert_eq!(
                    all.contains("Mais"),
                    n > 1,
                    "{at}: the rest is counted: {all}"
                );
            }
        }
    }

    /// One read that failed with a very long detail from `gh`: the only way a note goes past its
    /// ceiling now that the note spells out one sentence.
    fn long_failure() -> (HostHealth, Vec<(ibid_core::host::RepoRef, String)>) {
        let repo: ibid_core::host::RepoRef = "cooperativa-sul/site".parse().unwrap();
        let detail = "falha de leitura ".repeat(40);
        let failed = vec![(repo, ibid_core::ports::HostError::Failed(detail))];
        (
            HostHealth::Failed {
                failed,
                of: 1,
                last: None,
            },
            Vec::new(),
        )
    }

    /// Page Up and Page Down only stay with the note when it goes past the ceiling and scrolls; a
    /// short note leaves them to the field. (In headless the field does not show what it does with
    /// them, so the test checks the decision.)
    #[test]
    fn page_keys_go_to_the_github_note_only_when_it_scrolls() {
        let rt = popup_on("rever o #", HostHealth::NoGh);
        assert!(
            rt.find("popup-host-note").is_some(),
            "the short note is there"
        );
        assert!(!crate::view::popup::note_scrolls(crate::testing::chat_of(
            &rt
        )));
        let (host, linked) = long_failure();
        let rt = popup_sized("rever o #", host, linked, crate::theme::size::MIN_WINDOW);
        assert!(crate::view::popup::note_scrolls(crate::testing::chat_of(
            &rt
        )));
    }

    /// The screen reader hears a list of options and which one is chosen.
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
        assert_eq!(chosen.len(), 1, "one chosen");
    }

    #[test]
    fn page_down_in_the_field_scrolls_the_long_github_note_of_the_hash_list() {
        let (host, linked) = long_failure();
        let mut rt = popup_sized("rever o #", host, linked, crate::theme::size::MIN_WINDOW);
        let before = el(&rt, "popup-host-note").rect[1];
        crate::testing::press(&mut rt, rune::Key::PageDown, rune::Mods::default());
        assert!(
            el(&rt, "popup-host-note").rect[1] < before - 0.5,
            "the note scrolled"
        );
        assert!(
            crate::testing::chat_of(&rt).composer.field.focused,
            "focus stays in the field"
        );
        assert!(rt.find("popup").is_some(), "the list stays open");
    }

    /// The same note in English, with the time in the English form.
    #[test]
    fn the_hash_list_notes_the_failed_reading_in_english() {
        let mut chat = board_01().chat();
        chat.composer.source = crate::sample::mentions();
        chat.composer.field = rune::TextEdit::new("rever o #").rich();
        chat.composer.field.set_caret("rever o #".len());
        chat.composer.field.focused = true;
        chat.shell.host = crate::sample::failed_read(
            ibid_core::ports::HostError::Offline,
            Some(at("2026-12-18T17:18:00Z")),
        );
        chat.shell.wall = at("2026-12-18T17:20:00Z");
        crate::view::composer::sync_popup(&mut chat, None);
        let s = crate::state::State {
            lang: crate::i18n::Lang::En,
            ..crate::testing::chat_state(chat)
        };
        let rt = crate::testing::rt_sized(s, (1280.0, 800.0), false);
        assert_eq!(
            text_of(&rt, "popup-host-note"),
            format!(
                "Could not read {}: GitHub did not respond. Check the internet connection and try again. Last read at 14:18.",
                crate::sample::REPO
            )
        );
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
            "inside the list"
        );
        let rt = popup_with("falar com @");
        assert!(rt.find("popup").is_some());
        assert!(rt.find("popup-host-note").is_none(), "@ is for people");
    }

    /// The `#` list has no copy block (it would sit below the fold, outside Tab): the sentence
    /// says where the block is, and fits in the list in both windows.
    #[test]
    fn the_hash_list_note_points_to_settings_instead_of_a_copy_block() {
        for size in [crate::app::SIZE, crate::theme::size::MIN_WINDOW] {
            let host = crate::sample::failed_read(ibid_core::ports::HostError::Unavailable, None);
            let rt = popup_sized("rever o #", host, vec![], size);
            // What happened and where to fix it; the command stays in settings, not in the
            // sentence.
            assert_eq!(
                text_of(&rt, "popup-host-note"),
                format!(
                    "Não foi possível ler {}: o gh está sem login. Veja em Configurações › GitHub.",
                    crate::sample::REPO
                ),
                "{size:?}"
            );
            assert!(rt.find("popup-host-cmd-0").is_none(), "{size:?}: no block");
            // The visible part of the note (the text scrolls inside it, as before).
            let (n, p) = (el(&rt, "popup-host-notes").rect, el(&rt, "popup").rect);
            assert!(
                n[1] >= p[1] - 0.5 && n[1] + n[3] <= p[1] + p[3] + 0.5,
                "{size:?}: note {n:?} inside list {p:?}"
            );
        }
        let rt = popup_with("rever o #");
        assert!(
            !text_of(&rt, "popup-host-note").contains("Configurações"),
            "no command, no path"
        );
    }

    #[test]
    fn without_gh_or_a_linked_repository_the_hash_list_says_why_it_has_no_issues() {
        let rt = popup_on("rever o #", HostHealth::NoGh);
        assert_eq!(
            text_of(&rt, "popup-host-note"),
            "Sem issues e PRs: o gh não está instalado."
        );
        let rt = popup_on("rever o #", HostHealth::NoRepos);
        assert_eq!(
            text_of(&rt, "popup-host-note"),
            "Sem issues e PRs: nenhum repositório vinculado a um projeto."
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
