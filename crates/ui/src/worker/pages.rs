//! The pages of the screens beyond the chat: short reads, on the saving thread.

use ibid_core::ids::{ClaimId, EntityId};
use ibid_core::item_page::ItemAction;
use ibid_core::ports::{Clock, Repos, Store};
use ibid_core::project_page::PageWant;
use ibid_core::usecases::{
    ItemError, conclude_item, delete_item, inbox_id, item_page, project_page, reopen_item,
    restore_item, unreplace_item,
};
use pollster::block_on;

use super::{Event, JobError, Report, Seq};

/// The page of project `id` (`None`: "Notas sem projeto"), with "recent" counted from the
/// worker's clock and only the rows `want` shows read whole.
pub(super) fn project<S: Store + Repos>(
    store: &S,
    clock: &impl Clock,
    report: &Report,
    seq: Seq,
    id: Option<EntityId>,
    want: &PageWant,
) -> Result<(), JobError> {
    let id = match id {
        Some(id) => Some(id),
        None => block_on(inbox_id(store)).map_err(JobError::Store)?,
    };
    let page = match id {
        Some(id) => {
            block_on(project_page(store, id, clock.now(), want)).map_err(JobError::Store)?
        }
        None => None,
    };
    report(Event::Project(seq, page.map(Box::new)));
    Ok(())
}

/// The panel of item `id`; `None` if the item no longer exists.
pub(super) fn item<S: Store + Repos>(
    store: &S,
    report: &Report,
    seq: Seq,
    id: ClaimId,
) -> Result<(), JobError> {
    let page = block_on(item_page(store, id)).map_err(JobError::Store)?;
    report(Event::Item(seq, page.map(Box::new)));
    Ok(())
}

/// An action of the panel through its use case. A refusal writes nothing.
pub(super) fn item_act<S: Store>(
    store: &S,
    clock: &impl Clock,
    id: ClaimId,
    act: ItemAction,
) -> Result<(), JobError> {
    let done = match act {
        ItemAction::Complete => block_on(conclude_item(store, clock, id)).map(drop),
        ItemAction::Reopen => block_on(reopen_item(store, clock, id)),
        ItemAction::Unreplace => block_on(unreplace_item(store, clock, id)),
        ItemAction::Undo => block_on(delete_item(store, clock, id)),
        ItemAction::Redo => block_on(restore_item(store, clock, id)),
        // Go through the project list (`Job::Move`) and the panel's field (`Job::Edit`).
        ItemAction::Move | ItemAction::Edit => Err(ItemError::NotCurrent),
    };
    done.map_err(JobError::Item)
}
