//! Uma mensagem do fluxo: a hora na margem, o texto com as marcações e o que aconteceu com ela.

use std::ops::Range;

use ibid_core::card::Card;
use ibid_core::model::MessageState;
use ibid_core::tags::{TagKind, tag_name, tag_spans};
use rune::{El, col, row, text};

use super::parts::{Tag, button_sm, button_sm_disabled, chip, link, spinner, tag, thumb};
use super::result;
use crate::i18n::T;
use crate::state::{Chat, STILL_AFTER, State};
use crate::theme::{Theme, radius, size, space, type_};
use crate::worker::Job;

/// Acima disso o texto chega cortado, com "Mostrar tudo (N linhas)": 12 linhas, ou o tanto de
/// letras que 12 linhas de 80 levam (um parágrafo sem quebras também é longo).
const CLAMP_OVER: usize = 12;
const CLAMP_CHARS: usize = CLAMP_OVER * 80;
/// `.msg .text.is-clamped { max-height: 72px }`: três linhas de 24.
const CLAMP_LINES: usize = 3;

/// O texto como aparece, com as marcações (`#projeto`, `@pessoa`, `dono/repo#12`) que o core lê
/// e onde desenhar cada uma. Um nome entre aspas (`#"água viva"`) aparece sem elas. `#14`
/// sozinho fica como texto: depende do projeto. Sobrepostas, vale a primeira.
pub(crate) fn chips(text: &str) -> (String, Vec<Range<usize>>) {
    let mut shown = String::with_capacity(text.len());
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut from = 0;
    for (r, kind) in tag_spans(text) {
        if kind == TagKind::BareItem || r.start < from {
            continue;
        }
        shown.push_str(&text[from..r.start]);
        let start = shown.len();
        let tag = &text[r.clone()];
        if matches!(kind, TagKind::Project | TagKind::Person) {
            shown.push_str(&tag[..1]);
            shown.push_str(tag_name(tag));
        } else {
            shown.push_str(tag);
        }
        out.push(start..shown.len());
        from = r.end;
    }
    shown.push_str(&text[from..]);
    (shown, out)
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
    let (shown, ranges) = chips(&shown);
    let pills: Vec<_> = ranges.into_iter().map(|r| (r, chip(t))).collect();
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
    let mut body = col().grow(1.0).min_w(0.0);
    // Uma nota só de imagens não tem linha de texto.
    if !full.is_empty() {
        body = body.child(message);
    }
    if clamped {
        body = body.child(row().mt(space::S8).child(
            link(t, &k("show-all"), tr.show_all(lines)).on_press(move |s: &mut State| {
                with_chat(s, |c| c.full_text.insert(id));
            }),
        ));
    }
    let images = &card.message.attachments;
    if !images.is_empty() {
        // `.msg .attach`: as miniaturas, entre o texto e o que aconteceu.
        let shown = images.iter().enumerate().map(|(i, a)| {
            let px = chat.thumbs.get(&a.sha256).and_then(Option::as_ref);
            thumb(t, &format!("{}-{i}", k("msg-thumb")), tr.image(), px)
        });
        let mut row_ = row().flex_wrap().gap(space::S8).children(shown);
        if !full.is_empty() {
            row_ = row_.mt(space::S8);
        }
        body = body.child(row_);
    }
    body = body.child(outcome(chat, card, open, t, tr));
    // Uma linha só, mesmo com várias imagens; nem enquanto espera nem sob a nota que não foi
    // organizada (lá o aviso de falha já diz o que houve). Só nesta sessão: não fica gravado.
    let organized = matches!(
        card.state,
        MessageState::Structured | MessageState::AwaitingAnswer
    );
    if chat.images_not_read.contains(&id) && organized {
        body = body.child(
            text(tr.images_not_read(images.len()))
                .key(k("not-read"))
                .mt(space::S8)
                .font(type_::SMALL)
                .color(t.text_muted)
                .wrap(),
        );
    }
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
        // Sem quem organize, a nota espera guardada, sem o anel.
        (MessageState::Waiting, _) if chat.queued && !chat.started.contains_key(&id) => {
            status().child(small(k("waiting"), tr.queued().into()))
        }
        (MessageState::Waiting, _) => {
            // O modelo começou: os segundos contam, e depois de um tempo "Ainda organizando".
            let label = match chat.started.get(&id) {
                Some(at) => {
                    let secs = (chat.clock - at).max(0.0);
                    tr.organizing_for(secs as u64, secs >= STILL_AFTER)
                }
                None => tr.organizing().into(),
            };
            status()
                .child(spinner(t, &k("spin")))
                .child(small(k("waiting"), label))
        }
        (MessageState::Unstructured(why), _) => status()
            .child(tag(t, Tag::Danger, &k("failed"), tr.not_organized().into()))
            .child(small(
                k("reason"),
                tr.failure(*why, chat.provider.as_deref()),
            ))
            .child(
                button_sm(t, &k("retry"), tr.try_again()).on_press(move |s: &mut State| {
                    if let Some(w) = &s.worker {
                        let _ = w.send(Job::Retry(id));
                    }
                }),
            ),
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

/// Muda o que o fluxo mostra, se a tela é o chat: o fluxo é montado de novo.
pub(crate) fn with_chat<R>(s: &mut State, f: impl FnOnce(&mut Chat) -> R) -> Option<R> {
    match &mut s.screen {
        crate::state::Screen::Chat(c) => {
            c.stream_rev = c.stream_rev.wrapping_add(1);
            Some(f(c))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::chips;

    fn shown(text: &str) -> Vec<String> {
        let (shown, ranges) = chips(text);
        ranges.into_iter().map(|r| shown[r].to_owned()).collect()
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

    #[test]
    fn a_quoted_name_is_one_chip_shown_without_the_quotes() {
        let text =
            r#"reunião do #"água viva" com @"Maria Fernanda de Albuquerque Santos" e #notas"#;
        assert_eq!(
            shown(text),
            [
                "#água viva",
                "@Maria Fernanda de Albuquerque Santos",
                "#notas"
            ]
        );
        assert_eq!(
            chips(text).0,
            "reunião do #água viva com @Maria Fernanda de Albuquerque Santos e #notas"
        );
        // Sem a aspa que fecha, nada vira marcação e o texto fica como foi escrito.
        assert_eq!(chips(r#"#"água viva"#).0, r#"#"água viva"#);
        assert!(shown(r#"#"água viva"#).is_empty());
    }
}
