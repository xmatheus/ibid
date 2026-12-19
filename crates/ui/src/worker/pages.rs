//! As páginas das telas além do chat: leituras curtas, na thread de guardar.

use ibid_core::ids::{ClaimId, EntityId};
use ibid_core::item_page::ItemAction;
use ibid_core::ports::{Clock, Repos, Store};
use ibid_core::usecases::{
    ItemError, conclude_item, inbox_id, item_page, project_page, reopen_item, restore_item,
    retract_item, unreplace_item,
};
use pollster::block_on;

use super::{Event, JobError, Report, Seq};

/// A página do projeto `id` (`None`: "Notas sem projeto"), com o "recente" contado do relógio
/// do trabalhador.
pub(super) fn project<S: Store + Repos>(
    store: &S,
    clock: &impl Clock,
    report: &Report,
    seq: Seq,
    id: Option<EntityId>,
) -> Result<(), JobError> {
    let id = match id {
        Some(id) => Some(id),
        None => block_on(inbox_id(store)).map_err(JobError::Store)?,
    };
    let page = match id {
        Some(id) => block_on(project_page(store, id, clock.now())).map_err(JobError::Store)?,
        None => None,
    };
    report(Event::Project(seq, page.map(Box::new)));
    Ok(())
}

/// O painel do item `id`; `None` se o item não existe mais.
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

/// Uma ação do painel pelo caso de uso dela. Uma recusa não grava nada.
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
        ItemAction::Undo => block_on(retract_item(store, clock, id)),
        ItemAction::Redo => block_on(restore_item(store, clock, id)),
        // Vai pela lista de projetos (`Job::Move`).
        ItemAction::Move => Err(ItemError::NotCurrent),
    };
    done.map_err(JobError::Item)
}
