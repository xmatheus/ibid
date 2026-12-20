//! The menu of an issue or PR row: mention it in a note, open it on GitHub, copy its link. Only
//! reads: nothing here writes to GitHub.

use ibid_core::host::{HostItem, ItemRef};
use ibid_core::project_page::ProjectPage;
use rune::{Align, El, Side, Tx, col, icon, row, text};

use crate::i18n::T;
use crate::icons;
use crate::screens::project::RowKey;
use crate::state::{Screen, State};
use crate::theme::{Theme, radius, shadow, size, space, type_};

/// The item `at` of the page, open or closed this week.
pub(crate) fn find<'a>(page: &'a ProjectPage, at: &ItemRef) -> Option<&'a HostItem> {
    page.host_items
        .iter()
        .map(|h| &h.item)
        .chain(&page.recently_closed)
        .find(|i| &i.at == at)
}

fn close(s: &mut State) {
    if let Screen::Project(p) = &mut s.screen {
        p.host_menu = None;
    }
}

/// A menu row (`.popup .opt`), as in the model menu.
fn opt(t: &Theme, key: &str, label: &str, ic: &'static rune::Icon, shown: &str) -> El {
    row()
        .key(key)
        .role("menuitem")
        .label(label.to_owned())
        .h(size::ROW)
        .px(space::S8)
        .radius(radius::MD)
        .gap(space::S8)
        .items_center()
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, 0.0, t.focus)
        .hover_fill(t.tint_hover)
        .press_fill(t.tint_pressed)
        .child(icon(ic, size::ICON).color(t.text_muted))
        .child(
            text(shown.to_owned())
                .font(type_::SMALL)
                .color(t.text)
                .grow(1.0),
        )
}

/// The menu open under the row of `item`: Enter mentions it; ↑ ↓ walk; Esc or a click outside
/// close it and the focus returns to the row.
pub(super) fn menu(
    s: &State,
    item: &HostItem,
    cites_open: bool,
    citing: usize,
    t: &Theme,
    tr: &T,
) -> El {
    let at = item.at.clone();
    let row_key = RowKey::Host(at.clone()).key();
    let url = item.url.clone();
    let copied = s.copied.as_ref().filter(|c| c.key == "issue-menu-copy");
    let mut list = col().key("issue-menu-list").focus_group();
    let a = at.clone();
    list = list.child(
        opt(
            t,
            "issue-menu-cite",
            tr.issue_menu_cite(),
            &icons::LINES,
            tr.issue_menu_cite(),
        )
        .autofocus()
        .on_press(move |s: &mut State, tx: &mut Tx| {
            close(s);
            crate::view::popup::cite(&mut s.chat, &a);
            tx.focus("field", false);
        }),
    );
    // Without an address (a cache row that never had one) there is nothing to open or copy.
    let u = url.clone();
    let open = opt(
        t,
        "issue-menu-open",
        tr.issue_menu_open(),
        &icons::ARROW,
        tr.issue_menu_open(),
    );
    list = list.child(if url.is_empty() {
        open.disabled(true)
    } else {
        open.on_press(move |s: &mut State| {
            (s.open_url)(&u);
            close(s);
        })
    });
    let shown = match copied.map(|c| c.ok) {
        Some(true) => tr.copied(),
        Some(false) => tr.not_copied(),
        None => tr.issue_menu_copy(),
    };
    let copy = opt(
        t,
        "issue-menu-copy",
        tr.issue_menu_copy(),
        &icons::COPY,
        shown,
    );
    list = list.child(if url.is_empty() {
        copy.disabled(true)
    } else {
        copy.on_press(move |s: &mut State, tx: &mut Tx| {
            crate::clip::copy(s, tx, "issue-menu-copy", &url)
        })
    });
    if citing > 0 {
        let label = if cites_open {
            tr.issue_menu_cites_hide()
        } else {
            tr.issue_menu_cites_show()
        };
        list = list.child(
            opt(t, "issue-menu-cites", label, &icons::CHEVRON_DOWN, label).on_press(
                move |s: &mut State| {
                    if let Screen::Project(p) = &mut s.screen {
                        p.host_menu = None;
                        p.host_open = if cites_open { None } else { Some(at.clone()) };
                    }
                },
            ),
        );
    }
    col()
        .key("issue-menu")
        .role("menu")
        .label(tr.host_row_name(item))
        .w(size::POPUP)
        .anchored(row_key.clone(), Side::Bottom, Align::End, space::S4)
        .modal_tx(true, |s: &mut State, _: &mut Tx| close(s))
        .focus_return(row_key)
        .padding(space::S4)
        .fill(t.surface)
        .radius(radius::LG)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::Y, shadow::BLUR, t.shadow)
        .child(list)
}
