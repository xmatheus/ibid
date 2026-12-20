//! Projects created by the user and entity merging.

use crate::ids::EntityId;
use crate::model::{Entity, EntityKind, INBOX_NAME, ProjectColor, reserved_project_name};
use crate::ports::{Clock, Store, StoreError};
use std::collections::HashSet;

/// The reserved project («Notas sem projeto»), new and not yet stored. Born on demand: when a note
/// with no project arrives (`batch.rs`) or when the person moves an item into it.
pub(crate) fn new_inbox(now: chrono::DateTime<chrono::Utc>) -> Entity {
    Entity {
        id: EntityId::new(now),
        kind: EntityKind::Project,
        name: INBOX_NAME.to_owned(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameError {
    Empty,
    /// "inbox", or a name «Notas sem projeto» is shown as.
    Reserved,
    Taken,
    /// Starts with `#` or `@`, or has quotes or a line break: the name would not fit inside a
    /// `#"…"` tag.
    Invalid,
    /// The project is in «Excluídos»: restore it first («Renomear e restaurar» renames it there).
    Excluded,
    Store(StoreError),
}

impl From<StoreError> for NameError {
    fn from(e: StoreError) -> Self {
        NameError::Store(e)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeError {
    KindMismatch,
    /// One of the two has already been merged into another.
    AlreadyMerged,
    /// One of the two is «Notas sem projeto»: the survivor would be the reserved project.
    Inbox,
    /// One of the two is in «Excluídos».
    Excluded,
    Store(StoreError),
}

impl From<StoreError> for MergeError {
    fn from(e: StoreError) -> Self {
        MergeError::Store(e)
    }
}

/// A name that a `#"…"` tag reads whole: no quotes and no line break, and not starting with `#` or
/// `@` (`##sede` would not be read as the project «#sede»).
pub fn valid_name(name: &str) -> bool {
    !name.contains(['"', '\n', '\r']) && !name.starts_with(['#', '@'])
}

/// What prevents creating the project `name`, without I/O: empty, tag, the reserved one, or equal
/// (ignoring case, as the database compares) to one of `taken`. The window checks with this while
/// the person types; `create_project` checks again in the database.
pub fn project_name_problem(name: &str, taken: &[&str]) -> Option<NameError> {
    let name = name.trim();
    if name.is_empty() {
        Some(NameError::Empty)
    } else if !valid_name(name) {
        Some(NameError::Invalid)
    } else if reserved_project_name(name) {
        Some(NameError::Reserved)
    } else if taken
        .iter()
        .any(|t| t.trim().to_lowercase() == name.to_lowercase())
    {
        Some(NameError::Taken)
    } else {
        None
    }
}

/// Only the user creates projects. Name trimmed of surrounding spaces; equal to another ignoring
/// case (and following merges) is `Taken`; with quotes or a line break, `Invalid`.
pub async fn create_project<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    name: &str,
) -> Result<EntityId, NameError> {
    let name = name.trim();
    if let Some(e) = project_name_problem(name, &[]) {
        return Err(e);
    }
    create_entity(store, clock, EntityKind::Project, name).await
}

/// Renames a project, with the rules of a new name (`project_name_problem`): one row on the project,
/// the last wins; old notes keep pointing at it by id. «Notas sem projeto» is `Reserved`; a name
/// another project answers to is `Taken`; one in «Excluídos» is `Excluded`. The name in force,
/// unchanged, writes nothing.
pub async fn rename_project<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    project: EntityId,
    name: &str,
) -> Result<(), NameError> {
    if is_excluded(store, project).await? {
        return Err(NameError::Excluded);
    }
    rename_any(store, clock, project, name).await
}

/// `rename_project` without the refusal of an excluded project: «Renomear e restaurar» renames one.
pub(crate) async fn rename_any<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    project: EntityId,
    name: &str,
) -> Result<(), NameError> {
    let name = name.trim();
    if let Some(e) = project_name_problem(name, &[]) {
        return Err(e);
    }
    let found = store.entity(project).await?.ok_or(StoreError::NotFound)?;
    if found.is_inbox() {
        return Err(NameError::Reserved);
    }
    match store.rename_project(project, name, clock.now()).await {
        Err(StoreError::Conflict) => Err(NameError::Taken),
        r => Ok(r?),
    }
}

/// Person created by the user (`@nome`); same name rules, without the "inbox" reservation.
pub async fn create_person<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    name: &str,
) -> Result<EntityId, NameError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if !valid_name(name) {
        return Err(NameError::Invalid);
    }
    create_entity(store, clock, EntityKind::Person, name).await
}

async fn create_entity<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    kind: EntityKind,
    name: &str,
) -> Result<EntityId, NameError> {
    if store.entity_by_name(kind, name).await?.is_some() {
        return Err(NameError::Taken);
    }
    let id = EntityId::new(clock.now());
    store
        .add_entity(&Entity {
            id,
            kind,
            name: name.to_owned(),
        })
        .await?;
    Ok(id)
}

/// Merges `from` into `into`. Both must exist, be of the same kind, not be «Notas sem projeto» and
/// not have been merged before; the Store is what refuses a cycle.
pub async fn merge<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    from: EntityId,
    into: EntityId,
) -> Result<(), MergeError> {
    let from_entity = store.entity(from).await?.ok_or(StoreError::NotFound)?;
    let into_entity = store.entity(into).await?.ok_or(StoreError::NotFound)?;
    if from_entity.kind != into_entity.kind {
        return Err(MergeError::KindMismatch);
    }
    if from_entity.is_inbox() || into_entity.is_inbox() {
        return Err(MergeError::Inbox);
    }
    if is_excluded(store, from).await? || is_excluded(store, into).await? {
        return Err(MergeError::Excluded);
    }
    // `entities` hides the merged ones.
    let live = store.entities(from_entity.kind).await?;
    if [from, into]
        .iter()
        .any(|id| !live.iter().any(|e| e.id == *id))
    {
        return Err(MergeError::AlreadyMerged);
    }
    store.merge_entities(from, into, clock.now()).await?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColorError {
    /// The project is in «Excluídos».
    Excluded,
    Store(StoreError),
}

impl From<StoreError> for ColorError {
    fn from(e: StoreError) -> Self {
        ColorError::Store(e)
    }
}

/// Whether `project` (or the project it was merged into) is in «Excluídos».
pub(crate) async fn is_excluded<S: Store>(
    store: &S,
    project: EntityId,
) -> Result<bool, StoreError> {
    let excluded = excluded_ids(store).await?;
    Ok(store
        .survivor(project)
        .await?
        .is_some_and(|s| excluded.contains(&s)))
}

/// The ids of the projects in «Excluídos» (survivors: a merged one counts through its survivor).
pub(crate) async fn excluded_ids<S: Store>(store: &S) -> Result<HashSet<EntityId>, StoreError> {
    Ok(store
        .excluded_projects()
        .await?
        .into_iter()
        .map(|(e, _)| e.id)
        .collect())
}

/// The live project an entity id stands for: its survivor through merges, by id; None if it does
/// not exist or the survivor is in `excluded`. Never by name: an excluded project frees its names,
/// and a new project that takes one is another project.
pub(crate) async fn live_project<S: Store>(
    store: &S,
    id: EntityId,
    excluded: &HashSet<EntityId>,
) -> Result<Option<EntityId>, StoreError> {
    Ok(store.survivor(id).await?.filter(|s| !excluded.contains(s)))
}

/// The colour of the project's icon. NotFound if it is not a project, or is «Notas sem projeto»,
/// which has no colour. Choosing the colour in force writes nothing. A colour of the person's own
/// is also remembered as the last one applied (`last_custom_color`), one settings row per change.
pub async fn set_project_color<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    project: EntityId,
    color: ProjectColor,
) -> Result<(), ColorError> {
    let inbox = store
        .entity_by_name(EntityKind::Project, INBOX_NAME)
        .await?;
    if inbox.is_some_and(|e| e.id == project) {
        return Err(StoreError::NotFound.into());
    }
    if is_excluded(store, project).await? {
        return Err(ColorError::Excluded);
    }
    let now = clock.now();
    store.set_project_color(project, color, now).await?;
    // The tenth swatch remembers it; a row only when it changes.
    if let ProjectColor::Custom(c) = color
        && super::settings::last_custom_color(store).await? != Some(c)
    {
        store
            .set_setting(super::settings::LAST_CUSTOM_COLOR, &c.hex_text(), now)
            .await?;
    }
    Ok(())
}
