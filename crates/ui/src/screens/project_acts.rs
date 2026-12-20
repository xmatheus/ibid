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
    /// Renamed in «Excluídos» because its name was taken, and restored.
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
    /// The exclusion before this one, while its own 8 s have not passed: it shows again when this
    /// one ends or is undone.
    pub previous: Option<Box<Gone>>,
}

#[derive(Debug, Default)]
pub struct ProjectActs {
    pub asks: BTreeMap<Seq, Ask>,
    /// Why the last restore (or rename in «Excluídos») of each project was refused.
    pub refused: HashMap<EntityId, JobError>,
    pub gone: Option<Gone>,
    /// The sidebar row whose menu is open (`project_head::open_row_menu`).
    pub row_menu: Option<EntityId>,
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
        Job::RenameAndRestoreProject(project, name),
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

/// The strip's «Desfazer» (or `Ctrl Z` in its 8 s); nothing while a restore of the project (from
/// «Excluídos») is on its way.
pub fn undo_strip(s: &mut State) {
    let Some(project) = s
        .projects
        .gone
        .as_ref()
        .filter(|g| !g.undoing)
        .map(|g| g.project)
    else {
        return;
    };
    if busy(s, project) {
        return;
    }
    if let Some(g) = s.projects.gone.as_mut() {
        g.undoing = true;
    }
    send(s, Job::RestoreProject(project), Ask::Restore(project));
}

/// The strips without the one of `project` (restored): the one before it shows if it has time.
fn without(gone: Option<Gone>, project: EntityId) -> Option<Gone> {
    let mut g = gone?;
    let previous = g.previous.take().and_then(|b| without(Some(*b), project));
    if g.project == project {
        return previous;
    }
    g.previous = previous.map(Box::new);
    Some(g)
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
            // The exclusion before it, if its time is not over, takes the strip.
            acts.gone = acts
                .gone
                .take()
                .and_then(|g| g.previous)
                .map(|b| *b)
                .filter(|p| t < p.until);
            (true, acts.gone.as_ref().map(|g| g.until - t))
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
        Ask::Delete { project, name } => {
            let now = tx.clock();
            s.projects.gone = Some(Gone {
                project,
                name: name.clone(),
                until: now + UNDO_FOR,
                undoing: false,
                previous: s
                    .projects
                    .gone
                    .take()
                    .filter(|g| g.until > now)
                    .map(Box::new),
            });
            // Only from its own page: whoever went elsewhere meanwhile stays there.
            if matches!(&s.screen, crate::state::Screen::Project(p) if p.id == Some(project)) {
                crate::nav::go(s, tx, crate::nav::Dest::Chat);
            }
            tx.announce(tr.project_deleted(&name), LiveRegion::Polite);
        }
        Ask::Restore(p) | Ask::RenameThenRestore(p) => {
            s.projects.gone = without(s.projects.gone.take(), p);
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

/// The restore of `project` was refused because another project has one of its names now, or the
/// new name typed for it was refused: the row keeps the field for a new name.
pub fn name_taken(s: &State, project: EntityId) -> bool {
    matches!(
        s.projects.refused.get(&project),
        Some(JobError::ProjectTrash(
            ProjectTrashError::Taken { own: true, .. } | ProjectTrashError::Name(_)
        ))
    )
}

/// The restore of `project` was refused because a name merged into it now belongs to another
/// project: renaming this one cannot help, so the row says which name and no field is offered.
pub fn absorbed_name_taken(s: &State, project: EntityId) -> Option<&str> {
    match s.projects.refused.get(&project) {
        Some(JobError::ProjectTrash(ProjectTrashError::Taken { name, own: false })) => Some(name),
        _ => None,
    }
}

/// Why the new name typed in «Excluídos» for `project` was refused, if it was.
pub fn new_name_refused(s: &State, project: EntityId) -> Option<&NameError> {
    match s.projects.refused.get(&project) {
        Some(JobError::ProjectTrash(ProjectTrashError::Name(e))) => Some(e),
        _ => None,
    }
}

/// `Ctrl Z` while the strip after excluding a project shows: «Desfazer». A text field with the focus
/// keeps the key for its own text, as with the chat's undo: only the composer with nothing written
/// lets it through.
pub fn on_key(s: &mut State, ev: &rune::KeyEvent, tx: &Tx) -> bool {
    let field = tx.text_focused()
        && (tx.focused() != Some("field") || crate::view::actions::writing(&s.chat));
    if ev.is_command('z') && !ev.mods.shift && !ev.mods.alt && s.projects.gone.is_some() && !field {
        undo_strip(s);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use rune::{Key, Runtime};

    use super::*;
    use crate::state::Screen;
    use crate::testing::{CTRL, chat_state, click, press, rt_sized, typ};
    use crate::worker::Worker;

    /// The chat, with an idle worker and the strip of «api» showing.
    fn with_strip() -> (
        Runtime<State>,
        std::sync::mpsc::Receiver<(Seq, Job)>,
        EntityId,
    ) {
        let notes = crate::sample::Notes::new();
        notes.project("api");
        let api = crate::sample::project_id(&notes, "api");
        let mut rt = rt_sized(chat_state(notes.chat()), crate::app::SIZE, false);
        let (worker, inbox) = Worker::idle();
        rt.update(move |s, _| {
            s.worker = Some(worker);
            s.projects.gone = Some(Gone {
                project: api,
                name: "api".into(),
                until: 1e9,
                undoing: false,
                previous: None,
            });
        });
        rt.frame(0.016);
        (rt, inbox, api)
    }

    fn restores(inbox: &std::sync::mpsc::Receiver<(Seq, Job)>) -> usize {
        inbox
            .try_iter()
            .filter(|(_, j)| matches!(j, Job::RestoreProject(_)))
            .count()
    }

    #[test]
    fn ctrl_z_in_a_text_field_undoes_the_text_not_the_exclusion() {
        let (mut rt, inbox, _) = with_strip();
        click(&mut rt, "field");
        typ(&mut rt, "ação");
        press(&mut rt, Key::Command('z'), CTRL);
        assert_eq!(restores(&inbox), 0, "the field keeps the key");
        assert!(rt.state.projects.gone.is_some());
    }

    #[test]
    fn the_strip_undo_waits_for_a_restore_already_on_its_way() {
        let (mut rt, inbox, api) = with_strip();
        rt.update(move |s, _| {
            restore(s, api);
            undo_strip(s);
        });
        assert_eq!(restores(&inbox), 1, "one restore, from «Excluídos»");
    }

    fn gone(project: EntityId, name: &str, until: f64, previous: Option<Gone>) -> Gone {
        Gone {
            project,
            name: name.into(),
            until,
            undoing: false,
            previous: previous.map(Box::new),
        }
    }

    #[test]
    fn a_second_exclusion_keeps_the_first_for_the_rest_of_its_time() {
        let (mut rt, _inbox, api) = with_strip();
        rt.update(move |s, tx| {
            let now = tx.clock();
            s.projects.gone = Some(gone(api, "api", now + 6.0, None));
            let other = ibid_core::ids::EntityId::new(chrono::Utc::now());
            delete(s, other, "ação".into());
            let seq = *s.projects.asks.keys().next().unwrap();
            done(s, tx, seq);
            let latest = s.projects.gone.as_ref().unwrap();
            assert_eq!(latest.project, other, "the strip shows the latest");
            assert_eq!(latest.previous.as_ref().map(|g| g.project), Some(api));
        });
    }

    #[test]
    fn undoing_the_latest_shows_the_previous_one_while_its_time_lasts() {
        let mut acts = ProjectActs::default();
        let a = ibid_core::ids::EntityId::new(chrono::Utc::now());
        let b = ibid_core::ids::EntityId::new(chrono::Utc::now());
        acts.gone = Some(gone(b, "ação", 8.0, Some(gone(a, "api", 10.0, None))));
        // The latest ends at 8: the first has until 10 left.
        let (went, left) = tick(&mut acts, 8.5);
        assert!(went);
        assert_eq!(acts.gone.as_ref().map(|g| g.project), Some(a));
        assert_eq!(left, Some(1.5));
        // Its own end.
        let (went, _) = tick(&mut acts, 10.0);
        assert!(went && acts.gone.is_none());
        // A first one that already ended is not brought back.
        acts.gone = Some(gone(b, "ação", 8.0, Some(gone(a, "api", 7.0, None))));
        tick(&mut acts, 8.5);
        assert!(acts.gone.is_none());
    }

    #[test]
    fn restoring_the_latest_brings_back_the_previous_strip() {
        let (mut rt, _inbox, api) = with_strip();
        let other = ibid_core::ids::EntityId::new(chrono::Utc::now());
        rt.update(move |s, tx| {
            let first = gone(api, "api", 1e9, None);
            s.projects.gone = Some(gone(other, "ação", 1e9, Some(first)));
            restore(s, other);
            let seq = *s.projects.asks.keys().next().unwrap();
            done(s, tx, seq);
            assert_eq!(s.projects.gone.as_ref().map(|g| g.project), Some(api));
            // Restored from «Excluídos» meanwhile: gone from the chain too.
            s.projects.gone = Some(gone(other, "ação", 1e9, Some(gone(api, "api", 1e9, None))));
            restore(s, api);
            let seq = *s.projects.asks.keys().next().unwrap();
            done(s, tx, seq);
            assert_eq!(s.projects.gone.as_ref().map(|g| g.project), Some(other));
            assert!(s.projects.gone.as_ref().unwrap().previous.is_none());
        });
    }

    #[test]
    fn an_exclusion_that_finishes_elsewhere_leaves_the_person_there() {
        let (mut rt, _inbox, api) = with_strip();
        rt.update(move |s, tx| {
            s.projects.gone = None;
            delete(s, api, "api".into());
            crate::nav::go(s, tx, crate::nav::Dest::Deleted);
            let seq = *s.projects.asks.keys().next().unwrap();
            done(s, tx, seq);
        });
        assert!(matches!(rt.state.screen, Screen::Deleted(_)));
        assert!(
            rt.state.projects.gone.is_some(),
            "the strip still offers «Desfazer»"
        );
    }
}
