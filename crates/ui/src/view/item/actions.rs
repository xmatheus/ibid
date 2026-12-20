//! `.panel .actions`: one bordered button per action the core offers, in its order, with no
//! primary button; and, above them, why the last action did not work.

use ibid_core::ids::ClaimId;
use ibid_core::item_page::{
    ItemAction, ItemPage, Step, copied_away, edited_away, edited_from, moved_away, moved_from,
};
use ibid_core::model::INBOX_NAME;
use ibid_core::state::Standing;
use ibid_core::usecases::{ItemError, MoveError};
use rune::{El, Tx, row, text};

use super::{internal, small};
use crate::i18n::T;
use crate::screens::item::{self, ItemPanel, action_key};
use crate::state::{SendError, State};
use crate::theme::{Theme, size, space, type_};
use crate::view::parts::{Button, error_row, link};
use crate::worker::JobError;

/// The panel's item is one end of a move: «Desfazer» on the copy and «Desfazer a troca»
/// on the original undo the move.
pub(super) fn of_a_move(page: &ItemPage, a: ItemAction) -> bool {
    match a {
        ItemAction::Undo => moved_from(&page.line).is_some(),
        ItemAction::Unreplace => moved_away(&page.line),
        _ => false,
    }
}

/// The panel's item is one end of an edit: «Desfazer» on the copy and «Desfazer a troca» on the
/// original undo the edit.
fn of_an_edit(page: &ItemPage, a: ItemAction) -> bool {
    match a {
        ItemAction::Undo => edited_from(&page.line).is_some(),
        ItemAction::Unreplace => edited_away(&page.line),
        _ => false,
    }
}

fn label(tr: &T, page: &ItemPage, a: ItemAction) -> &'static str {
    if of_a_move(page, a) {
        return tr.undo_move();
    }
    if of_an_edit(page, a) {
        return tr.undo_edit();
    }
    match a {
        ItemAction::Complete => tr.act_complete(),
        ItemAction::Move => tr.move_item(),
        ItemAction::Edit => tr.edit_item(),
        ItemAction::Undo => tr.delete_item(),
        ItemAction::Unreplace => tr.act_unreplace(),
        ItemAction::Reopen => tr.act_reopen(),
        ItemAction::Redo => tr.restore(),
    }
}

/// The label of an action that did not work.
fn not_done(tr: &T, a: ItemAction) -> &'static str {
    match a {
        ItemAction::Complete => tr.not_completed(),
        ItemAction::Move => tr.not_moved(),
        ItemAction::Edit => tr.edit_not_saved(),
        ItemAction::Redo => tr.item_not_restored(),
        ItemAction::Undo => tr.item_not_deleted(),
        ItemAction::Unreplace | ItemAction::Reopen => tr.undo_not_done(),
    }
}

/// Whether item `by` concluded (`Some(true)`) or replaced (`Some(false)`) the panel's item,
/// when the panel knows. The copy of a move or an edit does not count: it is the item itself.
fn concluded(page: &ItemPage, by: ClaimId) -> Option<bool> {
    let line = &page.line;
    let is_copy =
        |c: &ibid_core::model::Claim| copied_away(line) && line.replaced_by.as_ref() == Some(c);
    if line.concluded_by.as_ref().is_some_and(|c| c.id == by) {
        return Some(true);
    }
    if line
        .replaced_by
        .as_ref()
        .is_some_and(|c| c.id == by && !is_copy(c))
    {
        return Some(false);
    }
    page.steps.iter().find_map(|st| match &st.what {
        Step::Completed { by: Some(c) } if c.id == by => Some(true),
        Step::ReplacedBy(c) if c.id == by && !is_copy(c) => Some(false),
        _ => None,
    })
}

/// Why action `a` did not work, in one sentence.
fn why(_s: &State, p: &ItemPanel, a: ItemAction, e: &JobError, tr: &T) -> String {
    let page = p.page.as_ref();
    match e {
        JobError::Item(ItemError::Store(_)) if a == ItemAction::Complete => {
            tr.store_item_open().into()
        }
        JobError::Item(ItemError::Store(_)) => tr.store_item_same().into(),
        // The «Desfazer» sentences of the chat.
        JobError::Item(ItemError::Blocked { by }) => {
            let c = page.and_then(|pg| concluded(pg, *by));
            let kind = page.map(|pg| pg.line.claim.kind);
            match (a, c, kind) {
                (ItemAction::Redo, Some(c), _) => tr.redo_blocked(c).into(),
                (_, Some(c), Some(k)) => tr.undo_blocked(k, c),
                _ => tr.undo_blocked_any().into(),
            }
        }
        JobError::Item(ItemError::AwaitingAnswer) => tr.undo_awaits_answer().into(),
        JobError::Item(_) => tr.item_changed_panel().into(),
        JobError::Move(MoveError::Store(_)) => {
            let name = page
                .and_then(|pg| pg.line.projects.first().cloned())
                .unwrap_or_default();
            let name = if name == INBOX_NAME {
                tr.inbox()
            } else {
                &name
            };
            tr.still_in(name)
        }
        JobError::Move(_) => tr.item_changed().into(),
        JobError::Project(n) => {
            let (_, why) = crate::view::composer::error_parts(tr, &SendError::Project(n.clone()));
            why.into()
        }
        e => internal(tr, e),
    }
}

/// What the screen reader hears when the action does not work: the label and the why.
pub(crate) fn said_failed(s: &State, a: ItemAction, e: &JobError) -> String {
    let tr = T(s.lang);
    let why = s
        .panel
        .as_ref()
        .map_or_else(String::new, |p| why(s, p, a, e, &tr));
    format!("{}: {why}", not_done(&tr, a))
}

/// The foot: the error line of the last action, if any, and the buttons. No action and no error,
/// nothing.
pub(super) fn foot(s: &State, p: &ItemPanel, page: &ItemPage, t: &Theme, tr: &T) -> Option<El> {
    let completing =
        item::completion_window(s) && matches!(page.line.standing, Standing::ConcludedBy(_));
    let offered: Vec<ItemAction> = if completing {
        vec![ItemAction::Reopen]
    } else {
        page.actions.clone()
    };
    // While the text is being edited, only the field's own buttons.
    if offered.is_empty() || p.editing.is_some() {
        return None;
    }
    let picker_open = s
        .picker
        .as_ref()
        .is_some_and(|pk| pk.anchor == action_key(ItemAction::Move));
    let mut buttons = row()
        .key("item-actions")
        .flex_wrap()
        .items_center()
        .gap(space::S8);
    for a in offered {
        let key = action_key(a);
        let failed = p.error.as_ref().is_some_and(|(f, _)| *f == a);
        let shown = if completing {
            tr.undo()
        } else if failed {
            tr.try_again()
        } else {
            label(tr, page, a)
        };
        let loading = p.acting.is_some_and(|(_, x)| x == a);
        let mut b = Button::new(&key, shown)
            .loading(loading)
            .disabled(p.acting.is_some() && !loading)
            .on_press(move |s: &mut State, tx: &mut Tx| item::act(s, tx, a));
        if a == ItemAction::Move {
            b = b.pressed(picker_open);
        }
        if completing {
            b = b.cap(tr.ctrl_z());
        }
        buttons = buttons.child(b.el(t));
        let beside = match a {
            _ if completing => Some(tr.gone_in_8().to_owned()),
            ItemAction::Unreplace if !of_a_move(page, a) && !of_an_edit(page, a) => {
                Some(tr.earlier_back(page.line.claim.kind))
            }
            _ => None,
        };
        if let Some(b) = beside {
            buttons = buttons.child(small(t, &format!("{key}-note"), b));
        }
    }
    Some(
        rune::col()
            .key("item-foot")
            .gap(space::S8)
            .pt(space::S8)
            .px(space::S24)
            .pb(space::S16)
            .border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider)
            .child(buttons),
    )
}

/// `.status` with the red label, the why and, depending on the case, the item in the way (opens in
/// the panel) or «Responder no chat».
#[allow(clippy::too_many_arguments)]
pub(super) fn error_line(
    s: &State,
    p: &ItemPanel,
    page: &ItemPage,
    a: ItemAction,
    e: &JobError,
    t: &Theme,
    tr: &T,
) -> El {
    let reason = text(why(s, p, a, e, tr))
        .key("item-error-why")
        .font(type_::SMALL)
        .color(t.text_muted)
        .wrap();
    let action = match e {
        JobError::Item(ItemError::Blocked { by }) => {
            let by = *by;
            Some(
                link(t, "item-error-link", tr.open_that_item().into(), false)
                    .on_press(move |s: &mut State| item::follow(s, by, None)),
            )
        }
        JobError::Item(ItemError::AwaitingAnswer) => {
            let msg = page.origin.id;
            Some(
                link(t, "item-error-link", tr.answer_in_chat_cap().into(), false).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        crate::nav::go(s, tx, crate::nav::Dest::ChatAt(msg))
                    },
                ),
            )
        }
        _ => None,
    };
    error_row(t, "item-error", not_done(tr, a), reason, action).key("item-error-row")
}
