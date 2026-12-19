//! Uma mensagem do fluxo: a hora na margem, o texto com as marcações e o que aconteceu com ela.

use std::ops::Range;

use ibid_core::card::Card;
use ibid_core::model::MessageState;
use ibid_core::tags::{TagKind, tag_spans};
use rune::{El, col, row, text};

use super::parts::{Tag, button_sm_disabled, chip, link, spinner, tag};
use super::result;
use crate::i18n::T;
use crate::state::{Chat, State};
use crate::theme::{Theme, radius, size, space, type_};

/// Acima disso o texto chega cortado, com "Mostrar tudo (N linhas)": 12 linhas, ou o tanto de
/// letras que 12 linhas de 80 levam (um parágrafo sem quebras também é longo).
const CLAMP_OVER: usize = 12;
const CLAMP_CHARS: usize = CLAMP_OVER * 80;
/// `.msg .text.is-clamped { max-height: 72px }`: três linhas de 24.
const CLAMP_LINES: usize = 3;

/// Onde desenhar as marcações (`#projeto`, `@pessoa`, `dono/repo#12`), como o core as lê.
/// `#14` sozinho fica como texto: depende do projeto. Sobrepostas, vale a primeira.
pub(crate) fn chips(text: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (r, kind) in tag_spans(text) {
        let after_last = out.last().is_none_or(|l| r.start >= l.end);
        if kind != TagKind::BareItem && after_last {
            out.push(r);
        }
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
    let long = lines > CLAMP_OVER || full.chars().count() > CLAMP_CHARS;
    let clamped = long && !chat.full_text.contains(&id);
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
        body = body.child(row().mt(space::S8).child(
            link(t, &k("show-all"), tr.show_all(lines)).on_press(move |s: &mut State| {
                with_chat(s, |c| c.full_text.insert(id));
            }),
        ));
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
            .child(small(
                k("reason"),
                tr.failure(*why, chat.provider.as_deref()),
            ))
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
        // Sem itens (nada a guardar, ou desfeita) não há cartão a abrir: só a linha compacta.
        _ if open && !card.lines.is_empty() => result::card(chat, card, t, tr),
        _ => result::compact(chat, card, t, tr),
    }
}

/// Muda o chat, se a tela é o chat.
pub(crate) fn with_chat<R>(s: &mut State, f: impl FnOnce(&mut Chat) -> R) -> Option<R> {
    match &mut s.screen {
        crate::state::Screen::Chat(c) => Some(f(c)),
        _ => None,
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
    fn what_the_core_does_not_read_as_a_tag_stays_text() {
        for text in [
            "e#1 a@b.com issue #14 # @ #12",
            "acme/site#012",
            "./site#12",
            "acme/site#99999999999999999999999",
            "#٣٤",
        ] {
            assert!(shown(text).is_empty(), "{text}: {:?}", shown(text));
        }
        assert_eq!(shown("fim de frase #notas."), ["#notas"]);
        // Duas marcações que se sobrepõem: fica a primeira.
        assert_eq!(shown("#a/b#12"), ["#a"]);
    }
}
