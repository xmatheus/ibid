//! `.panel .actions`: one bordered button per action the core offers, in its order, with no
//! primary button; and, above them, why the last action did not work.

use ibid_core::ids::ClaimId;
use ibid_core::item_page::{ItemAction, ItemPage, Step, copied_away, edited_away, moved_away};
use ibid_core::model::INBOX_NAME;
use ibid_core::usecases::{ItemError, MoveError};
use rune::{El, Tx, el, row, text};

use super::{internal, small};
use crate::i18n::T;
use crate::icons;
use crate::screens::item::{self, ItemPanel, action_key};
use crate::screens::picker::Took;
use crate::state::{SendError, State};
use crate::theme::{Theme, size, space, type_};
use crate::view::parts::{Button, error_row, icon_button, link};
use crate::worker::JobError;

/// The panel's item is the original of a move or an edit: its «Desfazer a troca» would take the
/// move or the edit back, which only the 8 s strip offers.
fn left_for_a_copy(page: &ItemPage) -> bool {
    moved_away(&page.line) || edited_away(&page.line)
}

fn label(tr: &T, a: ItemAction) -> &'static str {
    match a {
        ItemAction::Complete => tr.act_complete(),
        ItemAction::Move => tr.move_to_project(),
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

/// The icon of each action in the row.
fn icon_of(a: ItemAction) -> Option<&'static rune::Icon> {
    match a {
        ItemAction::Complete => Some(&icons::CHECK),
        ItemAction::Edit => Some(&icons::PENCIL),
        ItemAction::Move => Some(&icons::FOLDER_MOVE),
        ItemAction::Undo => Some(&icons::BIN),
        ItemAction::Unreplace | ItemAction::Reopen | ItemAction::Redo => None,
    }
}

/// The row's order: complete, edit, move, the undos of a state, and «Excluir» last.
fn order(a: ItemAction) -> u8 {
    match a {
        ItemAction::Complete => 0,
        ItemAction::Edit => 1,
        ItemAction::Move => 2,
        ItemAction::Unreplace | ItemAction::Reopen | ItemAction::Redo => 3,
        ItemAction::Undo => 4,
    }
}

/// The actions the row shows: those the core offers, but not the undo of a move or an edit (the
/// person moves or edits again; the history keeps both) nor the undo of a completion or a delete
/// while the 8 s strip offers it.
pub(super) fn shown(s: &State, page: &ItemPage) -> Vec<ItemAction> {
    let strip = item::strip(s).map(|m| m.what);
    let mut v: Vec<ItemAction> = page
        .actions
        .iter()
        .copied()
        .filter(|a| !(*a == ItemAction::Unreplace && left_for_a_copy(page)))
        .filter(|a| !(strip == Some(Took::Completion) && *a == ItemAction::Reopen))
        .filter(|a| !(strip == Some(Took::Delete) && *a == ItemAction::Redo))
        .collect();
    v.sort_by_key(|a| order(*a));
    v
}

/// The width of an action's button with its label, in whole pixels: the buttons after it, and the
/// list that hangs from «Mover de projeto», start on a pixel.
fn label_w(tr: &T, a: ItemAction) -> f32 {
    let (w, _) = rune::text::measure(label(tr, a), &[], type_::SMALL, None);
    // `.btn.sm`: 8 on each side, the 16 icon and its 8 gap.
    (w + 2.0 * space::S8 + icon_of(a).map_or(0.0, |_| size::ICON + space::S8)).ceil()
}

/// Which buttons keep only their icon (with their name as a tooltip) so the row stays on one line
/// in `width`: none when all fit; otherwise from «Excluir» backwards, «Concluir» last.
fn iconic(tr: &T, offered: &[ItemAction], width: f32) -> Vec<bool> {
    let mut iconic = vec![false; offered.len()];
    // The gaps, and room for the flexible one before «Excluir».
    let gaps = space::S8 * offered.len() as f32 + space::S16;
    let total = |iconic: &[bool]| {
        offered
            .iter()
            .zip(iconic)
            .map(|(a, i)| {
                if *i {
                    size::CONTROL_SM
                } else {
                    label_w(tr, *a)
                }
            })
            .sum::<f32>()
            + gaps
    };
    for i in (0..offered.len()).rev() {
        if total(&iconic) <= width {
            break;
        }
        if icon_of(offered[i]).is_some() {
            iconic[i] = true;
        }
    }
    iconic
}

/// `.item-actions`: one bordered small button per action, icon and label, right under the item's
/// text; «Excluir» last, after a flexible gap, quiet. In `width` the labels must fit on one line, or
/// the buttons keep only the icons. Nothing while the text is being edited.
pub(super) fn row_of(
    s: &State,
    p: &ItemPanel,
    page: &ItemPage,
    width: f32,
    t: &Theme,
    tr: &T,
) -> Option<El> {
    let offered = shown(s, page);
    if offered.is_empty() || p.editing.is_some() {
        return None;
    }
    let picker_open = s
        .picker
        .as_ref()
        .is_some_and(|pk| pk.anchor == action_key(ItemAction::Move));
    let iconic = iconic(tr, &offered, width);
    let mut buttons = row()
        .key("item-actions")
        .mt(space::S16)
        .items_center()
        .gap(space::S8);
    for (a, only_icon) in offered.into_iter().zip(iconic) {
        let key = action_key(a);
        let failed = p.error.as_ref().is_some_and(|(f, _)| *f == a);
        let name = if failed { tr.try_again() } else { label(tr, a) };
        if a == ItemAction::Undo {
            buttons = buttons.child(el().grow(1.0));
        }
        let loading = p.acting.is_some_and(|(_, x)| x == a);
        let disabled = p.acting.is_some() && !loading;
        let press = move |s: &mut State, tx: &mut Tx| item::act(s, tx, a);
        let b = match icon_of(a) {
            Some(ic) if only_icon && !failed => icon_button(t, &key, ic, name)
                .help(name)
                .border(size::STROKE, t.border)
                .disabled(disabled || loading)
                .on_press(press),
            ic => {
                let mut b = Button::new(&key, name)
                    .min_w(if failed { 0.0 } else { label_w(tr, a) })
                    .loading(loading)
                    .disabled(disabled)
                    .on_press(press);
                if let Some(ic) = ic {
                    b = b.icon(ic);
                }
                if a == ItemAction::Move {
                    b = b.pressed(picker_open);
                }
                b.el(t)
            }
        };
        buttons = buttons.child(b);
        if a == ItemAction::Unreplace {
            buttons = buttons.child(small(
                t,
                &format!("{key}-note"),
                tr.earlier_back(page.line.claim.kind),
            ));
        }
    }
    Some(buttons)
}

/// The 8 s strip at the foot of the panel or page: what just happened, «Desfazer» and that it goes
/// away in 8 s; the same piece after completing, moving, editing and deleting the item shown.
pub(super) fn strip(s: &State, p: &ItemPanel, page: &ItemPage, t: &Theme, tr: &T) -> Option<El> {
    let m = item::strip(s)?;
    let what = match m.what {
        Took::Completion => tr.completed_now().to_owned(),
        Took::Edit => tr.item_edited().to_owned(),
        Took::Delete => tr.item_deleted().to_owned(),
        Took::Move => {
            let to = page.line.projects.first().map_or("", |n| {
                if n == INBOX_NAME {
                    tr.inbox()
                } else {
                    n.as_str()
                }
            });
            capitalized(&tr.moved_to(to))
        }
    };
    let busy = p.acting.is_some();
    Some(
        row()
            .key("item-strip")
            .role("status")
            .items_center()
            .gap(space::S8)
            .py(space::S8)
            // Starts where the text above it starts: the page's main column is padded 32.
            .px(if p.as_page { space::S32 } else { space::S24 })
            .border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider)
            .fill(t.fill_1)
            .child(
                text(what)
                    .key("item-strip-what")
                    .font(type_::SMALL)
                    .color(t.text)
                    .min_w(0.0)
                    .truncate(),
            )
            .child(
                Button::new(item::STRIP_UNDO, tr.undo())
                    .cap(tr.ctrl_z())
                    .loading(busy)
                    .on_press(|s: &mut State, tx: &mut Tx| item::undo_strip(s, tx))
                    .el(t),
            )
            .child(small(t, "item-strip-note", tr.gone_in_8().to_owned())),
    )
}

/// «movido para api» → «Movido para api».
fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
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
