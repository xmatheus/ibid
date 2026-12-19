//! As páginas das telas além do chat: leituras curtas, na thread de guardar.

use ibid_core::ids::EntityId;
use ibid_core::ports::{Clock, Repos, Store};
use ibid_core::usecases::{inbox_id, project_page};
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
