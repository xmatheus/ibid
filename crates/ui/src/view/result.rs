//! O que o modelo fez com a mensagem: o cartão aberto (`.result`) ou a linha compacta
//! (`.result.compact`) das mensagens antigas.

use chrono::NaiveDate;
use ibid_core::card::{Card, CardLine};
use ibid_core::model::{Author, Claim, INBOX_NAME};
use ibid_core::state::Standing;
use rune::{El, Tx, col, el, row, text};

use super::message::with_chat;
use super::parts::{Tag, chip, link, strong, tag};
use crate::i18n::{T, kind_name};
use crate::state::{Chat, State};
use crate::theme::{Theme, radius, size, space, type_};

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
            tz: chat.tz,
            today: chat.now.with_timezone(&chat.tz).date_naive(),
        }
    }
    fn day(&self, c: &Claim) -> NaiveDate {
        c.created_at.with_timezone(&self.tz).date_naive()
    }
}

/// O cartão aberto: cada item com seu tipo, onde ficou e o que trocou; no pé, quem organizou.
pub(crate) fn card(chat: &Chat, card: &Card, t: &Theme, tr: &T) -> El {
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    let days = Days::of(chat);
    let all = chat.all_items.contains(&id) || card.lines.len() <= FIRST_ITEMS;
    let shown = if all { card.lines.len() } else { FIRST_ITEMS };
    let mut result = col()
        .key(k("result"))
        .mt(space::S8)
        .border(size::STROKE, t.border)
        .radius(radius::LG)
        .clip_rounded(radius::LG);
    for (i, line) in card.lines.iter().take(shown).enumerate() {
        result = result.child(claim(t, tr, &days, &k, i, line));
    }
    // Organizada nesta sessão: quanto o modelo levou ("Sonnet via Claude Code · 4 s").
    let via = card.lines.iter().find_map(|l| match &l.claim.author {
        Author::Model { provider, model } => Some(match chat.took.get(&id) {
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
    if !card.lines.is_empty() {
        foot = foot.border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider);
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
            link(t, &k("more"), tr.show_more(card.lines.len() - FIRST_ITEMS)).on_press(
                move |s: &mut State| {
                    with_chat(s, |c| c.all_items.insert(id));
                },
            ),
        );
    }
    result.child(foot)
}

/// `.result .claim`: a cabeça (tipo e onde) e o texto, ou a troca `−antigo` / `+novo`.
fn claim(
    t: &Theme,
    tr: &T,
    days: &Days,
    k: &dyn Fn(&str) -> String,
    i: usize,
    line: &CardLine,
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
    let date_of = |c: &Option<Claim>| c.as_ref().map(|c| days.day(c)).unwrap_or(days.today);
    let state = match line.standing {
        Standing::SupersededBy(_) => Some(tr.superseded_on(date_of(&line.replaced_by), days.today)),
        Standing::ConcludedBy(_) => Some(tr.concluded_on(date_of(&line.concluded_by), days.today)),
        // O core tira do cartão os itens desfeitos: `Retracted` não chega aqui.
        Standing::Current | Standing::Pending(_) | Standing::Retracted => None,
    };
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
    let mut item = col()
        .key(part("claim"))
        .py(space::S8)
        .px(space::S16)
        .child(head);
    if i > 0 {
        item = item.border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider);
    }
    if line.replaces.is_empty() {
        item.child(
            text(line.claim.text.clone())
                .key(part("what"))
                .font(type_::SMALL)
                .color(if quiet { t.text_muted } else { t.text })
                .wrap()
                .mt(space::S4),
        )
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
        diff = diff.child(diff_row(
            part("add"),
            tr.added_sign(),
            &line.claim.text,
            t.added_bg,
            t.added_text,
            false,
        ));
        item.child(diff)
    }
}

/// `.result.compact`: uma linha que diz o que aconteceu e onde, e "abrir".
pub(crate) fn compact(chat: &Chat, card: &Card, t: &Theme, tr: &T) -> El {
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    let days = Days::of(chat);
    let what = match card.lines.as_slice() {
        _ if card.undone => tr.undone().to_owned(),
        [] => tr.saved_no_items().to_owned(),
        [one] => match one.concludes.first() {
            Some(done) => tr.concluded(done.kind),
            None => tr.saved_as(one.claim.kind),
        },
        many => tr.saved_items(many.len()),
    };
    let mut names: Vec<&str> = Vec::new();
    for p in card.lines.iter().flat_map(|l| &l.projects) {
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
    let replaced = card.lines.iter().find_map(|l| match l.standing {
        Standing::SupersededBy(_) => l.replaced_by.as_ref(),
        _ => None,
    });
    if let Some(new) = replaced {
        let (msg, when) = (new.message, tr.superseded_on(days.day(new), days.today));
        // Board 07: a substituída leva à nova, aberta e à vista.
        return line
            .child(tag(t, Tag::Neutral, &k("superseded"), when))
            .child(link(t, &k("open"), tr.open_new().into()).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    with_chat(s, |c| c.expanded.insert(msg));
                    tx.scroll_into_view(format!("msg-{}", msg.0));
                },
            ));
    }
    if !card.lines.is_empty() {
        line = line.child(link(t, &k("open"), tr.open_result().into()).on_press(
            move |s: &mut State| {
                with_chat(s, |c| c.expanded.insert(id));
            },
        ));
    }
    line
}
