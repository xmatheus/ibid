//! «Novo projeto» (board `novo-projeto/01`): `.dialog.is-wide` over the scrim, with the title, the
//! control for the two ways, the body of the chosen way and the foot with «Cancelar» and the
//! primary. «Vincular repositórios» is the same dialog, only with the list.

mod by_hand;
mod repos;

use rune::{El, Tx, col, el, icon, row, text};

use super::button::{Button, Kind, Size};
use super::parts::{scrim, strong};
use crate::i18n::T;
use crate::icons;
use crate::screens::new_project::{self, NewProject, Purpose, WAYS, Way, close, create, switch};
use crate::state::State;
use crate::theme::{Theme, radius, shadow, size, space, type_};

pub(crate) fn view(s: &State, n: &NewProject, t: &Theme, tr: &T) -> El {
    let title = match n.purpose {
        Purpose::Create => tr.new_project(),
        Purpose::Link { .. } => tr.link_title(),
    };
    let mut panel = col()
        .key("np-dialog")
        .role("dialog")
        .label(title)
        .modal_tx(false, |s: &mut State, tx: &mut Tx| close(s, tx))
        // A click on a list row does not take focus away from the filter.
        .preserve_focus_on_press(true)
        .w(size::CONTENT)
        .max_w_frac(1.0)
        .h(match n.purpose {
            Purpose::Create => size::NP_DIALOG,
            Purpose::Link { .. } => size::NP_LINK_DIALOG,
        })
        .max_h_frac(1.0)
        .min_h(0.0)
        .padding(space::S24)
        .fill(t.surface)
        .radius(radius::LG)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::STRONG_Y, shadow::STRONG_BLUR, t.shadow_strong)
        .child(
            text(title)
                .key("np-title")
                .role("heading")
                .font(strong(type_::BODY))
                .color(t.text),
        );
    let body = match n.way {
        Way::ByHand => by_hand::view(s, n, t, tr),
        Way::FromRepos => repos::view(s, n, t, tr),
    };
    // `.dialog h2` (8 below); `.dialog .seg` (16 above, 24 below).
    panel = match n.purpose {
        Purpose::Create => panel
            .child(ways(n, t, tr))
            .child(body.mt(space::S24).grow(1.0)),
        Purpose::Link { .. } => panel.child(body.mt(space::S8).grow(1.0)),
    };
    panel = panel.child(foot(n, t, tr));
    scrim(t, "np-scrim", None, panel)
}

/// `.seg`: the two ways, a single Tab stop; ← → switch.
fn ways(n: &NewProject, t: &Theme, tr: &T) -> El {
    let busy = n.creating.is_some();
    let opt = |key: &str, label: &'static str, ic: &'static rune::Icon, way: Way| {
        let on = n.way == way;
        let ink = if on { t.text } else { t.text_muted };
        let o = row()
            .key(key)
            .role("tab")
            .label(label)
            .a11y_selected(on)
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .px(space::S8)
            .gap(space::S8)
            .center()
            .radius(radius::SM)
            .child(icon(ic, size::ICON).color(t.text_muted))
            .child(
                text(label)
                    .font(type_::SMALL)
                    .color(ink)
                    .min_w(0.0)
                    .truncate(),
            );
        let o = if on {
            o.fill(t.surface).border(size::STROKE, t.border)
        } else if busy {
            o
        } else {
            o.hover_fill(t.tint_hover)
        };
        if busy {
            o
        } else {
            o.on_press(move |s: &mut State, tx: &mut Tx| switch(s, tx, way))
        }
    };
    row()
        .key(WAYS)
        .role("tablist")
        .label(tr.new_project())
        .focusable(!busy)
        .focus_ring(size::FOCUS_RING, 0.0, t.focus)
        .h(size::SEG)
        .mt(space::S16)
        .padding(space::S4)
        .gap(space::S4)
        .fill(t.fill_1)
        .radius(radius::MD)
        .child(opt(
            "np-way-hand",
            tr.way_by_hand(),
            &icons::FOLDER,
            Way::ByHand,
        ))
        .child(opt(
            "np-way-repos",
            tr.way_repos(),
            &icons::BOOK,
            Way::FromRepos,
        ))
}

/// `.actions`: how many are chosen (in the list), «Cancelar» and the primary. While creating, the
/// primary spins and «Cancelar» waits: closing is refused.
fn foot(n: &NewProject, t: &Theme, tr: &T) -> El {
    let busy = n.creating.is_some();
    let (link, unlink) = n.changes();
    // Retry only when one that failed is still waiting (the one with a taken name does not wait).
    let pending = n
        .not_made
        .iter()
        .any(|(r, _)| n.marked.contains(r) || unlink.contains(r));
    let again = n.broke || pending || n.name_error.as_ref().is_some_and(store);
    let marked = n.marked.len();
    let (label, cap, can): (String, &'static str, bool) = match (&n.purpose, n.way) {
        (Purpose::Create, Way::ByHand) => (
            if again {
                tr.try_again().into()
            } else {
                tr.create_one_project().into()
            },
            tr.enter(),
            n.can_create_by_hand(),
        ),
        (Purpose::Link { .. }, _) => {
            let (l, u) = (link.len(), unlink.len());
            let label = match (l, u) {
                _ if again && l + u > 0 => tr.try_again().into(),
                (0, 0) => tr.link_title().into(),
                (l, 0) => tr.link_n(l),
                (0, u) => tr.unlink_n(u),
                (l, u) => tr.link_and_unlink(l, u),
            };
            (label, tr.ctrl_enter(), l + u > 0)
        }
        (Purpose::Create, Way::FromRepos) => {
            let label = match marked {
                _ if again && marked > 0 => tr.try_again().into(),
                0 => tr.create_projects().into(),
                m => tr.create_n(m),
            };
            (label, tr.ctrl_enter(), marked > 0)
        }
    };
    let mut primary = Button::new("np-create", &label)
        .kind(Kind::Primary)
        .size(Size::Md);
    if can || busy {
        primary = primary.cap(cap);
    }
    let primary = primary
        .loading(busy)
        .disabled(!busy && !can)
        .on_press(create)
        .el(t);
    let listed = n.way == Way::FromRepos && matches!(n.repos, Some(new_project::Repos::Listed(_)));
    // When linking, the foot counts the changes (nothing, with no change); when creating, the
    // chosen.
    let count = match n.purpose {
        Purpose::Link { .. } if link.is_empty() && unlink.is_empty() => None,
        Purpose::Link { .. } => Some(tr.changes_n(link.len(), unlink.len())),
        Purpose::Create => Some(tr.chosen(marked)),
    };
    let chosen = count.filter(|_| listed).map(|c| {
        text(c)
            .key("np-chosen")
            .font(type_::SMALL)
            .color(t.text_muted)
            .min_w(0.0)
            .truncate()
    });
    row()
        .key("np-foot")
        .w_full()
        .mt(space::S24)
        .gap(space::S8)
        .items_center()
        .children(chosen)
        .child(el().grow(1.0))
        .child(
            Button::new("np-cancel", tr.cancel())
                .size(Size::Md)
                .disabled(busy)
                .on_press(|s: &mut State, tx: &mut Tx| close(s, tx))
                .el(t),
        )
        .child(primary)
}

/// The database did not answer on create: the primary tries again.
fn store(e: &ibid_core::usecases::NameError) -> bool {
    matches!(e, ibid_core::usecases::NameError::Store(_))
}
