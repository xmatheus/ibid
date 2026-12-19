//! Uma mensagem do fluxo: a hora na margem, o texto com as marcações e o que aconteceu com ela.

use std::ops::Range;

use ibid_core::card::Card;
use ibid_core::model::MessageState;
use rune::{El, col, row, text};

use super::parts::{Tag, button_sm_disabled, chip, link, spinner, tag};
use super::result;
use crate::i18n::T;
use crate::state::{Chat, State};
use crate::theme::{Theme, radius, size, space, type_};

/// Acima disso o texto chega cortado, com "Mostrar tudo (N linhas)".
const CLAMP_OVER: usize = 12;
/// `.msg .text.is-clamped { max-height: 72px }`: três linhas de 24.
const CLAMP_LINES: usize = 3;

/// Onde estão `#projeto`, `@pessoa` e `dono/repo#12` no texto, em bytes. As mesmas regras de
/// nome que o core usa para ler as marcações: letras, números, `_`, `.` e `-`, sem o ponto final.
pub(crate) fn chips(text: &str) -> Vec<Range<usize>> {
    let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '-');
    let repo = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/');
    let mut out = Vec::new();
    for (at, sigil) in text.match_indices(['#', '@']) {
        let after = &text[at + 1..];
        let end = after.find(|c: char| !word(c)).unwrap_or(after.len());
        let name = after[..end].trim_end_matches(['.', '-']);
        let before = &text[..at];
        if name.is_empty() {
            continue;
        }
        if name.bytes().all(|b| b.is_ascii_digit()) {
            // Só `dono/repo#12`; `#14` sozinho depende do projeto e fica como texto.
            let start = before
                .char_indices()
                .rev()
                .find(|(_, c)| !repo(*c))
                .map_or(0, |(i, c)| i + c.len_utf8());
            let owner = &before[start..];
            let free = !before[..start]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric);
            let full = owner.split('/').filter(|p| !p.is_empty()).count() == 2
                && owner.matches('/').count() == 1;
            if sigil == "#" && free && full {
                out.push(start..at + 1 + name.len());
            }
            continue;
        }
        if before
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
        {
            continue;
        }
        out.push(at..at + 1 + name.len());
    }
    out
}

pub(crate) fn view(chat: &Chat, card: &Card, open: bool, t: &Theme, tr: &T) -> El {
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    let local = card.message.sent_at.with_timezone(&chat.tz);
    let time = text(tr.time(local.time()))
        .key(k("time"))
        .font(type_::TIME)
        .color(t.text_muted)
        .w(size::TIME);
    let full = &card.message.text;
    let lines = full.lines().count();
    let clamped = lines > CLAMP_OVER && !chat.full_text.contains(&id);
    let shown = if clamped {
        full.lines()
            .take(CLAMP_LINES)
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        full.clone()
    };
    let pills: Vec<_> = chips(&shown).into_iter().map(|r| (r, chip(t))).collect();
    let mut message = text(shown)
        .key(k("text"))
        .font(type_::BODY)
        .color(t.text)
        .wrap_anywhere()
        .selectable(true)
        .pills(pills);
    if clamped {
        message = message.max_lines(CLAMP_LINES);
    }
    let mut body = col().grow(1.0).min_w(0.0).child(message);
    if clamped {
        body = body.child(
            row().mt(space::S8).child(
                link(t, &k("show-all"), tr.show_all(lines))
                    .on_press(move |s: &mut State| with_chat(s, |c| c.full_text.insert(id))),
            ),
        );
    }
    body = body.child(outcome(chat, card, open, t, tr));
    row()
        .key(k("msg"))
        .gap(space::S8)
        .mb(space::S24)
        .child(time)
        .child(body)
}

/// O que aconteceu com a mensagem, abaixo do texto.
fn outcome(chat: &Chat, card: &Card, open: bool, t: &Theme, tr: &T) -> El {
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    // `.msg .status`: 13/20, cinza, com espaço de 8 entre as peças.
    let status = || {
        row()
            .mt(space::S8)
            .gap(space::S8)
            .items_center()
            .flex_wrap()
    };
    let small = |key: String, s: String| text(s).key(key).font(type_::SMALL).color(t.text_muted);
    match (&card.state, &card.question) {
        (MessageState::Waiting, _) => status()
            .child(spinner(t, &k("spin")))
            .child(small(k("waiting"), tr.organizing().into())),
        (MessageState::Unstructured(why), _) => status()
            .child(tag(t, Tag::Danger, &k("failed"), tr.not_organized().into()))
            .child(small(k("reason"), tr.failure(*why).into()))
            // Tentar de novo de verdade chega com o trabalhador (etapa 6).
            .child(button_sm_disabled(t, &k("retry"), tr.try_again())),
        (MessageState::AwaitingAnswer, Some(q)) => {
            // As respostas chegam na etapa 8; até lá as opções aparecem desabilitadas.
            let options = q
                .options
                .iter()
                .enumerate()
                .map(|(i, o)| button_sm_disabled(t, &format!("{}-{i}", k("option")), o));
            col()
                .key(k("ask"))
                .mt(space::S8)
                .border(size::STROKE, t.border_hover)
                .radius(radius::LG)
                .padding(space::S16)
                .child(row().mb(space::S4).child(tag(
                    t,
                    Tag::Neutral,
                    &k("ask-tag"),
                    tr.question_tag().into(),
                )))
                .child(
                    text(q.text.clone())
                        .key(k("question"))
                        .font(type_::SMALL)
                        .color(t.text)
                        .wrap()
                        .mb(space::S8),
                )
                .child(
                    row()
                        .flex_wrap()
                        .items_center()
                        .gap(space::S8)
                        .children(options)
                        .child(button_sm_disabled(
                            t,
                            &k("answer-text"),
                            tr.answer_in_text(),
                        )),
                )
        }
        _ if open => result::card(chat, card, t, tr),
        _ => result::compact(chat, card, t, tr),
    }
}

/// Muda o chat, se a tela é o chat.
pub(crate) fn with_chat<R>(s: &mut State, f: impl FnOnce(&mut Chat) -> R) {
    if let crate::state::Screen::Chat(c) = &mut s.screen {
        f(c);
    }
}

#[cfg(test)]
mod tests {
    use super::chips;

    fn shown(text: &str) -> Vec<&str> {
        chips(text).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn projects_people_and_issues_become_chips() {
        assert_eq!(
            shown("mudamos pra sqlite. o @João revê a migração até sexta #notas"),
            ["@João", "#notas"]
        );
        assert_eq!(
            shown("no #api, ver acme/site#12 e #água-viva."),
            ["#api", "acme/site#12", "#água-viva"]
        );
        assert_eq!(
            shown("#site-institucional-da-cooperativa-2027"),
            ["#site-institucional-da-cooperativa-2027"]
        );
    }

    #[test]
    fn what_is_not_a_tag_stays_text() {
        assert!(
            shown("e#1 a@b.com issue #14 # @ #12").is_empty(),
            "{:?}",
            shown("e#1 a@b.com issue #14 # @ #12")
        );
        assert_eq!(shown("fim de frase #notas."), ["#notas"]);
    }
}
