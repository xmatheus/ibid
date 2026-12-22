//! The worker: a note is saved on the spot and structured in the background, off the window thread.
//! Two threads: one does the short jobs in the order they arrive (save, create, read); the other
//! looks for the model and structures notes, one message at a time, and is the only one that calls
//! it. So a note sent while the model is thinking (or while it is being looked for) is saved on the
//! spot, and the structuring comes out in order. A third thread reads GitHub (read only), when the
//! window asks: a slow `gh` delays neither saving nor structuring. A fourth fetches what the
//! palette (`Ctrl K`) asks for, only the newest query: typing waits for no search.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(test)]
use std::sync::mpsc::Receiver;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ibid_core::card::Card;
use ibid_core::host::{HostAccount, HostItem, RepoRef};
use ibid_core::ids::{ClaimId, EntityId, MessageId, QuestionId};
use ibid_core::item_page::{ItemAction, ItemPage};
use ibid_core::mentions::{MentionSource, Offer};
use ibid_core::model::ProjectColor;
use ibid_core::palette::{Found, PaletteQuery};
use ibid_core::ports::{Cancel, Clock, CodeHost, HostError, Repos, Store, StoreError, Structurer};
use ibid_core::project_page::{PageGroup, PageWant, ProjectPage};
use ibid_core::usecases::{
    ColorError, EditError, ImportError, ItemError, MoveError, NameError, ProjectTrashError,
    PurgePreview, RepoRow, SidebarRow, UndoError,
};
use ibid_providers::Installed;

use crate::attach::Pending;
use crate::health::{HostHealth, ProviderHealth};
use crate::screens::settings::SettingsData;
use crate::state::{Chat, FirstRun};

mod detect;
mod host;
mod organizer;
mod pages;
mod quick;
pub(crate) mod search;
use host::reader;
use organizer::organizer;
use quick::Quick;

/// The account chosen for each repository, on a machine with several; one not here is read with the
/// active account.
pub type Vias = Vec<(RepoRef, String)>;

/// What the window asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    /// Saves the note with the field's images.
    Send {
        text: String,
        images: Vec<Pending>,
    },
    /// "Tentar de novo": puts the message back in the queue and structures it.
    Retry(MessageId),
    Answer(QuestionId, String),
    Dismiss(QuestionId),
    Undo(MessageId),
    Redo(MessageId),
    Purge(MessageId),
    /// What deleting the message takes with it and what comes back into force: the dialog's text.
    Preview(MessageId),
    CreateProject(String),
    CreatePerson(String),
    /// The notes before this one.
    LoadOlder(MessageId),
    /// The notes after this one: below a page the chat jumped to.
    LoadNewer(MessageId),
    /// The page from this instant on (the scroll bar let go there), or the newest page (`None`):
    /// `Event::Jumped`.
    Jump(Option<chrono::DateTime<chrono::Utc>>),
    /// The thumbnails of the images saved with these sha256.
    Thumbs(Vec<String>),
    /// The image saved with this sha256, whole, for the viewer.
    Image(String),
    /// What the `#` and `@` list offers, with the projects already marked in the field.
    LoadSource(Vec<String>),
    /// Looks for the model, if it has not found it yet, and retries the ones left without an answer
    /// from it (unavailable or took too long), at most `MAX_RETRIES` times each per session. Runs
    /// at start; the window asks every 60 s. Done by the structuring thread.
    RetryStalled,
    /// The whole chat: messages, sidebar and the `#` and `@` list. Looks for the model again, if it
    /// has not found it yet.
    Reload,
    /// "Tentar agora" on the no-network banner: the ones left without a model answer all go back to
    /// the queue, even those already tried `MAX_RETRIES` times. `Done` when the round ends.
    RetryNow,
    /// Reads issues and PRs of the linked repositories (read only), on the read thread. Only the
    /// window asks: on open, every 15 minutes and on the status line's "Tentar".
    ReadHost,
    /// Reads these issues and PRs alone (read only), on the read thread, then wakes the organizer:
    /// a saved note cites them and they are not in the cache. Sent by the saving thread.
    ReadItems(MessageId, Vec<ibid_core::host::ItemRef>),
    /// This project's page (`Event::Project`), with the rows it shows.
    Project(EntityId, PageWant),
    /// The page for "Notas sem projeto"; no page if the reserved project does not exist yet.
    Inbox(PageWant),
    /// What settings show (`Event::Settings`).
    Settings,
    /// Looks for the installed model programs (`Event::Installed`), in a separate task: a slow
    /// `--version` does not delay saving a note.
    Detect,
    /// «Verificar de novo»: as `Detect`, but each program runs `--version` again, without the
    /// answers shared from a recent search.
    DetectAgain,
    /// Saves the model program; the structuring thread swaps before the next note.
    SaveProvider(String),
    /// Saves the model; the structuring thread swaps before the next note.
    SaveModel(String),
    /// Saves the guidance; `None` goes back to ibid's own.
    SaveGuidance(Option<String>),
    /// Saves where an item opens (beside or as a page).
    SaveItemOpening(ibid_core::usecases::ItemOpening),
    /// Remembers that a group of the project page is closed (`true`) or open, for every project.
    SaveCollapsed(PageGroup, bool),
    /// Remembers that the person hid the sidebar of the wide window (`true`) or showed it.
    SaveSidebarHidden(bool),
    /// Remembers how project pages list their items (by kind or by date).
    SavePageOrder(ibid_core::usecases::PageOrder),
    /// Remembers the content column's width (`None`: back to the default).
    SaveContentWidth(Option<u32>),
    /// Remembers the window's theme: the system's, light or dark.
    SaveTheme(ibid_core::usecases::ThemeChoice),
    /// «Cancelar»: cuts the model call if this is the note being structured. Done by the handle
    /// itself (`Worker::send`), without waiting in the queue.
    Cancel(MessageId),
    /// The first launch: with no program saved, picks Claude Code if it is installed
    /// (`Event::FirstRun`); with one saved, nothing.
    FirstRun,
    /// The palette's search (`Event::Found`), on the search thread: of those that arrive during a
    /// search, only the newest runs.
    Find(PaletteQuery),
    /// Moves the item `claim` from `from` to `to` (`Event::Moved`); with `MoveTo::New`, creates the
    /// project first. An item that changed since the list opened is not moved.
    Move {
        claim: ClaimId,
        from: EntityId,
        to: MoveTo,
    },
    /// «Desfazer» after moving: retracts the moved copy, and the item is back in force where it
    /// was.
    UndoItem(ClaimId),
    /// Rewrites the item's text by hand (`Event::Edited`); an item no longer current is not edited.
    Edit {
        claim: ClaimId,
        text: String,
    },
    /// The repositories the account reads, for «Novo projeto» or to link to this project
    /// (`Event::Repos`), on the read thread. Only when the person asks. The account: None = the
    /// active one, and `Event::Accounts` comes first when `gh` has more than one.
    Repos(Option<EntityId>, Option<String>),
    /// One project per repository, in the marked order, each one read (`Event::Imported`), on the
    /// read thread.
    Import(Vec<RepoRef>, Vias),
    /// Links the repositories `repos` to the project and reads it, and unlinks the `unlink` ones
    /// from it (one row in ibid's database, nothing on GitHub) (`Event::Linked`), on the read
    /// thread.
    Link {
        project: EntityId,
        repos: Vec<RepoRef>,
        unlink: Vec<RepoRef>,
        accounts: Vias,
    },
    /// The item's panel (`Event::Item`).
    Item(ClaimId),
    /// The groups of «Pendências» (`Event::Todo`), read on the search thread: it reads every project,
    /// and saving a note does not wait for it.
    Todo(ibid_core::usecases::TodoWant),
    /// What «Excluídos» lists (`Event::Deleted`): its page and the sidebar's count.
    Deleted,
    /// An action of the item's panel, through its use case («Mover» goes through the project list).
    ItemAct(ClaimId, ItemAction),
    /// Saves the colour of the project's icon (`Done` or `Failed`).
    ProjectColor(EntityId, ProjectColor),
    /// Renames the project (`Done` or `Failed` with `JobError::Project`).
    RenameProject(EntityId, String),
    /// «Excluir projeto»: the project and its items to «Excluídos» (`Done` or `Failed`).
    DeleteProject(EntityId),
    /// «Restaurar» (or «Desfazer») of an excluded project (`Done` or `Failed`).
    RestoreProject(EntityId),
    /// «Renomear e restaurar» in «Excluídos» (`Done` or `Failed` with `JobError::ProjectTrash`).
    RenameAndRestoreProject(EntityId, String),
}

/// Where «Mover» takes the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveTo {
    Project(EntityId),
    /// "Notas sem projeto": the worker finds the reserved project (the window does not know its
    /// id).
    Inbox,
    /// «Criar o projeto»: the person creates the project with this name, and the item goes to it.
    New(String),
}

impl Job {
    /// A project page's read: a newer one makes it useless.
    fn page(&self) -> bool {
        matches!(self, Job::Project(..) | Job::Inbox(_))
    }

    /// Only reads the database (or only wakes whoever structures notes): on close, it is not done.
    fn reads(&self) -> bool {
        matches!(
            self,
            Job::Reload
                | Job::LoadOlder(_)
                | Job::LoadNewer(_)
                | Job::Jump(_)
                | Job::LoadSource(_)
                | Job::Thumbs(_)
                | Job::Image(_)
                | Job::Preview(_)
                | Job::RetryStalled
                | Job::RetryNow
                | Job::ReadHost
                | Job::Project(..)
                | Job::Inbox(_)
                | Job::Settings
                | Job::Detect
                | Job::DetectAgain
                | Job::FirstRun
                | Job::Find(_)
                | Job::Repos(..)
                | Job::Item(_)
                | Job::Deleted
                | Job::Todo(_)
        )
    }

    /// Requested by the window alone, not by the person: finishing well does not clear the error
    /// line.
    fn background(&self) -> bool {
        matches!(
            self,
            Job::LoadSource(_)
                | Job::RetryStalled
                | Job::RetryNow
                | Job::Reload
                | Job::LoadOlder(_)
                | Job::LoadNewer(_)
                | Job::Jump(_)
                | Job::Thumbs(_)
                | Job::Image(_)
                | Job::Project(..)
                | Job::Inbox(_)
                | Job::Settings
                | Job::Detect
                | Job::DetectAgain
                | Job::FirstRun
                | Job::Item(_)
                | Job::Deleted
                | Job::Todo(_)
                // The saved settings answer with `Saved`.
                | Job::SaveProvider(_)
                | Job::SaveModel(_)
                | Job::SaveGuidance(_)
                | Job::SaveItemOpening(_)
                // The window already shows the choice.
                | Job::SaveCollapsed(..)
                | Job::SaveSidebarHidden(_)
                | Job::SavePageOrder(_)
                | Job::SaveContentWidth(_)
                | Job::SaveTheme(_)
        )
    }
}

/// Which setting was saved, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Provider,
    Model,
    Guidance,
    ItemOpening,
}

/// The number the window receives when asking for a job; the answers say which request they answer.
pub type Seq = u64;

/// The worker has already stopped (the app is closing): the request was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone;

/// What the worker tells the window.
pub enum Event {
    Loaded(Box<Chat>),
    /// Whoever structures notes: the program (`claude`…) or none, and then the notes stay "Na
    /// fila".
    Model(Option<String>),
    /// The request's note was saved; it comes before any model call.
    Captured(Seq, Card),
    /// The model started structuring this message.
    Started(MessageId),
    /// The note has images and the model that structured it does not read images: comes before
    /// `Finished`.
    ImagesNotRead(MessageId),
    /// The thumbnail of the image saved with this sha256; `None` if it could not be drawn.
    Thumb(String, Option<rune::Pixels>),
    /// The whole image of this sha256, for the viewer; `None` if it could not be read or drawn.
    Picture(String, Option<rune::Pixels>),
    /// Finished (structured or not), and how long it took.
    Finished(Card, Duration),
    /// The note changed for another reason (retry, answer, undo).
    Changed(Card),
    Removed(MessageId),
    /// The preview of deleting this message.
    Preview(MessageId, PurgePreview),
    Older(Vec<Card>),
    /// The later messages, below a page in the past.
    Newer(Vec<Card>),
    /// The page the chat jumped to, in place of the loaded ones.
    Jumped(Box<crate::load::Page>),
    /// Notes per day over the whole history, after a note was saved or deleted.
    Days(Vec<ibid_core::history::DayCount>),
    /// What «Excluídos» lists, newest first.
    Deleted(Seq, Vec<ibid_core::deleted::Deleted>),
    /// The groups of «Pendências»; `None`: the database did not answer.
    Todo(Seq, Option<Vec<ibid_core::usecases::TodoSection>>),
    /// The open ones of "Notas sem projeto" and the projects.
    Sidebar(usize, Vec<SidebarRow>),
    /// The sidebar lines of the projects a newly organized note touched, and the inbox's open
    /// count when it is one of them: the window keeps the other lines.
    SidebarRows(Option<usize>, Vec<SidebarRow>),
    /// The questions still open, oldest first, after a change that may open or close one.
    Questions(Vec<ibid_core::model::Question>),
    Source(MentionSource),
    /// The project or person of "Criar" exists now.
    Created(Offer),
    /// A request from the person finished well (background ones, `Job::background`, do not count).
    Done(Seq),
    /// The request failed; `None` when it did not come from a request (whoever structures notes
    /// stopped).
    Failed(Option<Seq>, JobError),
    /// How whoever structures notes is doing; reported when it changes.
    Provider(ProviderHealth),
    /// How the GitHub read is doing: `Reading` at the start, and one of the others when each
    /// `ReadHost` request finishes.
    Host(HostHealth),
    /// Items that closed in this read and the messages with items in force that cite them and that
    /// may have gone stale.
    Stale(Vec<(HostItem, Vec<MessageId>)>),
    /// The request's page; `None` if the project does not exist (or there is no "Notas sem projeto"
    /// yet).
    Project(Seq, Option<Box<ProjectPage>>),
    /// What settings show, from the `Job::Settings` request.
    Settings(Seq, Box<SettingsData>),
    /// The model programs: always the three, in the order of `installed_in`.
    Installed(Vec<Installed>),
    /// The request's setting was saved.
    Saved(Seq, Setting),
    /// What the first launch decided.
    FirstRun(FirstRun),
    /// The first launch decided nothing: a program was already saved, or the database did not
    /// answer or did not save.
    FirstRunSkipped,
    /// What the request's search found.
    Found(Seq, Box<Found>),
    /// The item `was` was moved; `now` is the copy in the new project (what «Desfazer» retracts).
    Moved {
        seq: Seq,
        was: ClaimId,
        now: ClaimId,
    },
    /// The item `was` was edited; `now` is the new item (what «Desfazer» retracts).
    Edited {
        seq: Seq,
        was: ClaimId,
        now: ClaimId,
    },
    /// The accounts signed in to `gh`, when there is more than one, before the list of the request.
    Accounts(Seq, Vec<HostAccount>),
    /// The request's repository list; without `gh`, also the answer to `Import` and `Link`.
    Repos(Seq, Result<Vec<RepoRow>, ReposError>),
    /// The projects created (id and name, in the marked order) and the repositories that did not
    /// become a project, and why.
    Imported {
        seq: Seq,
        made: Vec<(EntityId, String)>,
        not_made: Vec<(RepoRef, ImportError)>,
    },
    /// The repositories that were not linked, and why (empty: all of them).
    Linked {
        seq: Seq,
        not_linked: Vec<(RepoRef, ImportError)>,
        /// What the project's read read; `failed`: linked but not read (the link stays).
        read: crate::health::ProjectRead,
    },
    /// The request's item panel; `None` if the item no longer exists (the note was deleted).
    Item(Seq, Option<Box<ItemPage>>),
}

/// Why the repository list did not come.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReposError {
    /// Without the `gh` program.
    NoGh,
    /// GitHub did not list; the rows are the request's project's linked repositories, which can
    /// still be unlinked.
    Host(HostError, Vec<RepoRow>),
    Store,
}

/// Why a job failed. The text for the person lives in `i18n`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobError {
    /// The note was not saved (also if the job broke earlier): the text goes back to the field.
    Note,
    /// Saved, but reading it back failed.
    NotShown,
    Project(NameError),
    Person(NameError),
    /// The earlier messages did not come.
    Older,
    Undo(UndoError),
    Store(StoreError),
    /// An error in ibid itself in the middle of the job; the worker carries on.
    Panicked,
    /// The setting was not saved: the database did not answer, or the program (or the model) is no
    /// good.
    Setting(Setting),
    /// The item was not moved.
    Move(MoveError),
    /// «Desfazer» of an item (or another action of the item's panel) was not done.
    Item(ItemError),
    /// The item's new text was not saved.
    Edit(EditError),
    /// The project was not excluded or restored.
    ProjectTrash(ProjectTrashError),
    /// The icon's colour was not changed, for a reason other than the database (that is `Store`).
    Color(ColorError),
}

/// How many recent messages `RetryStalled` looks at.
// shortcut: the Store cannot list by state; it looks only at the last 200. With a per-state query
// on the port, it would look at all of them.
const RETRY_SCAN: usize = 200;

/// What the jobs use: `SqliteStore` and the model configured in the app, `MemStore` and a fake
/// model in tests.
pub trait Backend: Send + Sync + 'static {
    type Store: Store + Repos;
    type Model: Structurer;
    type Clock: Clock;
    type Host: CodeHost;
    fn store(&self) -> &Self::Store;
    fn clock(&self) -> &Self::Clock;
    /// Looks for the configured model (it may run `--version`); only the structuring thread calls
    /// it. `None`: the notes stay saved, "Na fila", and the next search reads everything again.
    /// `cancel` cuts the ongoing call of the model found.
    fn find_model(&self, cancel: &Cancel) -> Option<Self::Model>;
    /// The provider in the settings (`claude`): with no model found, says whether it still needs
    /// configuring or installing, and which.
    fn configured_provider(&self) -> Option<String>;
    /// The `gh` (only the read thread calls it); `None` without it. `cancel` cuts the ongoing read.
    fn find_host(&self, cancel: &Cancel) -> Option<Self::Host>;
    /// The model programs: all three, found or not (it may run `--version`, up to 10 s each); never
    /// on the saving thread nor on the window's.
    fn installed(&self) -> Vec<Installed>;
    /// Drops the `--version` answers kept from recent searches: the next `installed` runs each
    /// program again. Nothing to drop by default.
    fn forget_versions(&self) {}
    /// The size of the notes file; `None` if it could not be read.
    fn db_bytes(&self) -> Option<u64>;
}

type Report = Arc<dyn Fn(Event) + Send + Sync>;

/// The structuring in progress: the note that is with the model and the flag that cuts the call.
#[derive(Default)]
struct Running {
    current: Mutex<Option<MessageId>>,
    model: Cancel,
}

/// Notes whose cited issues and PRs the read thread is reading: the organizer leaves such a note
/// waiting until its read ends, for `HOLD` at most, so a slow or stuck `gh` never keeps it from the
/// model. Set on the saving thread's turn, before the organizer can pick the note.
#[derive(Default)]
struct Held(Mutex<Vec<(MessageId, Instant)>>);

/// How long a note waits for its cited items at most.
const HOLD: Duration = Duration::from_secs(30);

impl Held {
    fn list(&self) -> std::sync::MutexGuard<'_, Vec<(MessageId, Instant)>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn hold(&self, id: MessageId) {
        self.list().push((id, Instant::now()));
    }

    fn release(&self, id: MessageId) {
        self.list().retain(|(m, _)| *m != id);
    }

    fn holds(&self, id: MessageId) -> bool {
        self.list()
            .iter()
            .any(|(m, at)| *m == id && at.elapsed() < HOLD)
    }
}

/// How long closing waits, after cutting, for the model and `gh` to exit (the process group is
/// killed within 10 ms). The whole close has `QUIT_WAIT` as its ceiling.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// A whole short job, or the choice of the next one to structure: the window always hears
/// `Captured` or `Changed` of a message before its `Started`.
type Turn = Arc<Mutex<()>>;

fn take(turn: &Mutex<()>) -> std::sync::MutexGuard<'_, ()> {
    turn.lock().unwrap_or_else(|e| e.into_inner())
}

/// What wakes the structuring thread.
enum Poke {
    /// There is something to structure (or the model to look for again).
    Organize,
    /// Also retry the ones left without a model answer.
    Stalled,
    /// The person asked ("Tentar agora"): retries all of them and reports `Done` for this request.
    Now(Seq),
}

pub struct Worker {
    jobs: Sender<(Seq, Job)>,
    /// The thread that reads GitHub.
    reads: Sender<(Seq, Job)>,
    /// The search thread.
    finds: Sender<(Seq, Job)>,
    next: AtomicU64,
    /// The saving thread: on close, waits for it to write the notes already requested.
    quick: Option<JoinHandle<()>>,
    /// Closing: the saving thread only writes the notes, without the other jobs.
    closing: Arc<AtomicBool>,
    running: Arc<Running>,
    /// Cuts the ongoing GitHub read; only on close.
    host_cancel: Cancel,
    /// The read thread: on close, waits for it to exit (with the `gh` killed along with it).
    reader: Option<JoinHandle<()>>,
}

impl Worker {
    /// Starts the two threads. At start, whoever structures notes looks for the model, retries the
    /// ones left without an answer from it and structures what was left in the queue by a previous
    /// run.
    pub fn spawn<D: Backend>(
        deps: D,
        report: impl Fn(Event) + Send + Sync + 'static,
    ) -> std::io::Result<Worker> {
        let deps = Arc::new(deps);
        let report: Report = Arc::new(report);
        let (wake, woken) = channel::<Poke>();
        let (jobs, inbox) = channel::<(Seq, Job)>();
        let (reads, to_read) = channel::<(Seq, Job)>();
        let (finds, to_find) = channel::<(Seq, Job)>();
        let turn: Turn = Arc::default();
        let closing = Arc::new(AtomicBool::new(false));
        let running = Arc::new(Running::default());
        let host_cancel = Cancel::default();
        // A model setting changed: the structuring thread forgets the model before the next note.
        let forget = Arc::new(AtomicBool::new(false));
        let held = Arc::new(Held::default());
        let _ = wake.send(Poke::Stalled);
        let reader = {
            let (deps, report, cancel) = (deps.clone(), report.clone(), host_cancel.clone());
            let (turn, wake, held) = (turn.clone(), wake.clone(), held.clone());
            std::thread::Builder::new()
                .name("ibid-ler".into())
                .spawn(move || reader(&*deps, &report, to_read, &cancel, &turn, &wake, &held))?
        };
        {
            let (deps, report) = (deps.clone(), report.clone());
            std::thread::Builder::new()
                .name("ibid-buscar".into())
                .spawn(move || search::lane(&*deps, &report, to_find))?;
        }
        {
            let (deps, report, turn) = (deps.clone(), report.clone(), turn.clone());
            let (forget, running, closing) = (forget.clone(), running.clone(), closing.clone());
            let held = held.clone();
            std::thread::Builder::new()
                .name("ibid-organizar".into())
                .spawn(move || {
                    let lanes = organizer::Lanes {
                        turn: &turn,
                        forget: &forget,
                        running: &running,
                        closing: &closing,
                        held: &held,
                    };
                    organizer(&*deps, &report, woken, &lanes)
                })?;
        }
        let shut = closing.clone();
        let to_reader = reads.clone();
        // If this one does not start, `wake` drops with it and the structuring thread ends.
        let quick = std::thread::Builder::new()
            .name("ibid-guardar".into())
            .spawn(move || {
                let quick = Quick {
                    deps: &deps,
                    report: &report,
                    turn: &turn,
                    wake,
                    reads: to_reader,
                    held: &held,
                    closing: &shut,
                    forget: &forget,
                };
                let mut queue = std::collections::VecDeque::new();
                while let Some((seq, job)) = queue.pop_front().or_else(|| inbox.recv().ok()) {
                    queue.extend(inbox.try_iter());
                    // A page asked again before this one was read: only the newest is read, and
                    // this one is answered empty (the window drops it by its number).
                    if job.page() && queue.iter().any(|(_, j)| j.page()) {
                        (quick.report)(Event::Project(seq, None));
                        continue;
                    }
                    quick.run(seq, job);
                }
            })?;
        Ok(Worker {
            jobs,
            reads,
            finds,
            next: AtomicU64::new(1),
            quick: Some(quick),
            closing,
            running,
            host_cancel,
            reader: Some(reader),
        })
    }

    /// Asks for the job; returns the number that the answers to it carry.
    pub fn send(&self, job: Job) -> Result<Seq, Gone> {
        let seq = self.next.fetch_add(1, Ordering::Relaxed);
        let to = match job {
            Job::ReadHost
            | Job::ReadItems(..)
            | Job::Repos(..)
            | Job::Import(..)
            | Job::Link { .. } => &self.reads,
            Job::Cancel(id) => {
                self.cancel(id);
                return Ok(seq);
            }
            Job::Find(_) | Job::Todo(_) => &self.finds,
            _ => &self.jobs,
        };
        to.send((seq, job)).map(|_| seq).map_err(|_| Gone)
    }

    /// «Cancelar»: cuts the model call only if `id` is the note it is structuring right now; a note
    /// in the queue, or already structured, does not change.
    pub fn cancel(&self, id: MessageId) {
        let current = self
            .running
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if *current == Some(id) {
            self.running.model.cancel();
        }
    }

    /// On app close: cuts the model and the GitHub read (the process groups die), accepts no more
    /// requests, writes the notes already requested and waits for the saving thread to finish. The
    /// cut note stays in the queue and is structured the next time the app opens.
    pub fn close(self) {
        let Worker {
            jobs,
            reads,
            finds,
            quick,
            closing,
            running,
            host_cancel,
            reader,
            ..
        } = self;
        // On the structuring thread's turn: either the call has already started and is cut, or it
        // sees the close and does not start.
        {
            let _current = running.current.lock().unwrap_or_else(|e| e.into_inner());
            closing.store(true, Ordering::SeqCst);
            running.model.cancel();
        }
        host_cancel.cancel();
        drop(jobs);
        drop(reads);
        drop(finds);
        if let Some(quick) = quick {
            let _ = quick.join();
        }
        // No program is left behind: waits for the cut call to exit and the read thread to finish.
        let until = Instant::now() + STOP_WAIT;
        let busy = || {
            running
                .current
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some()
                || reader.as_ref().is_some_and(|r| !r.is_finished())
        };
        while busy() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
impl Worker {
    /// No threads: the requests stay in the returned channel, for the test to read.
    pub fn idle() -> (Worker, Receiver<(Seq, Job)>) {
        let (jobs, inbox) = channel();
        let w = Worker {
            reads: jobs.clone(),
            finds: jobs.clone(),
            jobs,
            next: AtomicU64::new(1),
            quick: None,
            closing: Arc::default(),
            running: Arc::default(),
            host_cancel: Cancel::default(),
            reader: None,
        };
        (w, inbox)
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cancel;
#[cfg(test)]
mod tests_color;
#[cfg(test)]
mod tests_item;
#[cfg(test)]
mod tests_move;
#[cfg(test)]
mod tests_repos;
#[cfg(test)]
mod tests_settings;
