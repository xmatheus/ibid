use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, FixedOffset, Utc};
use ibid_core::card::Card;
use ibid_core::host::HostItem;
use ibid_core::ids::{ClaimId, EntityId, MessageId};
use ibid_core::mentions::{MentionSource, Offers};
use ibid_core::usecases::NameError;
use ibid_core::usecases::{PurgePreview, SidebarRow};
use rune::{AppHandle, TextEdit};

use crate::attach::{Attached, Refused};
use crate::compose::{AppBackend, DataDir, Env, OpenError, db_path, open};
use crate::compose_text::Trigger;
use crate::health::{HostHealth, ProviderHealth};
use crate::i18n::{Lang, lang_from_env};
use crate::worker::{Job, JobError, Seq, Worker};

/// The first launch, with no program chosen: what was decided (the card above the empty chat says
/// so).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FirstRun {
    /// Claude Code was installed: it was chosen, with this model.
    Chosen { provider: String, model: String },
    /// No program that ibid uses was found.
    NoneInstalled,
}

pub enum Screen {
    /// The database did not open: full screen, no sidebar.
    Fatal(OpenError),
    /// The chat (`State::chat`).
    Chat,
    /// A project's page, or the one for "Notas sem projeto".
    Project(Box<crate::screens::project::ProjectScreen>),
    /// Settings: model, guidance, GitHub and data.
    Settings(Box<crate::screens::settings::SettingsScreen>),
    /// «Excluídos»: the deleted notes and items.
    Deleted(Box<crate::screens::deleted::DeletedScreen>),
    /// «Pendências»: the open tasks and questions of every project.
    Todo(Box<crate::screens::todo::TodoScreen>),
}

/// The guidance the person writes: the text matters more than the screen (leaving settings with a
/// change does not lose it); it only goes as far as closing the window.
#[derive(Default)]
pub struct Guidance {
    pub field: TextEdit,
    /// The saved text; `None`: ibid's own (`DEFAULT_GUIDANCE`).
    pub saved: Option<String>,
    pub status: GuidanceStatus,
    /// The saved text has already arrived from the database: before that, the empty field is not
    /// what is saved.
    pub loaded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GuidanceStatus {
    /// Same as the saved text.
    #[default]
    Same,
    /// Unsaved changes.
    Changed,
    /// The save request is still unanswered, with the text that was sent.
    Saving(Seq, String),
    /// Just saved.
    SavedNow,
    /// The database did not save it; the text stays in the field.
    NotSaved,
}

impl Screen {
    /// A screen with a sidebar and a compose field: the chat stays in force on it (notes being
    /// saved, clocks, banner, attachments). Only the database error screen is inert.
    pub fn live(&self) -> bool {
        !matches!(self, Screen::Fatal(_))
    }
}

/// The chat: holds for the whole session, whichever screen is showing.
#[derive(Default)]
pub struct Chat {
    pub shell: Shell,
    pub stream: Stream,
    pub composer: Composer,
}

/// What every screen shows: sidebar, banner, clocks, closing.
pub struct Shell {
    /// Open tasks and questions in "Notas sem projeto".
    pub inbox_open: usize,
    /// How many things «Excluídos» lists (notes and single items).
    pub deleted: usize,
    /// The tasks overdue and due today, beside «Pendências».
    pub todo: usize,
    pub projects: Vec<SidebarRow>,
    /// The model's questions still without an answer, oldest first.
    pub questions: Vec<ibid_core::model::Question>,
    /// The time of now for "Hoje" and "Ontem": the one from the read, replaced by the wall clock
    /// when the day changes.
    pub now: DateTime<Utc>,
    /// The frame clock at the last `poll`: counts the seconds of "Organizando".
    pub clock: f64,
    /// The person's time zone: hours and days of the stream.
    pub tz: FixedOffset,
    /// The program that structures notes (`claude`…), when known: names the missing answer.
    pub provider: Option<String>,
    /// Where an item opens (Configurações › Aparência), read at start; applied at once when chosen.
    pub item_opening: ibid_core::usecases::ItemOpening,
    /// The request that saved the last choice of `item_opening`: a chat read asked before it
    /// does not bring the old choice back.
    pub item_opening_asked: Option<crate::worker::Seq>,
    /// No program that structures notes: the notes stay saved, "Na fila".
    pub queued: bool,
    /// On the narrow window, the sidebar open on top of the chat.
    pub drawer: bool,
    /// The content column's maximum width the person dragged (`None`: `size::CONTENT`). Read at
    /// start; saved when a drag ends (`screens::width`).
    pub content_width: Option<f32>,
    /// The request that saved the last `content_width`: a chat read asked before it does not bring
    /// the old width back.
    pub content_width_asked: Option<crate::worker::Seq>,
    /// An edge of the content column is being dragged: the width it had when the drag began, to go
    /// back to if the drag is cancelled. Both lines show meanwhile.
    pub width_drag: Option<Option<f32>>,
    /// The person hid the sidebar: in the wide window its column goes and the strip's button
    /// brings it back (`State::sidebar_out`). Read from the database when the window opens, saved on
    /// each change.
    pub sidebar_hidden: bool,
    /// How project pages list their items, «Por tipo» or «Por data»: read before the first frame,
    /// saved on each change (guarded by `layout_asked`, like the sidebar).
    pub page_order: ibid_core::usecases::PageOrder,
    /// The window's theme, «Sistema», «Claro» or «Escuro»: read before the first frame, saved on
    /// each change (guarded by `layout_asked`, like the page order).
    pub theme: ibid_core::usecases::ThemeChoice,
    /// The last colour of the person's own applied to a project, as stored: the tenth swatch until
    /// this window applies another (`Colors::last_custom`).
    pub last_custom: Option<ibid_core::model::Rgb>,
    /// The request that saved the last layout choice (the sidebar or a closed group): a read asked
    /// before it does not bring the old choice back.
    pub layout_asked: Option<crate::worker::Seq>,
    /// The focus is inside the sidebar (the column or the drawer): `Ctrl B` takes it to the strip's
    /// button only then.
    pub in_sidebar: bool,
    /// The window is 960 or wider, as last laid out: `Ctrl B` hides the sidebar there and opens it
    /// on top below. `None` until the first layout pass: `Ctrl B` does nothing before it.
    pub wide: Option<bool>,
    /// The groups of the project page the person closed, the same on every project. Read from the
    /// database at start, saved on each change.
    pub collapsed: HashSet<ibid_core::project_page::PageGroup>,
    /// Who structures notes: decides the top banner and the "Na fila" of notes without an answer.
    pub health: ProviderHealth,
    /// The GitHub read: the sidebar's status line and the note in the `#` list.
    pub host: HostHealth,
    /// A read was requested and has not finished: the 15-minute request waits and "Tentar" stays
    /// disabled.
    pub host_asked: bool,
    /// When the last GitHub read that failed arrived (wall clock): «não respondeu às 14h20» in
    /// settings.
    pub host_failed_at: Option<DateTime<Utc>>,
    /// Items that closed in this session's reads and the messages that may have gone stale.
    pub stale: Vec<(HostItem, Vec<MessageId>)>,
    /// "Tentar agora" requested and still unanswered: the button stays disabled.
    pub retrying: Option<Seq>,
    /// When "Tentar agora" finished, if the network stayed down.
    pub retried_at: Option<DateTime<Utc>>,
    /// The wall-clock time, replaced every minute: "lidos há 2 min".
    pub wall: DateTime<Utc>,
    /// The person closed the window with notes still being saved: it closes when they finish.
    pub closing: bool,
    /// The chat has already been read from the database: before that there is no first-use screen.
    pub loaded: bool,
    /// The chat read request is still unanswered (the 60 s request asks again until it reads).
    pub reloading: Option<Seq>,
    /// The first chat read failed.
    pub load_failed: bool,
    /// The last failure of whoever structures notes, already stated on the error line.
    pub organizer_error: Option<JobError>,
}

/// The notes and what the person opened in them.
#[derive(Default)]
pub struct Stream {
    /// From oldest to newest.
    pub cards: Vec<Card>,
    /// There are messages older than `cards[0]` in the database.
    pub more_above: bool,
    /// There are messages newer than the last card: the chat jumped into the past.
    pub more_below: bool,
    /// How many messages are older than `cards[0]`: where the loaded page sits in the whole
    /// history (the scroll bar).
    pub older: usize,
    /// Notes per day over the whole history (the scroll bar).
    pub days: Vec<ibid_core::history::DayCount>,
    /// Old cards opened with a click on the compact line.
    pub expanded: HashSet<MessageId>,
    /// Long messages shown in full ("Mostrar tudo").
    pub full_text: HashSet<MessageId>,
    /// Cards with all items showing ("Mostrar mais").
    pub all_items: HashSet<MessageId>,
    /// The newest card, which opens by itself, closed by the person (Enter on the message).
    pub collapsed: HashSet<MessageId>,
    /// The note with focus (it or one of its controls): only its controls join the Tab order.
    pub focused: Option<MessageId>,
    /// The note that itself has focus (not one of its controls): Enter opens or closes the card.
    pub on_message: Option<MessageId>,
    /// The item of a card under the pointer, and the one with focus in it: «Mover de projeto»
    /// shows only on these.
    pub pointed: Option<(MessageId, ClaimId)>,
    pub focused_item: Option<(MessageId, ClaimId)>,
    /// The stream is far from the end: "Ir para a última" appears.
    pub far_from_bottom: bool,
    /// Reached the top and asked for the earlier messages; the worker fetches them.
    pub loading_older: bool,
    /// Reached the bottom of a page in the past and asked for the later messages.
    pub loading_newer: bool,
    /// The scroll bar over the whole history.
    pub bar: crate::screens::history::Bar,
    /// The ones the model is structuring, and when (frame clock) it started.
    pub started: HashMap<MessageId, f64>,
    /// The ones the person asked to cancel and whose end the worker has not yet reported.
    pub cancelling: HashSet<MessageId>,
    /// How long the model took with the ones structured in this session: the footer says "· 4 s".
    pub took: HashMap<MessageId, Duration>,
    /// The thumbnails of the messages' images, by sha256; `None` while the worker reads, or if it
    /// could not be drawn.
    pub thumbs: HashMap<String, Option<rune::Pixels>>,
    /// Messages with an image structured in this session by a model that does not read images.
    pub images_not_read: HashSet<MessageId>,
    /// The requests made from a card (answer, discard, undo, redo, delete), by number: one per
    /// message at a time, and each one's error shows under its card.
    pub acting: HashMap<Seq, (MessageId, Job)>,
    /// The last request of each card that failed, which one it was and why.
    pub card_errors: HashMap<MessageId, (Job, JobError)>,
    /// The text answers of the question cards, one per message: each stays until its answer is
    /// saved (or the message deleted), even with the field closed (Esc).
    pub drafts: BTreeMap<MessageId, Answering>,
    /// The "more" menu open, on which message.
    pub menu: Option<MessageId>,
    /// The delete-forever dialog, open.
    pub purge: Option<PurgeDialog>,
    /// Changes with every change in what the stream shows: the stream is rebuilt only when it
    /// changes, not on every key in the field.
    pub stream_rev: u64,
    /// «Ver no chat» of a note older than the loaded ones: the earlier ones are requested until it
    /// arrives, and then it gets focus.
    pub seeking: Option<MessageId>,
}

/// The compose field and everything waiting to be sent.
pub struct Composer {
    /// The field of each note sent and not yet saved, with the request number and the images, in
    /// order: it goes back to the field if it failed.
    pub sending: Vec<(Seq, TextEdit, Vec<Attached>)>,
    /// Where the notes that came back end, at the start of the field (bytes): the next one to come
    /// back goes after them and before what was typed.
    pub restored: usize,
    /// The compose field: the text, the cursor and the chosen marks.
    pub field: TextEdit,
    /// The `#` and `@` list for the `#` or `@` the cursor is writing.
    pub popup: Option<PopupState>,
    /// What the list offers: projects, issues and PRs from the cache, and people.
    pub source: MentionSource,
    /// The field could not save; the text stays in it.
    pub send_error: Option<SendError>,
    /// The images that go with the note, in the order they came in.
    pub attached: Vec<Attached>,
    /// The number of the last image requested (pasted, dropped or chosen): its order and its key.
    pub next_attached: u64,
    /// How many times something was pasted, dropped or chosen: the refusals of one same time are
    /// grouped.
    pub batch: u64,
    /// The last file that did not get in, and why.
    pub refused: Option<Refused>,
    /// A file is being dragged over the window.
    pub dropping: bool,
    /// Pasted files or images still being read: Enviar waits.
    pub reading: usize,
    /// Since when (frame clock) there has been a read: after 20 s, it can be cancelled.
    pub reading_since: Option<f64>,
    /// The cancelled reads: those numbered up to this one, when they arrive, do not get in.
    pub dropped_reads: u64,
    /// The file picker of "Anexar" is open.
    pub choosing: bool,
    /// The height of the GitHub note in the `#` list: past the ceiling, Page Up and Page Down
    /// scroll it.
    pub popup_note_h: f32,
}

/// The text answer to a question.
#[derive(Debug, Clone)]
pub struct Answering {
    pub field: TextEdit,
    /// The field is showing, in place of the options.
    pub open: bool,
}

/// The dialog for deleting a message forever (board 07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgeDialog {
    pub id: MessageId,
    /// What goes out with it and what comes back into force; `None` while the worker reads.
    pub preview: Option<PurgePreview>,
    /// The last request (read or delete) failed, which one it was and why; the message stays.
    pub error: Option<(Job, JobError)>,
}

/// The open list: for which `#` or `@`, what it offers and which option is chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopupState {
    pub at: Trigger,
    pub offers: Offers,
    pub selected: usize,
    /// The query for which Escape closed it: it stays closed until the query changes.
    pub closed_at: Option<String>,
}

/// What the field could not save, and why. The text for the person lives in `i18n`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendError {
    /// The note was not saved.
    Note,
    /// Saved, but reading it back failed: the stream does not show the note yet.
    NotShown,
    /// "Criar o projeto" did not create it.
    Project(NameError),
    /// "Criar a pessoa" did not create it.
    Person(NameError),
    /// Other work was not done: the notes database did not answer.
    Store,
    /// An error in ibid itself interrupted the work.
    Internal,
}

impl Default for Shell {
    fn default() -> Self {
        Self {
            inbox_open: 0,
            deleted: 0,
            todo: 0,
            projects: Vec::new(),
            questions: Vec::new(),
            now: DateTime::UNIX_EPOCH,
            clock: 0.0,
            tz: FixedOffset::east_opt(0).expect("UTC"),
            provider: None,
            item_opening: Default::default(),
            item_opening_asked: None,
            queued: false,
            drawer: false,
            sidebar_hidden: false,
            page_order: Default::default(),
            theme: Default::default(),
            last_custom: None,
            content_width: None,
            content_width_asked: None,
            width_drag: None,
            layout_asked: None,
            in_sidebar: false,
            wide: None,
            collapsed: HashSet::new(),
            health: ProviderHealth::Ready,
            host: HostHealth::NotYet,
            host_asked: false,
            host_failed_at: None,
            stale: Vec::new(),
            retrying: None,
            retried_at: None,
            wall: DateTime::UNIX_EPOCH,
            closing: false,
            loaded: false,
            reloading: None,
            load_failed: false,
            organizer_error: None,
        }
    }
}

impl Default for Composer {
    fn default() -> Self {
        Self {
            sending: Vec::new(),
            restored: 0,
            // Board 02: the field is already focused when the chat opens.
            field: {
                let mut f = TextEdit::new("").rich();
                f.focused = true;
                f
            },
            popup: None,
            source: MentionSource::default(),
            send_error: None,
            attached: Vec::new(),
            next_attached: 0,
            batch: 0,
            refused: None,
            dropping: false,
            reading: 0,
            reading_since: None,
            dropped_reads: 0,
            choosing: false,
            popup_note_h: 0.0,
        }
    }
}

pub struct State {
    pub screen: Screen,
    pub chat: Chat,
    pub lang: Lang,
    /// The database file, when known: "Tentar de novo" reopens this one, "Abrir a pasta" opens its
    /// folder.
    pub db: Option<PathBuf>,
    /// Opens a folder in the file manager and says whether it managed to start; tests swap it for
    /// one that only records.
    pub open_folder: fn(&Path) -> bool,
    /// Opens an address in the browser (`xdg-open`) and says whether it managed to start; tests and
    /// scenes swap it for one that only records.
    pub open_url: fn(&str) -> bool,
    /// The last attempt to open the folder did not start: the screen shows where it is.
    pub folder_failed: bool,
    /// Reads the environment (`IBID_DB`, `HOME`…); tests swap it for one that does not touch the
    /// real one.
    pub env: Box<Env>,
    /// The system data folder (`dirs::data_dir`); tests swap it for a temporary one or none.
    pub data_dir: DataDir,
    pub handle: Option<AppHandle<State>>,
    /// Whoever saves and structures notes, off the window thread; `None` with no database (scenes
    /// and screen tests).
    pub worker: Option<Worker>,
    /// When (frame clock) to ask again for the ones left without a model answer.
    pub retry_at: Option<f64>,
    /// The page requests still unanswered: a failure of one of them never becomes an error in the
    /// field.
    pub page_asks: std::collections::BTreeSet<crate::worker::Seq>,
    /// When (frame clock) to read GitHub again; the first frame reads.
    pub host_at: Option<f64>,
    /// The wall-clock time, for "Hoje" and "Ontem" after suspending; `None` in the tools and screen
    /// tests, which stay on the chat's day.
    pub now: Option<Box<dyn Fn() -> DateTime<Utc>>>,
    /// The settings read and what the person does with them, in force on any screen.
    pub settings: crate::screens::settings::Settings,
    /// Puts a text (of the block with the given key) on the clipboard. Says right away whether it
    /// accepted, or `None` if the answer arrives later (`clip::done`); tests and scenes swap it for
    /// one that only records.
    pub copy: fn(&mut rune::Tx, &str, &str) -> Option<bool>,
    /// The command block copied right now.
    pub copied: Option<crate::clip::Copied>,
    /// The search (`Ctrl K`) open on top of the screen.
    pub palette: Option<crate::screens::palette::Palette>,
    /// What was opened by the search in this session, newest first, at most 5.
    pub recent: Vec<Recent>,
    /// The searches requested and still unanswered: a failure of one of them never becomes an error
    /// in the field.
    pub finds: std::collections::BTreeSet<Seq>,
    /// The project list open over an item («escolher projeto» / «Mover»).
    pub picker: Option<crate::screens::picker::Picker>,
    /// The 8 s after moving an item: the «Desfazer» in place of the link.
    pub moved: Option<crate::screens::picker::Moved>,
    /// «Novo projeto» or «Vincular repositórios», open on top of the screen.
    pub new_project: Option<crate::screens::new_project::NewProject>,
    /// The dialog's requests still unanswered (even with it closed): the answer to one of them
    /// never becomes an error in the field.
    pub new_project_asks: std::collections::BTreeSet<Seq>,
    /// The panel of the item open beside the screen (or on top, on the narrow window).
    pub panel: Option<crate::screens::item::ItemPanel>,
    /// The image viewer open over the window.
    pub viewer: Option<crate::screens::viewer::Viewer>,
    /// The colour popover of a project's icon and the colours asked to be saved.
    pub colors: crate::screens::color::Colors,
    /// Renaming, excluding and restoring whole projects: the requests and the 8 s after excluding.
    pub projects: crate::screens::project_acts::ProjectActs,
    /// Completing tasks from their rows.
    pub completing: crate::screens::complete::Completing,
}

impl State {
    /// The narrow layout (item panel on top, short page head): below 960.
    pub fn narrow(&self, width: f32) -> bool {
        width < crate::theme::size::NARROW
    }

    /// The sidebar's column is not in view and the top strip takes its place: the narrow window, or
    /// the wide one with the sidebar the person hid. The content keeps its own layout (`narrow`).
    pub fn sidebar_out(&self, width: f32) -> bool {
        self.narrow(width) || self.chat.shell.sidebar_hidden
    }
}

/// Something opened by the search: it comes back in the «Recentes» section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recent {
    Project(EntityId, String),
    Person(EntityId, String),
    /// The item as the search found it: the text, the kind, its projects and its message.
    Item(Box<ibid_core::card::CardLine>),
}

/// After this many seconds, "Organizando" becomes "Ainda organizando".
pub const STILL_AFTER: f64 = 10.0;

/// The starting state. With a Rune tool option (`--snap`, `--scene`, `--tree`…) it opens no
/// database and does not start the worker: the scenes build the screen they want.
pub fn start(
    tooling: bool,
    env: Box<Env>,
    data_dir: DataDir,
    open_folder: fn(&Path) -> bool,
    open_url: fn(&str) -> bool,
    handle: Option<AppHandle<State>>,
) -> State {
    let lang = lang_from_env(|k| env(k).and_then(|v| v.into_string().ok()));
    let mut s = State {
        screen: Screen::Chat,
        chat: Chat::default(),
        lang,
        db: None,
        open_folder,
        open_url,
        folder_failed: false,
        env,
        data_dir,
        handle,
        worker: None,
        retry_at: None,
        page_asks: Default::default(),
        host_at: None,
        now: (!tooling).then(|| Box::new(Utc::now) as Box<dyn Fn() -> DateTime<Utc>>),
        settings: Default::default(),
        // In the tools (snapshots, scenes), nothing goes to the clipboard.
        copy: if tooling {
            |_, _, _| None
        } else {
            crate::clip::system
        },
        copied: None,
        palette: None,
        recent: Vec::new(),
        finds: Default::default(),
        picker: None,
        moved: None,
        new_project: None,
        new_project_asks: Default::default(),
        colors: Default::default(),
        projects: Default::default(),
        completing: Default::default(),
        panel: None,
        viewer: None,
    };
    if !tooling {
        open_chat(&mut s);
    }
    s
}

/// The system file manager; a thread waits for it so it does not leave a zombie.
pub fn system_open_folder(dir: &Path) -> bool {
    xdg_open(dir.as_os_str())
}

/// The system browser, with the address of a GitHub page (opening writes nothing there).
pub fn system_open_url(url: &str) -> bool {
    xdg_open(std::ffi::OsStr::new(url))
}

fn xdg_open(arg: &std::ffi::OsStr) -> bool {
    match std::process::Command::new("xdg-open").arg(arg).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

/// Opens the database `s.db` (or the one `db_path` points to, storing it in `s.db`) and shows the
/// chat or the error. With the window, starts the worker and asks it for the chat; without its
/// threads, the error screen. The only database reads on the window thread: opening the file and
/// the three stored layout choices (`load::layout`), so the first frame already draws the layout the
/// person left.
pub fn open_chat(s: &mut State) {
    let path = match &s.db {
        Some(p) => Ok(p.clone()),
        None => db_path(&*s.env, s.data_dir),
    };
    let opened = path.and_then(|p| {
        let opened = open(&p);
        s.db = Some(p);
        opened
    });
    match opened {
        Ok(deps) => {
            s.screen = Screen::Chat;
            s.chat = Chat::default();
            crate::load::layout(&mut s.chat.shell, &*deps.store);
            if let Some(h) = &s.handle {
                match Worker::spawn(
                    AppBackend::new(deps, &*s.env),
                    crate::events::report_to(h.clone()),
                ) {
                    Ok(worker) => {
                        s.chat.shell.reloading = worker.send(Job::Reload).ok();
                        s.worker = Some(worker);
                    }
                    Err(e) => {
                        s.screen = Screen::Fatal(OpenError::Other {
                            path: s.db.clone().unwrap_or_default(),
                            detail: e.to_string(),
                        })
                    }
                }
            }
        }
        Err(e) => s.screen = Screen::Fatal(e),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn tooling_opens_no_database_and_reads_no_database_variable() {
        let asked = Rc::new(RefCell::new(Vec::<String>::new()));
        let a = asked.clone();
        let s = start(
            true,
            Box::new(move |k| {
                a.borrow_mut().push(k.to_owned());
                (k == "LANG").then(|| "pt_BR.UTF-8".into())
            }),
            || panic!("with a tool option it does not look for the data folder"),
            |_| true,
            |_| true,
            None,
        );
        assert!(matches!(&s.screen, Screen::Chat));
        assert!(s.worker.is_none(), "and no worker either");
        assert!(s.db.is_none());
        assert_eq!(s.lang, Lang::Pt);
        let asked = asked.borrow();
        assert!(
            !asked
                .iter()
                .any(|k| ["IBID_DB", "HOME", "XDG_DATA_HOME"].contains(&k.as_str())),
            "{asked:?}"
        );
    }

    #[test]
    fn a_normal_start_opens_the_database_the_environment_names() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("notas de migração.db");
        let d = db.clone();
        let s = start(
            false,
            Box::new(move |k| (k == "IBID_DB").then(|| d.clone().into())),
            || None,
            |_| true,
            |_| true,
            None,
        );
        assert!(matches!(&s.screen, Screen::Chat));
        assert_eq!(s.db.as_deref(), Some(db.as_path()));
        assert!(db.exists(), "the database was opened and created");
    }

    /// The layout the person chose is in the state when the window draws its first frame, not
    /// after the first read: no frame shows the sidebar that is about to go.
    #[test]
    fn a_normal_start_has_the_stored_layout_before_the_first_read() {
        use ibid_core::project_page::PageGroup;
        use ibid_core::testing::FixedClock;
        use ibid_core::usecases::{
            ItemOpening, PageOrder, save_collapsed, save_item_opening, save_page_order,
            save_sidebar_hidden,
        };
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("notas de migração.db");
        {
            let store = ibid_store_sqlite::SqliteStore::open(&db).unwrap();
            let clock = FixedClock::at("2026-12-20T10:00:00Z");
            pollster::block_on(async {
                save_sidebar_hidden(&store, &clock, true).await.unwrap();
                save_collapsed(&store, &clock, PageGroup::Host, true)
                    .await
                    .unwrap();
                save_item_opening(&store, &clock, ItemOpening::Page)
                    .await
                    .unwrap();
                save_page_order(&store, &clock, PageOrder::ByDate)
                    .await
                    .unwrap();
                let p = ibid_core::usecases::create_project(&store, &clock, "migração")
                    .await
                    .unwrap();
                ibid_core::usecases::set_project_color(
                    &store,
                    &clock,
                    p,
                    ibid_core::model::ProjectColor::Custom(MADE),
                )
                .await
                .unwrap();
            });
        }
        let d = db.clone();
        let s = start(
            false,
            Box::new(move |k| (k == "IBID_DB").then(|| d.clone().into())),
            || None,
            |_| true,
            |_| true,
            None,
        );
        let shell = &s.chat.shell;
        assert!(!shell.loaded, "no read has arrived");
        assert!(shell.sidebar_hidden, "the sidebar starts hidden");
        assert!(shell.collapsed.contains(&PageGroup::Host));
        assert_eq!(shell.item_opening, ItemOpening::Page);
        assert_eq!(shell.page_order, PageOrder::ByDate);
        // The tenth swatch of any project offers the last colour of the person's own.
        let other = ibid_core::ids::EntityId::new(chrono::Utc::now());
        assert_eq!(crate::screens::color::tenth(&s, other), Some(MADE));
    }

    const MADE: ibid_core::model::Rgb = ibid_core::model::Rgb::new(0x3A, 0x7B, 0xD5);
}
