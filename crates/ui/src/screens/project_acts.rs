//! What the person asks of a whole project: rename it, exclude it («Excluir projeto», then the 8 s
//! «Desfazer» in the chat) and restore it from «Excluídos». The requests live here, outside any
//! screen: they finish after the page that asked is gone.

use std::collections::{BTreeMap, HashMap};

use ibid_core::ids::EntityId;
use ibid_core::usecases::{NameError, ProjectTrashError};
use rune::{LiveRegion, Tx};

use crate::i18n::T;
use crate::screens::picker::UNDO_FOR;
use crate::state::State;
use crate::worker::{Job, JobError, Seq};

/// The «Desfazer» of the strip shown after excluding a project.
pub const STRIP_UNDO: &str = "project-strip-undo";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Rename(EntityId),
    /// Renamed in «Excluídos» because its name was taken: restored right after.
    RenameThenRestore(EntityId),
    Delete {
        project: EntityId,
        name: String,
    },
    Restore(EntityId),
}

/// The 8 s after excluding a project.
#[derive(Debug, Clone, PartialEq)]
pub struct Gone {
    pub project: EntityId,
    pub name: String,
    /// Until when (frame clock) the strip stays.
    pub until: f64,
    /// «Desfazer» asked and not answered yet.
    pub undoing: bool,
}

#[derive(Debug, Default)]
pub struct ProjectActs {
    pub asks: BTreeMap<Seq, Ask>,
    /// Why the last restore (or rename in «Excluídos») of each project was refused.
    pub refused: HashMap<EntityId, JobError>,
    pub gone: Option<Gone>,
}

fn send(s: &mut State, job: Job, ask: Ask) -> bool {
    match s.worker.as_ref().map(|w| w.send(job)) {
        Some(Ok(seq)) => {
            s.projects.asks.insert(seq, ask);
            true
        }
        _ => false,
    }
}

/// A request about `project` is still unanswered.
pub fn busy(s: &State, project: EntityId) -> bool {
    s.projects.asks.values().any(|a| match a {
        Ask::Rename(p) | Ask::RenameThenRestore(p) | Ask::Restore(p) => *p == project,
        Ask::Delete { project: p, .. } => *p == project,
    })
}

pub fn rename(s: &mut State, project: EntityId, name: String) -> bool {
    send(s, Job::RenameProject(project, name), Ask::Rename(project))
}

/// «Excluídos»: a new name for a project whose name was taken, then the restore.
pub fn rename_and_restore(s: &mut State, project: EntityId, name: String) {
    s.projects.refused.remove(&project);
    send(
        s,
        Job::RenameProject(project, name),
        Ask::RenameThenRestore(project),
    );
}

pub fn delete(s: &mut State, project: EntityId, name: String) -> bool {
    send(
        s,
        Job::DeleteProject(project),
        Ask::Delete { project, name },
    )
}

pub fn restore(s: &mut State, project: EntityId) {
    if busy(s, project) {
        return;
    }
    s.projects.refused.remove(&project);
    send(s, Job::RestoreProject(project), Ask::Restore(project));
}

/// The strip's «Desfazer» (or `Ctrl Z` in its 8 s).
pub fn undo_strip(s: &mut State) {
    let Some(g) = s.projects.gone.as_mut().filter(|g| !g.undoing) else {
        return;
    };
    g.undoing = true;
    let project = g.project;
    send(s, Job::RestoreProject(project), Ask::Restore(project));
}

/// The strip after excluding a project, while its 8 s last (`tick` ends them).
pub fn strip(s: &State) -> Option<&Gone> {
    s.projects.gone.as_ref()
}

/// Every frame: the strip goes after its 8 s (unless «Desfazer» is on its way). Says whether it
/// went, and how long until it goes.
pub fn tick(acts: &mut ProjectActs, t: f64) -> (bool, Option<f64>) {
    match &acts.gone {
        Some(g) if t >= g.until && !g.undoing => {
            acts.gone = None;
            (true, None)
        }
        Some(g) if !g.undoing => (false, Some(g.until - t)),
        _ => (false, None),
    }
}

/// Request `seq` finished well; says whether it was one of these.
pub fn done(s: &mut State, tx: &mut Tx, seq: Seq) -> bool {
    let Some(ask) = s.projects.asks.remove(&seq) else {
        return false;
    };
    let tr = T(s.lang);
    match ask {
        Ask::Rename(p) => crate::screens::project_head::renamed(s, tx, p),
        Ask::RenameThenRestore(p) => {
            send(s, Job::RestoreProject(p), Ask::Restore(p));
        }
        Ask::Delete { project, name } => {
            s.projects.gone = Some(Gone {
                project,
                name: name.clone(),
                until: tx.clock() + UNDO_FOR,
                undoing: false,
            });
            crate::nav::go(s, tx, crate::nav::Dest::Chat);
            tx.announce(tr.project_deleted(&name), LiveRegion::Polite);
        }
        Ask::Restore(p) => {
            if s.projects.gone.as_ref().is_some_and(|g| g.project == p) {
                s.projects.gone = None;
            }
            tx.announce(tr.project_restored(), LiveRegion::Polite);
        }
    }
    true
}

/// Request `seq` was refused; says whether it was one of these. The page or the row says why.
pub fn failed(s: &mut State, tx: &mut Tx, seq: Seq, e: &JobError) -> bool {
    let Some(ask) = s.projects.asks.remove(&seq) else {
        return false;
    };
    match ask {
        Ask::Rename(p) => crate::screens::project_head::rename_failed(s, tx, p, e),
        Ask::RenameThenRestore(p) | Ask::Restore(p) => {
            if let Some(g) = s.projects.gone.as_mut().filter(|g| g.project == p) {
                g.undoing = false;
            }
            s.projects.refused.insert(p, e.clone());
        }
        Ask::Delete { .. } => crate::screens::project_head::delete_failed(s, e),
    }
    true
}

/// The restore of `project` was refused because another project has its name now.
pub fn name_taken(s: &State, project: EntityId) -> bool {
    matches!(
        s.projects.refused.get(&project),
        Some(
            JobError::ProjectTrash(ProjectTrashError::Taken) | JobError::Project(NameError::Taken)
        )
    )
}

/// `Ctrl Z` while the strip after excluding a project shows: «Desfazer».
pub fn on_key(s: &mut State, ev: &rune::KeyEvent) -> bool {
    if ev.is_command('z') && !ev.mods.shift && !ev.mods.alt && s.projects.gone.is_some() {
        undo_strip(s);
        return true;
    }
    false
}
