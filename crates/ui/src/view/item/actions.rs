//! `.panel .actions`: um botão com borda por ação que o core oferece, na ordem dele, sem botão
//! principal; e, acima deles, por que a última ação não deu.

use ibid_core::ids::ClaimId;
use ibid_core::item_page::{ItemAction, ItemPage, Step};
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

fn label(tr: &T, a: ItemAction) -> &'static str {
    match a {
        ItemAction::Complete => tr.act_complete(),
        ItemAction::Move => tr.move_item(),
        ItemAction::Undo => tr.undo(),
        ItemAction::Unreplace => tr.act_unreplace(),
        ItemAction::Reopen => tr.act_reopen(),
        ItemAction::Redo => tr.redo(),
    }
}

/// A etiqueta de uma ação que não deu.
fn not_done(tr: &T, a: ItemAction) -> &'static str {
    match a {
        ItemAction::Complete => tr.not_completed(),
        ItemAction::Move => tr.not_moved(),
        ItemAction::Redo => tr.redo_not_done(),
        ItemAction::Undo | ItemAction::Unreplace | ItemAction::Reopen => tr.undo_not_done(),
    }
}

/// O item `by` como a janela o conhece (no painel ou nos cartões carregados) e se ele concluiu
/// (`Some(true)`) ou substituiu (`Some(false)`) o item, quando se sabe.
fn known(s: &State, page: &ItemPage, by: ClaimId) -> (Option<String>, Option<bool>) {
    let line = &page.line;
    if let Some(c) = line.concluded_by.as_ref().filter(|c| c.id == by) {
        return (Some(c.text.clone()), Some(true));
    }
    if let Some(c) = line.replaced_by.as_ref().filter(|c| c.id == by) {
        return (Some(c.text.clone()), Some(false));
    }
    for st in &page.steps {
        match &st.what {
            Step::Completed { by: Some(c) } if c.id == by => {
                return (Some(c.text.clone()), Some(true));
            }
            Step::ReplacedBy(c) if c.id == by => return (Some(c.text.clone()), Some(false)),
            _ => {}
        }
    }
    let text = s
        .chat
        .stream
        .cards
        .iter()
        .flat_map(|c| c.lines.iter().chain(&c.undone_lines))
        .find(|l| l.claim.id == by)
        .map(|l| l.claim.text.clone());
    (text, None)
}

/// Por que a ação `a` não deu, numa frase.
fn why(s: &State, p: &ItemPanel, a: ItemAction, e: &JobError, tr: &T) -> String {
    let page = p.page.as_ref();
    match e {
        JobError::Item(ItemError::Store(_)) if a == ItemAction::Complete => {
            tr.store_item_open().into()
        }
        JobError::Item(ItemError::Store(_)) => tr.store_item_same().into(),
        JobError::Item(ItemError::Blocked { by }) => {
            let (text, concluded) = page.map_or((None, None), |pg| known(s, pg, *by));
            tr.blocked_by(text.as_deref(), concluded)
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

/// O que o leitor de tela ouve quando a ação não dá: a etiqueta e o porquê.
pub(crate) fn said_failed(s: &State, a: ItemAction, e: &JobError) -> String {
    let tr = T(s.lang);
    let why = s
        .panel
        .as_ref()
        .map_or_else(String::new, |p| why(s, p, a, e, &tr));
    format!("{}: {why}", not_done(&tr, a))
}

/// O pé: a linha do erro da última ação, se houver, e os botões. Sem ação e sem erro, nada.
pub(super) fn foot(s: &State, p: &ItemPanel, page: &ItemPage, t: &Theme, tr: &T) -> Option<El> {
    let completing =
        item::completion_window(s) && matches!(page.line.standing, Standing::ConcludedBy(_));
    let offered: Vec<ItemAction> = if completing {
        vec![ItemAction::Reopen]
    } else {
        page.actions.clone()
    };
    if offered.is_empty() {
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
            label(tr, a)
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
            _ if completing => Some(tr.gone_in_8()),
            ItemAction::Unreplace => Some(tr.earlier_back()),
            _ => None,
        };
        if let Some(b) = beside {
            buttons = buttons.child(small(t, &format!("{key}-note"), b.into()));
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

/// `.status` com a etiqueta vermelha, o porquê e, conforme o caso, o item no caminho (abre no
/// painel) ou «Responder no chat».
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
