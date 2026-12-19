//! O que o modelo fez com a mensagem: o cartão aberto (`.result`) ou a linha compacta
//! (`.result.compact`) das mensagens antigas.

use std::ops::Range;

use chrono::NaiveDate;
use ibid_core::card::{Card, CardLine};
use ibid_core::ids::ClaimId;
use ibid_core::model::{Author, Claim, INBOX_NAME};
use ibid_core::state::Standing;
use rune::{El, PillStyle, Tx, col, el, row, text};

use super::actions::{card_error, undo_key_acts, undo_target};
use super::message::{act, with_chat};
use super::parts::{Button, Tag, as_link, chip, link, strong, tag};
use super::picker;
use crate::i18n::{T, kind_name};
use crate::screens::picker::OnCards;
use crate::state::{Chat, State};
use crate::theme::{Theme, radius, size, space, type_};
use crate::worker::{Job, JobError};

/// O que o apagado do cartão desfeito usa: `.result.is-undone .what, .diff { opacity: .5 }`.
const UNDONE_OPACITY: f32 = 0.5;

/// Com mais itens que isso, o cartão mostra os primeiros e "Mostrar mais N itens".
const FIRST_ITEMS: usize = 3;

/// O nome de um projeto como a pessoa o vê: o reservado é "Notas sem projeto".
fn project_name<'a>(tr: &T, name: &'a str) -> &'a str {
    if name == INBOX_NAME { tr.inbox() } else { name }
}

struct Days {
    tz: chrono::FixedOffset,
    today: NaiveDate,
}

impl Days {
    fn of(chat: &Chat) -> Self {
        Self {
            tz: chat.shell.tz,
            today: chat.shell.now.with_timezone(&chat.shell.tz).date_naive(),
        }
    }
    fn day(&self, c: &Claim) -> NaiveDate {
        c.created_at.with_timezone(&self.tz).date_naive()
    }
}

/// O cartão aberto: cada item com seu tipo, onde ficou e o que trocou; no pé, quem organizou e
/// "Desfazer". Desfeito, os itens apagados, quando, o que voltou a valer e "Refazer". Devolve
/// também se o pé já disse o erro do último pedido (desfazer que não deu).
pub(crate) fn card(chat: &Chat, card: &Card, on: OnCards, t: &Theme, tr: &T) -> (El, bool) {
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    let days = Days::of(chat);
    let lines = &shown_lines(card);
    let all = chat.stream.all_items.contains(&id) || lines.len() <= FIRST_ITEMS;
    let shown = if all { lines.len() } else { FIRST_ITEMS };
    let mut result = col()
        .key(k("result"))
        .mt(space::S8)
        .border(size::STROKE, t.border)
        .radius(radius::LG)
        .clip_rounded(radius::LG);
    let mut told_on_line = false;
    for (i, line) in lines.iter().take(shown).enumerate() {
        let control = picker::line_control(chat, card, line, on.moved, t, tr);
        let error = picker::line_error(chat, card, line, t, tr);
        told_on_line |= error.is_some();
        let at = At {
            i,
            undone: card.undone,
            control,
            error,
        };
        result = result.child(claim(t, tr, &days, &k, line, at));
    }
    // Organizada nesta sessão: quanto o modelo levou ("Sonnet via Claude Code · 4 s").
    let via = card.lines.iter().find_map(|l| match &l.claim.author {
        Author::Model { provider, model } => Some(match chat.stream.took.get(&id) {
            Some(d) => format!(
                "{}{}{}",
                tr.via(provider, model),
                tr.meta_sep(),
                tr.seconds(d.as_secs())
            ),
            None => tr.via(provider, model),
        }),
        Author::User => None,
    });
    let mut foot = row()
        .key(k("foot"))
        .min_h(size::CONTROL)
        .items_center()
        .gap(space::S16)
        .py(space::S4)
        .pl(space::S16)
        .pr(space::S8)
        .fill(t.fill_1);
    if !lines.is_empty() {
        foot = foot.border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider);
    }
    if card.undone {
        // Board 07: "Desfeita às 14h06", o que voltou a valer e "Refazer".
        if let Some(at) = card.undone_at {
            foot = foot.child(
                text(tr.undone_at(at.with_timezone(&chat.shell.tz).time()))
                    .key(k("undone-at"))
                    .font(strong(type_::SMALL))
                    .color(t.text),
            );
        }
        // Só o que vale agora: o que outra nota trocou depois não "voltou a valer".
        let back: Vec<&str> = card.holds_again.iter().map(|c| c.text.as_str()).collect();
        if !back.is_empty() {
            foot = foot.child(
                text(tr.holds_again(&back))
                    .key(k("back"))
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .min_w(0.0)
                    .wrap(),
            );
        }
        foot = foot.child(el().grow(1.0));
        let told = match chat.stream.card_errors.get(&id) {
            Some(e) => {
                foot = foot.children(card_error(chat, card, e, t, tr).parts(t));
                true
            }
            None => false,
        };
        foot = foot.child(
            Button::new(&k("redo"), tr.redo())
                .on_press(move |s: &mut State| {
                    act(s, id, Job::Redo(id));
                })
                .el(t),
        );
        return (result.child(foot), told || told_on_line);
    }
    // Board 07: desfazer que não deu fica no pé, no lugar de quem organizou e de "Desfazer".
    if let Some(e @ (_, JobError::Undo(_))) = chat.stream.card_errors.get(&id) {
        return (
            result.child(foot.children(card_error(chat, card, e, t, tr).parts(t))),
            true,
        );
    }
    if let Some(via) = via {
        foot = foot.child(
            text(via)
                .key(k("via"))
                .font(type_::SMALL)
                .color(t.text_muted),
        );
    }
    foot = foot.child(el().grow(1.0));
    if !all {
        foot = foot.child(
            link(
                t,
                &k("show-more"),
                tr.show_more(lines.len() - FIRST_ITEMS),
                false,
            )
            .on_press(move |s: &mut State| {
                with_chat(s, |c| c.stream.all_items.insert(id));
            }),
        );
    }
    let undo_key = k("undo");
    let mut undo = Button::new(&undo_key, tr.undo()).on_press(move |s: &mut State| {
        act(s, id, Job::Undo(id));
    });
    // O atalho só aparece no cartão que ele desfaz, e só quando a tecla age.
    if undo_key_acts(chat) && !on.open && undo_target(chat).is_some_and(|c| c.message.id == id) {
        undo = undo.cap(tr.ctrl_z());
    }
    (result.child(foot.child(undo.el(t))), told_on_line)
}

/// Os itens como o cartão os mostra: a cópia movida no lugar do item de onde veio (com o que ele
/// substituía ou concluía), e o item movido não aparece de novo. Um cartão desfeito, os itens
/// como eram.
pub(crate) fn shown_lines(card: &Card) -> Vec<CardLine> {
    let lines = if card.undone {
        &card.undone_lines
    } else {
        &card.lines
    };
    // A cópia de um movimento substitui um item da própria nota (o modelo só substitui itens de
    // notas anteriores): pela relação, não pelo estado, que numa nota desfeita é «retratado».
    let copy_of = |l: &CardLine| {
        lines.iter().find(|c| {
            c.claim.message == l.claim.message && c.replaces.iter().any(|r| r.id == l.claim.id)
        })
    };
    let copies: Vec<ClaimId> = lines
        .iter()
        .filter_map(copy_of)
        .map(|c| c.claim.id)
        .collect();
    lines
        .iter()
        .filter(|l| !copies.contains(&l.claim.id))
        .map(|origin| {
            let mut now = origin;
            while let Some(copy) = copy_of(now) {
                now = copy;
            }
            CardLine {
                replaces: origin.replaces.clone(),
                concludes: origin.concludes.clone(),
                ..now.clone()
            }
        })
        .collect()
}

/// `.result .claim`: a cabeça (tipo e onde) e o texto, ou a troca `−antigo` / `+novo`.
/// Onde a linha está no cartão e o que vai nela além do item: o link ou botão da cabeça e a
/// linha de erro embaixo.
struct At {
    i: usize,
    undone: bool,
    control: Option<El>,
    error: Option<El>,
}

fn claim(
    t: &Theme,
    tr: &T,
    days: &Days,
    k: &dyn Fn(&str) -> String,
    line: &CardLine,
    At {
        i,
        undone,
        control,
        error,
    }: At,
) -> El {
    let part = |p: &str| format!("{}-{i}", k(p));
    let mut meta: Vec<String> = Vec::new();
    if !line.projects.is_empty() {
        let names: Vec<&str> = line.projects.iter().map(|p| project_name(tr, p)).collect();
        meta.push(tr.in_projects(&names.join(tr.list_sep())));
    }
    meta.extend(line.people.iter().cloned());
    if let Some(due) = line.claim.due {
        meta.push(tr.due(due, days.today));
    }
    let dated = |cs: &[Claim]| -> Vec<_> { cs.iter().map(|c| (c.kind, days.day(c))).collect() };
    if !line.replaces.is_empty() {
        meta.push(tr.replaces(&dated(&line.replaces), days.today));
    }
    if !line.concludes.is_empty() {
        meta.push(tr.concludes(&dated(&line.concludes), days.today));
    }
    // Num cartão antigo aberto, o item que já não vale leva a etiqueta quieta do seu estado.
    // O dia em que deixou de valer, o mesmo da página do projeto e do painel.
    let ended = line
        .ended_at
        .map_or(days.today, |at| at.with_timezone(&days.tz).date_naive());
    let kind = line.claim.kind;
    let state = match line.standing {
        Standing::SupersededBy(_) => Some(tr.superseded_on(kind, ended, days.today)),
        Standing::ConcludedBy(_) => Some(tr.concluded_on(ended, days.today)),
        // O core tira do cartão os itens desfeitos: `Retracted` não chega aqui.
        Standing::Current | Standing::Pending(_) | Standing::Retracted => None,
    };
    let dim = if undone { UNDONE_OPACITY } else { 1.0 };
    let mut head = row()
        .items_baseline()
        .gap(space::S8)
        .child(
            text(kind_name(tr.0, line.claim.kind))
                .key(part("kind"))
                .font(strong(type_::SMALL))
                .color(t.text),
        )
        .child(
            text(meta.join(tr.meta_sep()))
                .key(part("meta"))
                .font(type_::SMALL)
                .color(t.text_muted)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        );
    let quiet = state.is_some();
    if let Some(label) = state {
        head = head.child(tag(t, Tag::Neutral, &part("state"), label));
    }
    head = head.children(control);
    let mut item = col()
        .key(part("claim"))
        .py(space::S8)
        .px(space::S16)
        .child(head);
    if i > 0 {
        item = item.border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider);
    }
    let item = if line.replaces.is_empty() {
        item.child(opens(
            t,
            text(line.claim.text.clone())
                .key(part("what"))
                .font(type_::SMALL)
                .color(if quiet { t.text_muted } else { t.text })
                .wrap()
                .mt(space::S4)
                .opacity(dim),
            line.claim.id,
            part("what"),
        ))
    } else {
        // `.diff`: mono 13/20; o antigo riscado sobre o vermelho, o novo sobre o verde.
        // `.diff > div { gap: 8px }`: o sinal e o texto lado a lado; só o texto é riscado.
        let diff_row = |key: String, sign: &'static str, body: &str, fill, ink, struck: bool| {
            let mut words = text(body.to_owned())
                .key(format!("{key}-text"))
                .font(type_::MONO)
                .color(ink)
                .grow(1.0)
                .min_w(0.0)
                .wrap_anywhere();
            if struck {
                words = words.strike(0, body.len(), None);
            }
            row()
                .key(key)
                .py(size::DIFF_PAD)
                .px(space::S8)
                .gap(space::S8)
                .fill(fill)
                .child(text(sign).font(type_::MONO).color(ink))
                .child(words)
        };
        let mut diff = col()
            .key(part("diff"))
            .opacity(dim)
            .mt(space::S4)
            .radius(radius::SM)
            .clip_rounded(radius::SM);
        for (j, old) in line.replaces.iter().enumerate() {
            let key = if j == 0 {
                part("rem")
            } else {
                format!("{}-{j}", part("rem"))
            };
            diff = diff.child(diff_row(
                key,
                tr.removed_sign(),
                &old.text,
                t.removed_bg,
                t.removed_text,
                true,
            ));
        }
        diff = diff.child(opens(
            t,
            diff_row(
                part("add"),
                tr.added_sign(),
                &line.claim.text,
                t.added_bg,
                t.added_text,
                false,
            ),
            line.claim.id,
            part("add"),
        ));
        item.child(diff)
    };
    item.children(error)
}

/// O texto do item no cartão abre o item no painel (papel `link`, no Tab, Enter aperta); ao
/// fechar, o foco volta a ele.
fn opens(t: &Theme, el: El, id: ClaimId, key: String) -> El {
    as_link(t, el)
        .on_press(move |s: &mut State, tx: &mut Tx| crate::screens::item::open(s, tx, id, &key))
}

/// O que a nota virou, em poucas palavras: "Guardada como tarefa", "Guardada como 12 itens".
pub(crate) fn what_saved(card: &Card, tr: &T) -> String {
    match shown_lines(card).as_slice() {
        _ if card.undone => tr.undone().to_owned(),
        // Board 07: descartar a pergunta não é desfazer; sem "Refazer".
        [] if card.dismissed => format!(
            "{}{}{}",
            tr.saved_no_items(),
            tr.meta_sep(),
            tr.question_dismissed()
        ),
        [] => tr.saved_no_items().to_owned(),
        [one] => match one.concludes.first() {
            Some(done) => tr.concluded(done.kind),
            None => tr.saved_as(one.claim.kind),
        },
        many => tr.saved_items(many.len()),
    }
}

/// A frase da linha compacta: o que aconteceu, onde (os projetos como chips) e o que a pessoa
/// respondeu. "Guardada como tarefa em notas".
pub(crate) fn summary(card: &Card, t: &Theme, tr: &T) -> (String, Vec<(Range<usize>, PillStyle)>) {
    let what = what_saved(card, tr);
    let mut names: Vec<&str> = Vec::new();
    let lines = shown_lines(card);
    for p in lines.iter().flat_map(|l| &l.projects) {
        let p = project_name(tr, p);
        if !names.contains(&p) {
            names.push(p);
        }
    }
    let mut summary = what;
    let mut pills = Vec::new();
    if !names.is_empty() && !card.undone {
        summary.push_str(tr.in_word());
        for (i, n) in names.iter().enumerate() {
            if i > 0 {
                summary.push_str(tr.list_sep());
            }
            pills.push((summary.len()..summary.len() + n.len(), chip(t)));
            summary.push_str(n);
        }
    }
    // Board 07: a pergunta respondida fica na linha, com o que a pessoa respondeu.
    if let (false, Some((_, said))) = (card.undone, card.answered.last()) {
        summary.push_str(&tr.you_answered(said));
    }
    (summary, pills)
}

/// `.result.compact`: uma linha que diz o que aconteceu e onde, e "abrir".
pub(crate) fn compact(chat: &Chat, card: &Card, t: &Theme, tr: &T) -> El {
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    let days = Days::of(chat);
    let (summary, pills) = summary(card, t, tr);
    let mut line = row()
        .key(k("compact"))
        .mt(space::S4)
        .items_center()
        .flex_wrap()
        .gap(space::S8)
        .child(
            text(summary)
                .key(k("summary"))
                .font(type_::SMALL)
                .color(t.text_muted)
                .wrap()
                .pills(pills),
        );
    let lines = shown_lines(card);
    let replaced = lines.iter().find_map(|l| match l.standing {
        Standing::SupersededBy(_) => l.replaced_by.as_ref().map(|new| (l, new)),
        _ => None,
    });
    if let Some((l, new)) = replaced {
        let ended = l.ended_at.map_or_else(
            || days.day(new),
            |at| at.with_timezone(&days.tz).date_naive(),
        );
        let (msg, when) = (
            new.message,
            tr.superseded_on(l.claim.kind, ended, days.today),
        );
        // Board 07: a substituída leva à nova, aberta e à vista.
        return line
            .child(tag(t, Tag::Neutral, &k("superseded"), when))
            .child(link(t, &k("open"), tr.open_new().into(), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    with_chat(s, |c| c.stream.expanded.insert(msg));
                    tx.scroll_into_view(format!("msg-{}", msg.0));
                },
            ));
    }
    if !card.lines.is_empty() || card.undone {
        line = line.child(
            link(t, &k("open"), tr.open_result().into(), false).on_press(move |s: &mut State| {
                with_chat(s, |c| c.stream.expanded.insert(id));
            }),
        );
    }
    line
}

#[cfg(test)]
mod tests {
    use ibid_core::ids::MessageId;
    use ibid_core::state::Standing;
    use rune::{Key, Mods, Runtime};

    use crate::sample::{concluded, item, replaced, reply};
    use crate::state::State;
    use crate::testing::{CTRL, chat_of, click, el, key, press, settle, text_of, typ, with_model};

    fn card(rt: &Runtime<State>, id: MessageId) -> &ibid_core::card::Card {
        chat_of(rt)
            .stream
            .cards
            .iter()
            .find(|c| c.message.id == id)
            .unwrap()
    }

    fn standing_of(rt: &Runtime<State>, id: MessageId) -> Standing {
        card(rt, id).lines[0].standing
    }

    /// O campo de escrever em foco, pelo clique.
    fn focus_field(rt: &mut Runtime<State>) {
        let (x, y) = rt.find("field").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
    }

    #[test]
    fn undo_by_button_dims_the_card_says_what_holds_again_and_redo_restores_it() {
        let (notes, old, new) = replaced(false);
        let (mut rt, _model) = with_model(&notes);
        assert_eq!(text_of(&rt, &key("undo", new)), "Desfazer");
        assert_eq!(text_of(&rt, &format!("{}-cap", key("undo", new))), "Ctrl Z");
        click(&mut rt, &key("undo", new));
        settle(&mut rt, "desfeita", |rt| card(rt, new).undone);
        settle(&mut rt, "a antiga vale de novo", |rt| {
            standing_of(rt, old) == Standing::Current
        });
        assert!(
            rt.find(&key("result", new)).is_some(),
            "o cartão continua aberto"
        );
        assert_eq!(text_of(&rt, &key("undone-at", new)), "Desfeita às 14h06");
        assert_eq!(
            text_of(&rt, &key("back", new)),
            "\"Banco: Postgres\" voltou a valer"
        );
        assert!(el(&rt, &format!("{}-0", key("claim", new))).opacity >= 0.99);
        let diff = el(&rt, &format!("{}-0", key("diff", new)));
        assert!(
            (diff.opacity - 0.5).abs() < 0.01,
            "o que foi desfeito, apagado"
        );
        assert!(rt.find(&key("undo", new)).is_none());
        click(&mut rt, &key("redo", new));
        settle(&mut rt, "refeita", |rt| !card(rt, new).undone);
        settle(&mut rt, "a antiga substituída de novo", |rt| {
            matches!(standing_of(rt, old), Standing::SupersededBy(_))
        });
        assert!(rt.find(&key("undo", new)).is_some());
        assert!(rt.find(&key("undone-at", new)).is_none());
    }

    #[test]
    fn a_blocked_undo_shows_the_tag_and_the_note_and_changes_nothing() {
        let (notes, task, done) = concluded();
        let mut chat = notes.chat();
        chat.stream.expanded.insert(task);
        let (mut rt, _model) = {
            let (model, replies, _) = crate::testing::Scripted::new();
            let clock = ibid_core::testing::FixedClock::at("2026-12-18T17:06:00Z");
            let backend = crate::testing::TestBackend::new(notes.shared(), clock, Some(model));
            (crate::testing::worker_rt(chat, backend), replies)
        };
        click(&mut rt, &key("undo", task));
        settle(&mut rt, "o erro", |rt| {
            chat_of(rt).stream.card_errors.contains_key(&task)
        });
        assert_eq!(text_of(&rt, &key("blocked", task)), "Não desfeita");
        assert_eq!(
            text_of(&rt, &key("blocked-why", task)),
            "outra nota já concluiu esta tarefa"
        );
        assert!(!card(&rt, task).undone, "nada mudou");
        assert!(matches!(standing_of(&rt, task), Standing::ConcludedBy(_)));
        click(&mut rt, &key("see-note", task));
        assert!(
            chat_of(&rt).stream.expanded.contains(&done),
            "a nota que concluiu, aberta"
        );
    }

    #[test]
    fn a_blocked_redo_names_the_newer_note_and_changes_nothing() {
        let (notes, _old, new) = replaced(false);
        notes.undo(new);
        let duck = notes.note(
            "não é só sqlite: vamos de duckdb #notas",
            Some(Ok(crate::sample::reply(
                &[crate::sample::item("decision", "Banco: DuckDB", &["notas"])],
                &[("supersedes", 0, "k1")],
                None,
            ))),
        );
        let mut chat = notes.chat();
        chat.stream.expanded.insert(new);
        let (mut rt, _model) = {
            let (model, replies, _) = crate::testing::Scripted::new();
            let clock = ibid_core::testing::FixedClock::at("2026-12-18T17:10:00Z");
            let backend = crate::testing::TestBackend::new(notes.shared(), clock, Some(model));
            (crate::testing::worker_rt(chat, backend), replies)
        };
        click(&mut rt, &key("redo", new));
        settle(&mut rt, "o erro", |rt| {
            chat_of(rt).stream.card_errors.contains_key(&new)
        });
        assert_eq!(text_of(&rt, &key("blocked", new)), "Não refeita");
        assert_eq!(
            text_of(&rt, &key("blocked-why", new)),
            "outra nota já substituiu o item que esta substituía"
        );
        assert!(card(&rt, new).undone, "nada mudou");
        click(&mut rt, &key("see-note", new));
        assert!(
            chat_of(&rt).stream.expanded.contains(&duck),
            "a nota mais nova, aberta"
        );
    }

    #[test]
    fn ctrl_z_never_undoes_a_card_while_an_image_is_attached_or_an_answer_draft_is_open() {
        let (notes, _old, new) = replaced(false);
        let (mut rt, _model) = with_model(&notes);
        focus_field(&mut rt);
        rt.update(|s, _| {
            if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                c.composer.attached.push(crate::attach::Attached {
                    id: 1,
                    image: crate::attach::Pending {
                        mime: "image/png",
                        bytes: std::sync::Arc::new(crate::sample::print_png(8, 8)),
                        name: Some("print da migração.png".into()),
                    },
                    thumb: None,
                });
            }
        });
        rt.frame(0.016);
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            chat_of(&rt).stream.acting.is_empty(),
            "com imagem anexada, nada"
        );
        rt.update(|s, _| {
            if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                c.composer.attached.clear();
                c.composer.reading = 1;
            }
        });
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            chat_of(&rt).stream.acting.is_empty(),
            "lendo uma imagem, nada"
        );
        rt.update(move |s, _| {
            if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                c.composer.reading = 0;
                c.stream.drafts.insert(
                    new,
                    crate::state::Answering {
                        field: rune::TextEdit::new("resposta pela metade"),
                        open: false,
                    },
                );
            }
        });
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            chat_of(&rt).stream.acting.is_empty(),
            "com um rascunho de resposta, nada"
        );
        assert!(!card(&rt, new).undone);
    }

    #[test]
    fn ctrl_z_does_nothing_to_cards_while_the_newest_note_is_organizing() {
        let (notes, _old, new) = replaced(false);
        let (mut rt, model) = with_model(&notes);
        focus_field(&mut rt);
        typ(&mut rt, "nota nova");
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "organizando", |rt| {
            !chat_of(rt).stream.started.is_empty()
        });
        assert!(
            rt.find(&format!("{}-cap", key("undo", new))).is_none(),
            "sem o atalho num cartão antigo"
        );
        press(&mut rt, Key::Command('z'), CTRL);
        std::thread::sleep(std::time::Duration::from_millis(100));
        rt.frame(0.016);
        assert!(!card(&rt, new).undone, "o cartão anterior ficou");
        model
            .send(crate::testing::Reply::Ok(reply(&[], &[], None)))
            .unwrap();
        settle(&mut rt, "organizada", |rt| {
            chat_of(rt).stream.cards[2].state == ibid_core::model::MessageState::Structured
        });
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            !chat_of(&rt).stream.acting.is_empty(),
            "organizada, Ctrl Z volta a desfazer"
        );
    }

    #[test]
    fn ctrl_z_with_typed_text_undoes_the_typing_and_never_the_card() {
        let (notes, _old, new) = replaced(false);
        let (mut rt, _model) = with_model(&notes);
        focus_field(&mut rt);
        typ(&mut rt, "abc");
        for _ in 0..3 {
            press(&mut rt, Key::Command('z'), CTRL);
        }
        assert_eq!(
            chat_of(&rt).composer.field.text,
            "",
            "Ctrl Z tirou o que se escreveu"
        );
        assert!(!card(&rt, new).undone);
        // O campo vazio ainda tem o histórico desta nota: o próximo Ctrl Z continua sendo dele.
        press(&mut rt, Key::Command('z'), CTRL);
        std::thread::sleep(std::time::Duration::from_millis(150));
        rt.frame(0.016);
        assert!(!card(&rt, new).undone, "o cartão ficou");
        assert!(
            chat_of(&rt).stream.acting.is_empty(),
            "nenhum pedido de desfazer"
        );
    }

    #[test]
    fn ctrl_z_with_an_empty_untouched_field_undoes_the_newest_card_and_ctrl_shift_z_redoes_it() {
        let (notes, _old, new) = replaced(false);
        let (mut rt, model) = with_model(&notes);
        focus_field(&mut rt);
        press(&mut rt, Key::Command('z'), CTRL);
        settle(&mut rt, "desfeita", |rt| card(rt, new).undone);
        press(
            &mut rt,
            Key::Command('z'),
            Mods {
                shift: true,
                ..CTRL
            },
        );
        settle(&mut rt, "refeita", |rt| !card(rt, new).undone);
        // Enviar limpa o campo e o histórico dele: o Ctrl Z seguinte volta a ser do cartão.
        typ(&mut rt, "nota nova");
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "guardada", |rt| {
            chat_of(rt).stream.cards.len() == 3
        });
        model
            .send(crate::testing::Reply::Ok(reply(&[], &[], None)))
            .unwrap();
        settle(&mut rt, "organizada sem itens", |rt| {
            chat_of(rt).stream.cards[2].state == ibid_core::model::MessageState::Structured
        });
        press(&mut rt, Key::Command('z'), CTRL);
        settle(&mut rt, "desfeita de novo", |rt| card(rt, new).undone);
    }

    #[test]
    fn the_ctrl_z_cap_shows_only_when_ctrl_z_would_act() {
        let (notes, _old, new) = replaced(false);
        let (mut rt, model) = with_model(&notes);
        assert!(
            rt.find(&format!("{}-cap", key("undo", new))).is_some(),
            "nada escrito: o atalho age"
        );
        focus_field(&mut rt);
        typ(&mut rt, "nota nova: revisar a migração");
        assert!(
            rt.find(&format!("{}-cap", key("undo", new))).is_none(),
            "escrevendo, o Ctrl Z é do campo"
        );
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "guardada", |rt| {
            chat_of(rt).stream.cards.len() == 3
        });
        model
            .send(crate::testing::Reply::Ok(reply(
                &[item("task", "Revisar a migração", &["notas"])],
                &[],
                None,
            )))
            .unwrap();
        settle(&mut rt, "organizada", |rt| {
            chat_of(rt).stream.cards[2].state == ibid_core::model::MessageState::Structured
        });
        let newest = chat_of(&rt).stream.cards[2].message.id;
        assert!(
            rt.find(&format!("{}-cap", key("undo", newest))).is_some(),
            "campo vazio de novo: o atalho volta, no cartão mais novo"
        );
    }
}
