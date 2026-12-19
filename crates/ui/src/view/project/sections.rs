//! As seções por tipo (`.group`): o título, quantos itens a seção lista e os links do que não
//! vale mais; as primeiras linhas, «Mostrar mais» / «Mostrar menos» e, aberto, «Não valem mais».

use ibid_core::project_page::{ProjectPage, SECTION_FIRST, Section};
use ibid_core::state::Standing;
use rune::{El, Tx, col, el, row, text};

use super::row::{RowLook, item_row};
use crate::i18n::T;
use crate::screens::project::{ProjectScreen, RowKey, enter, listed, more_step, past};
use crate::state::{Screen, State};
use crate::theme::{Theme, size, space, type_};
use crate::view::parts::{link, outside_tab, strong};

/// Um controle dentro da lista da página que não é uma linha: uma parada do Tab só dele, fora
/// das setas.
pub(super) fn aside(e: El) -> El {
    e.focus_group_item(false)
}

/// Muda a página aberta (o que a pessoa abriu nela).
pub(super) fn with_page(s: &mut State, f: impl FnOnce(&mut ProjectScreen)) {
    if let Screen::Project(p) = &mut s.screen {
        f(p);
    }
}

/// Uma linha da página: um item da lista (as setas andam por elas), escolhida pelo clique ou
/// pelo foco; Enter e o clique fazem o que `enter` diz.
pub(super) fn focusable(e: El, at: RowKey, label: String) -> El {
    let (on_press, on_focus) = (at.clone(), at);
    e.role("listitem")
        .label(label)
        .focusable(true)
        // O fundo de escolhida já diz onde o foco está.
        .no_focus_ring()
        .on_press(move |s: &mut State, tx: &mut Tx| enter(s, tx, on_press.clone(), false))
        .on_focus_change(move |s: &mut State, on: bool, _: &mut Tx| {
            if on {
                with_page(s, |p| p.selected = Some(on_focus.clone()));
            }
        })
}

/// `.group-head`: o título em 13 forte, o número em mono (sem número, nada) e, no fim, os links.
pub(super) fn head(t: &Theme, key: &str, title: &str, count: Option<usize>, end: Vec<El>) -> El {
    row()
        .key(key)
        .items_center()
        .gap(space::S8)
        .pb(space::S4)
        .mb(space::S4)
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider)
        .child(
            text(title.to_owned())
                .key(format!("{key}-title"))
                .font(strong(type_::SMALL))
                .color(t.text),
        )
        .children(count.map(|n| {
            text(n.to_string())
                .key(format!("{key}-count"))
                .font(type_::COUNT)
                .color(t.text_muted)
        }))
        .child(el().grow(1.0))
        .children(end)
}

/// Aperta um link que some no lugar de outro (`to`): se o foco estava nele (o teclado), passa
/// para o que fica no lugar, e o Tab segue de onde estava.
fn swap_focus(tx: &mut Tx, from: &str, to: String) {
    if tx.focused() == Some(from) {
        tx.focus(to, true);
    }
}

/// A linha de um item da página, com o fundo de escolhida e o aviso de vencido.
pub(super) fn page_row(
    s: &State,
    p: &ProjectScreen,
    page: &ProjectPage,
    line: &ibid_core::card::CardLine,
    past: bool,
    t: &Theme,
    tr: &T,
) -> El {
    let at = RowKey::Item(line.claim.id);
    let key = at.key();
    let tz = s.chat.shell.tz;
    let stale = page
        .stale
        .iter()
        .find(|(id, _)| *id == line.claim.id)
        .map(|(_, item)| tr.stale_item(item, page.repos.len() > 1));
    // A pergunta respondida (o cartão no chat sem pergunta aberta): o pendente não diz que a espera.
    let asks = s
        .chat
        .stream
        .cards
        .iter()
        .find(|c| c.message.id == line.claim.message)
        .is_none_or(|c| c.question.is_some());
    let look = RowLook {
        selected: p.selected.as_ref() == Some(&at),
        past: past && line.standing != Standing::Current,
        stale: stale.filter(|_| !past),
        today: s.chat.shell.now.with_timezone(&tz).date_naive(),
        tz,
        asks,
    };
    let label = line.claim.text.clone();
    focusable(item_row(t, tr, &key, line, look), at, label)
}

/// A seção `sec`, se ela tem alguma linha em alguma lista.
pub(super) fn section(
    s: &State,
    p: &ProjectScreen,
    page: &ProjectPage,
    sec: &Section,
    t: &Theme,
    tr: &T,
    active: Option<&RowKey>,
) -> Option<El> {
    let kind = sec.kind;
    let rows = listed(sec);
    let gone = sec.replaced.len() + sec.concluded.len() + sec.undone.len();
    if rows.is_empty() && gone == 0 {
        return None;
    }
    let k = |part: &str| format!("section-{}-{part}", kind_key(kind));
    let open = p.past_open.contains(&kind);
    // Abre ou fecha o que não vale mais; o foco do link apertado passa para o que fica no
    // lugar dele: «Esconder», ou, fechando, o primeiro link da seção.
    let first_link = [
        ("replaced", sec.replaced.len()),
        ("completed", sec.concluded.len()),
        ("undone", sec.undone.len()),
    ]
    .into_iter()
    .find(|(_, n)| *n > 0)
    .map_or_else(|| k("hide"), |(part, _)| k(part));
    let toggle = move |from: String| {
        let (hide, first) = (k("hide"), first_link.clone());
        move |s: &mut State, tx: &mut Tx| {
            let mut opened = false;
            with_page(s, |p| {
                if !p.past_open.remove(&kind) {
                    p.past_open.insert(kind);
                    opened = true;
                }
            });
            let to = if opened { hide.clone() } else { first.clone() };
            swap_focus(tx, &from, to);
        }
    };
    let mut end = Vec::new();
    if open {
        end.push(aside(
            link(t, &k("hide"), tr.hide_past().into(), false).on_press(toggle(k("hide"))),
        ));
    } else {
        for (part, n, label) in [
            (
                "replaced",
                sec.replaced.len(),
                tr.replaced_n(sec.replaced.len(), kind),
            ),
            (
                "completed",
                sec.concluded.len(),
                tr.completed_n(sec.concluded.len()),
            ),
            (
                "undone",
                sec.undone.len(),
                tr.undone_n(sec.undone.len(), kind),
            ),
        ] {
            if n > 0 {
                end.push(aside(
                    link(t, &k(part), label, false).on_press(toggle(k(part))),
                ));
            }
        }
    }
    let mut group = col()
        .key(format!("section-{}", kind_key(kind)))
        .mt(space::S24)
        .child(head(
            t,
            &k("head"),
            tr.section_title(kind),
            Some(rows.len()),
            end,
        ));
    let shown = p.visible(kind, rows.len());
    let row_of = |line: &ibid_core::card::CardLine, past: bool| {
        let off = active != Some(&RowKey::Item(line.claim.id));
        outside_tab(off, || page_row(s, p, page, line, past, t, tr))
    };
    group = group.children(rows[..shown].iter().map(|l| row_of(l, false)));
    let hidden = rows.len() - shown;
    let (more_key, less_key) = (k("more"), k("less"));
    let more = if hidden > 0 {
        let add = more_step(hidden);
        // Mostrando o resto, «Mostrar mais» vira «Mostrar menos»: o foco vai junto.
        let to = if add == hidden {
            less_key
        } else {
            more_key.clone()
        };
        Some(aside(
            link(t, &more_key, tr.show_more_of(add, kind), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    with_page(s, |p| *p.shown.entry(kind).or_default() += add);
                    swap_focus(tx, &more_key, to.clone());
                },
            ),
        ))
    } else if rows.len() > SECTION_FIRST {
        Some(aside(
            link(t, &less_key, tr.show_less().into(), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    with_page(s, |p| {
                        p.shown.remove(&kind);
                    });
                    swap_focus(tx, &less_key, more_key.clone());
                },
            ),
        ))
    } else {
        None
    };
    if let Some(m) = more {
        group = group.child(row().min_h(size::ROW).items_center().child(m));
    }
    if open && gone > 0 {
        group = group
            .child(
                text(tr.past_head())
                    .key(k("past"))
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .mt(space::S16)
                    .mb(space::S4),
            )
            .children(past(sec).map(|l| row_of(l, true)));
    }
    Some(group)
}

/// O tipo na chave das peças da seção.
fn kind_key(k: ibid_core::model::ClaimKind) -> &'static str {
    use ibid_core::model::ClaimKind::*;
    match k {
        Decision => "decision",
        Task => "task",
        Question => "question",
        Fact => "fact",
        Idea => "idea",
    }
}
