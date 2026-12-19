//! A faixa do topo (`.banner` de `components.css`): só para um problema do app inteiro, uma de
//! cada vez. Fundo neutro; só o ícone leva a cor do aviso.

use rune::{El, col, icon, row, text};

use super::parts::{button_sm, button_sm_disabled};
use crate::health::{Banner, banner};
use crate::i18n::T;
use crate::icons;
use crate::state::{Chat, Screen, State};
use crate::theme::{Theme, size, space, type_};
use crate::worker::Job;

/// `.banner { min-height: 40px }`.
const MIN_H: f32 = 40.0;

/// A faixa que o estado de quem organiza pede, se pede.
pub(crate) fn view(chat: &Chat, t: &Theme, tr: &T) -> Option<El> {
    let which = banner(&chat.health, &chat.host)?;
    let (ic, ink) = match which {
        Banner::Offline { .. } => (&icons::OFFLINE, t.text_muted),
        Banner::NotConfigured | Banner::LoggedOut => (&icons::WARN, t.warn_text),
    };
    let sentence = match which {
        Banner::NotConfigured => tr.banner_not_configured().to_owned(),
        Banner::LoggedOut => tr.banner_logged_out(chat.provider.as_deref()),
        Banner::Offline { .. } => tr.banner_offline().to_owned(),
    };
    let mut body = col().grow(1.0).min_w(0.0).child(
        text(sentence)
            .key("banner-text")
            .font(type_::SMALL)
            .color(t.text)
            .wrap(),
    );
    // Ainda não há tela de ajustes: o comando que configura, para copiar.
    if which == Banner::NotConfigured {
        body = body.child(
            row()
                .gap(space::S8)
                .items_baseline()
                .flex_wrap()
                .child(
                    text(tr.configure_hint())
                        .key("banner-hint")
                        .font(type_::SMALL)
                        .color(t.text_muted),
                )
                .child(
                    text(tr.configure_command())
                        .key("banner-command")
                        .font(type_::MONO)
                        .color(t.text)
                        .selectable(true),
                ),
        );
    }
    let mut bar = row()
        .key("banner")
        .w_full()
        .min_h(MIN_H)
        .py(space::S4)
        .pl(space::S24)
        .pr(space::S16)
        .gap(space::S8)
        .items_center()
        .fill(t.fill_1)
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider)
        .child(icon(ic, size::ICON).color(ink))
        .child(body);
    if let Banner::Offline { .. } = which {
        if let Some(at) = chat.retried_at {
            bar = bar.child(
                text(tr.retried(at.with_timezone(&chat.tz).time()))
                    .key("banner-retried")
                    .font(type_::SMALL)
                    .color(t.text_muted),
            );
        }
        bar = bar.child(if chat.retrying.is_some() {
            button_sm_disabled(t, "banner-retry", tr.try_now())
        } else {
            button_sm(t, "banner-retry", tr.try_now()).on_press(try_now)
        });
    }
    Some(bar)
}

/// "Tentar agora": um pedido de cada vez; a resposta (`Done`) religa o botão.
fn try_now(s: &mut State) {
    let State { screen, worker, .. } = s;
    let (Screen::Chat(c), Some(w)) = (screen, worker.as_ref()) else {
        return;
    };
    if c.retrying.is_none()
        && let Ok(seq) = w.send(Job::RetryNow)
    {
        c.retrying = Some(seq);
        c.retried_at = None;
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
        chat.health = health;
        chat
    }

    #[test]
    fn not_configured_says_so_and_shows_the_command_in_mono() {
        let rt = chat_rt(with(ProviderHealth::NotConfigured));
        assert_eq!(
            text_of(&rt, "banner-text"),
            "Nenhum modelo configurado. Suas notas ficam guardadas, sem organizar."
        );
        assert_eq!(
            text_of(&rt, "banner-command"),
            "ibid config provider claude"
        );
        let mono = el(&rt, "banner-command").text_style.unwrap();
        let body = el(&rt, "banner-text").text_style.unwrap();
        assert_ne!(mono.family, body.family, "o comando em letra mono");
        assert!(rt.find("banner-retry").is_none());
    }

    #[test]
    fn logged_out_names_the_program() {
        let rt = chat_rt(with(ProviderHealth::LoggedOut));
        assert_eq!(
            text_of(&rt, "banner-text"),
            "O Claude Code está deslogado. Suas notas ficam guardadas, sem organizar."
        );
        assert!(rt.find("banner-retry").is_none());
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
    fn no_banner_when_ready_missing_or_only_github_fails() {
        for h in [ProviderHealth::Ready, ProviderHealth::Missing] {
            let mut chat = with(h);
            chat.host = HostHealth::Failed {
                why: ibid_core::ports::HostError::Offline,
                last: None,
            };
            assert!(chat_rt(chat).find("banner").is_none());
        }
    }

    #[test]
    fn try_now_asks_once_is_off_while_it_runs_and_says_what_happened() {
        let (worker, inbox) = Worker::idle();
        let mut chat = with(ProviderHealth::Offline {
            since: at("2026-12-18T17:20:00Z"),
        });
        chat.wall = at("2026-12-18T17:35:00Z");
        chat.tz = chrono::FixedOffset::west_opt(3 * 3600).unwrap();
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            ..crate::testing::state(crate::state::Screen::Chat(Box::new(chat)))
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
    fn notes_waiting_because_of_no_network_read_queued_with_since_and_no_try_again() {
        let chat = crate::sample::offline();
        let waiting: Vec<_> = chat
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
                "issue 14 fechou: 2 notas possivelmente vencidas"
            );
            assert_eq!(el(&rt, &k).fill.hex(), warn);
        }
    }

    /// O board 01 com `typed` no campo, a lista de exemplo e a última leitura do GitHub falhada.
    fn popup_with(typed: &str) -> rune::Runtime<crate::state::State> {
        let mut chat = board_01().chat();
        chat.source = crate::sample::mentions();
        chat.field = rune::TextEdit::new(typed).rich();
        chat.field.set_caret(typed.len());
        chat.field.focused = true;
        chat.host = HostHealth::Failed {
            why: ibid_core::ports::HostError::Offline,
            last: Some(at("2026-12-18T17:18:00Z")),
        };
        chat.wall = at("2026-12-18T17:20:00Z");
        crate::view::composer::sync_popup(&mut chat, None);
        chat_rt(chat)
    }

    #[test]
    fn the_hash_list_notes_when_the_last_github_reading_failed() {
        let rt = popup_with("rever o #");
        assert_eq!(
            text_of(&rt, "popup-host-note"),
            "Issues e PRs indisponíveis: o GitHub não respondeu. Lidos pela última vez às 14h18."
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
}
