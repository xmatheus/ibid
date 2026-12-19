//! `.item`: a linha de um item numa lista — o texto, no fim a data ou o prazo e quem, e embaixo
//! o que mais a pessoa precisa saber dele (o que substitui, a pergunta que espera, o aviso de
//! vencido; no que não vale mais, por quê).

use chrono::{FixedOffset, NaiveDate};
use ibid_core::card::CardLine;
use ibid_core::model::{Claim, ClaimKind};
use ibid_core::state::Standing;
use ibid_core::tags::{TagKind, tag_spans};
use rune::{El, Tx, col, row, text};

use crate::i18n::T;
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};
use crate::view::parts::{Tag, chip, link, tag};

/// Como a linha aparece.
pub(crate) struct RowLook {
    /// Escolhida pelo teclado ou pelo clique: o fundo de escolhida, nada mais.
    pub selected: bool,
    /// Não vale mais: o texto apagado e, embaixo, por quê.
    pub past: bool,
    /// A etiqueta de possivelmente vencido, já escrita.
    pub stale: Option<String>,
    pub today: NaiveDate,
    /// O fuso da pessoa: o dia de cada data.
    pub tz: FixedOffset,
    /// O pendente pode dizer que espera a resposta de uma pergunta (ela ainda está aberta, até
    /// onde a janela sabe).
    pub asks: bool,
}

impl RowLook {
    fn day(&self, c: &Claim) -> NaiveDate {
        c.created_at.with_timezone(&self.tz).date_naive()
    }
}

/// O começo de um texto, numa linha só, com reticências depois de `max` letras.
/// `text` sem as marcações de projeto do fim (`… #site`): a nota escrita na página leva a dele
/// no fim, e a linha da página já diz de que projeto é.
pub(crate) fn without_trailing_projects(text: &str) -> &str {
    let mut end = text.trim_end();
    while let Some((r, _)) = tag_spans(end)
        .into_iter()
        .rfind(|(r, k)| *k == TagKind::Project && r.end == end.len())
    {
        end = end[..r.start].trim_end();
    }
    if end.is_empty() { text } else { end }
}

pub(crate) fn start_of(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    let cut: String = line.chars().take(max).collect();
    format!("{}…", cut.trim_end())
}

/// O texto com as issues e PRs citados (`#44`, `dono/repo#41`) como chips.
fn with_chips(t: &Theme, body: &str) -> El {
    let pills: Vec<_> = tag_spans(body)
        .into_iter()
        .filter(|(_, k)| matches!(k, TagKind::Item | TagKind::BareItem))
        .map(|(r, _)| (r, chip(t)))
        .collect();
    text(body.to_owned()).pills(pills)
}

/// A linha do item `line`, de chave `key`; as partes têm a chave `{key}-<parte>`.
pub(crate) fn item_row(t: &Theme, tr: &T, key: &str, line: &CardLine, look: RowLook) -> El {
    let part = |p: &str| format!("{key}-{p}");
    let c = &line.claim;
    let undone = look.past && line.standing == Standing::Retracted;
    let mut words = with_chips(t, &c.text)
        .key(part("text"))
        .font(type_::BODY)
        .color(if look.past { t.text_muted } else { t.text })
        .wrap_anywhere()
        .grow(1.0)
        .min_w(0.0);
    if undone {
        words = words.strike(0, c.text.len(), Some(t.border_hover));
    }
    // Tarefa: o prazo e quem, ou que ninguém foi marcado; as outras, o dia.
    let meta = if c.kind == ClaimKind::Task {
        let mut parts: Vec<String> = c.due.map(|d| tr.due(d, look.today)).into_iter().collect();
        parts.extend(line.people.iter().cloned());
        if parts.is_empty() {
            tr.no_one().to_owned()
        } else {
            parts.join(tr.meta_sep())
        }
    } else if look.day(c) == look.today {
        tr.today_lc().to_owned()
    } else {
        tr.date(look.day(c), look.today)
    };
    let head = row().items_start().gap(space::S8).child(words).child(
        text(meta)
            .key(part("meta"))
            .font(type_::ITEM_META)
            .color(t.text_muted)
            .max_w_frac(size::ITEM_META)
            .truncate(),
    );
    let mut item = col()
        .key(key)
        .min_h(size::ROW)
        .py(space::S4)
        .px(space::S8)
        .mx(-space::S8)
        .radius(radius::MD)
        .child(head);
    item = if look.selected {
        item.fill(t.tint_selected)
    } else {
        item.hover_fill(t.tint_hover)
    };
    let sub = |p: &str| {
        row()
            .key(part(p))
            .mt(space::S4)
            .flex_wrap()
            .items_center()
            .gap(space::S8)
    };
    let small = |p: &str, s: String| {
        text(s)
            .key(part(p))
            .font(type_::SMALL)
            .color(t.text_muted)
            .min_w(0.0)
            .wrap()
    };
    if look.past {
        // O dia em que deixou de valer (a relação ou a retratação gravada).
        let day = line
            .ended_at
            .map_or(look.today, |at| at.with_timezone(&look.tz).date_naive());
        let why = match line.standing {
            Standing::SupersededBy(_) => Some((
                Tag::Neutral,
                tr.superseded_on(line.claim.kind, day, look.today),
                // Movido: o que está no lugar é ele mesmo, em outro projeto.
                line.replaced_by
                    .as_ref()
                    .filter(|_| !ibid_core::item_page::moved_away(line))
                    .map(|by| tr.replaced_by(&by.text)),
            )),
            Standing::ConcludedBy(_) => Some((
                Tag::Success,
                tr.concluded_on(day, look.today),
                if line.completed_by_hand() {
                    Some(tr.completed_by_you().to_owned())
                } else {
                    line.concluded_by
                        .as_ref()
                        .map(|by| tr.replaced_by(&by.text))
                },
            )),
            Standing::Retracted => Some((
                Tag::Neutral,
                tr.undone_on(line.claim.kind, day, look.today),
                None,
            )),
            Standing::Current | Standing::Pending(_) => None,
        };
        if let Some((kind, label, by)) = why {
            item = item.child(
                sub("past")
                    .child(tag(t, kind, &part("tag"), label))
                    .children(by.map(|b| small("why", b))),
            );
        }
        return item;
    }
    // Pendente, ainda não substituiu nada: a linha diz só que espera a resposta.
    let replaces = match line.standing {
        Standing::Pending(_) => &[][..],
        _ => line.replaces.as_slice(),
    };
    match replaces {
        [] => {}
        [old] => {
            let date = tr.date(look.day(old), look.today);
            item = item.child(
                sub("sub-replaces").child(small("replaces", tr.replaces_from(&old.text, &date))),
            );
        }
        many => {
            let dated: Vec<_> = many.iter().map(|c| (c.kind, look.day(c))).collect();
            item = item.child(
                sub("sub-replaces").child(small("replaces", tr.replaces(&dated, look.today))),
            );
        }
    }
    if let Standing::Pending(_) = line.standing {
        let mut s = sub("sub-pending").child(tag(
            t,
            Tag::Neutral,
            &part("pending"),
            tr.pending_tag().into(),
        ));
        if look.asks {
            let msg = c.message;
            s = s
                .child(small("pending-why", tr.pending_why().into()))
                .child(
                    link(t, &part("answer"), tr.answer_in_chat().into(), false).on_press(
                        move |s: &mut State, tx: &mut Tx| {
                            crate::nav::go(s, tx, crate::nav::Dest::ChatAt(msg));
                        },
                    ),
                );
        }
        item = item.child(s);
    }
    if let Some(stale) = look.stale {
        item = item.child(sub("sub-stale").child(tag(t, Tag::Warn, &part("stale"), stale)));
    }
    item
}
