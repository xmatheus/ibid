//! Board 03: the database does not open. Full screen, no sidebar.

use std::path::{Path, PathBuf};

use rune::{El, Tx, col, row, text};

use super::parts::{Button, Kind, Size, Tag, command, tag};
use crate::compose::OpenError;
use crate::i18n::T;
use crate::state::{State, open_chat};
use crate::theme::{Theme, size, space, type_};

pub fn view(s: &State, e: &OpenError, t: &Theme, tr: &T) -> El {
    let (sentence, detail) = explain(e, tr);
    let already_open = *e == OpenError::AlreadyOpen;
    let mut body = col()
        .key("fatal")
        .w_full()
        .max_w(size::EMPTY)
        .py(space::S32)
        // Another window holds the notes: nothing failed, so no «Erro» tag.
        .children(
            (!already_open)
                .then(|| tag(t, Tag::Danger, "fatal-tag", tr.error_tag().into()).self_start()),
        )
        .child(
            text(title(e, tr))
                .key("fatal-title")
                .font(type_::TITLE)
                .color(t.text)
                .wrap()
                .mt(space::S8),
        )
        .child(
            text(sentence)
                .key("fatal-body")
                .font(type_::BODY)
                .color(t.text_muted)
                .wrap()
                .mt(space::S8),
        );
    if let Some(path) = path_of(s, e) {
        body = body.child(mono(t, "fatal-path", shown(&path, s)));
    }
    if let Some(detail) = detail {
        body = body.child(mono(t, "fatal-detail", detail.to_owned()));
    }
    let mut actions = row()
        .key("fatal-actions")
        .flex_wrap()
        .gap(space::S8)
        .mt(space::S24);
    // Another window has the notes: closing this one is the only thing to do.
    if *e == OpenError::AlreadyOpen {
        let close = Button::new("fatal-close", tr.close_window())
            .kind(Kind::Primary)
            .size(Size::Md)
            .on_press(|_: &mut State, tx: &mut Tx| tx.request_quit())
            .el(t);
        return frame(body.child(actions.child(close)));
    }
    // Without a data folder, retrying never works: the screen has no primary button.
    if *e != OpenError::NoDataDir {
        actions = actions.child(
            Button::new("fatal-retry", tr.try_again())
                .kind(Kind::Primary)
                .size(Size::Md)
                .on_press(retry)
                .el(t),
        );
    }
    let folder = path_of(s, e).and_then(|p| p.parent().map(Path::to_path_buf));
    if let Some(dir) = folder.clone() {
        let opener = s.open_folder;
        actions = actions.child(
            Button::new("fatal-folder", tr.open_folder())
                .size(Size::Md)
                .on_press(move |s: &mut State| s.folder_failed = !opener(&dir))
                .el(t),
        );
    }
    let report = report(s, e, tr);
    actions = actions.child(
        Button::new("fatal-copy", tr.copy_error())
            .size(Size::Md)
            .on_press(move |_: &mut State, tx: &mut Tx| tx.copy(report.clone()))
            .el(t),
    );
    body = body.child(actions);
    if let (true, Some(dir)) = (s.folder_failed, folder) {
        body = body.child(
            text(tr.folder_not_opened(&dir.display().to_string()))
                .key("fatal-folder-error")
                .font(type_::SMALL)
                .color(t.text_muted)
                .wrap_anywhere()
                .selectable(true)
                .mt(space::S8),
        );
    }
    frame(body)
}

/// What failed; another window holding the notes is not a failure of the database.
fn title(e: &OpenError, tr: &T) -> &'static str {
    match e {
        OpenError::AlreadyOpen => tr.fatal_already_open_title(),
        _ => tr.fatal_title(),
    }
}

fn frame(body: El) -> El {
    col()
        .w_full()
        .h_full()
        .padding(space::S24)
        .center()
        .child(body)
}

/// The path and the SQLite line: commands to copy, in gray, breaking at any point.
fn mono(t: &Theme, key: &str, line: String) -> El {
    command(t, key, &line)
        .color(t.text_muted)
        .wrap_anywhere()
        .mt(space::S8)
}

/// The sentence for the person and, when there is one, the technical SQLite line.
fn explain<'a>(e: &'a OpenError, tr: &T) -> (&'static str, Option<&'a str>) {
    let (sentence, detail) = match e {
        OpenError::NoDataDir => (tr.fatal_no_data_dir(), None),
        OpenError::Newer => (tr.fatal_newer(), None),
        OpenError::NotADatabase { detail, .. } => {
            (tr.fatal_not_a_database(), Some(detail.as_str()))
        }
        OpenError::Other { detail, .. } => (tr.fatal_other(), Some(detail.as_str())),
        OpenError::AlreadyOpen => (tr.fatal_already_open(), None),
    };
    (sentence, detail.filter(|d| !d.is_empty()))
}

fn path_of(s: &State, e: &OpenError) -> Option<PathBuf> {
    match e {
        OpenError::NotADatabase { path, .. } | OpenError::Other { path, .. } => Some(path.clone()),
        OpenError::NoDataDir | OpenError::Newer => s.db.clone(),
        OpenError::AlreadyOpen => None,
    }
}

/// The path with `~` in place of the home folder, as on the board.
fn shown(path: &Path, s: &State) -> String {
    let home = (s.env)("HOME")
        .map(PathBuf::from)
        .filter(|h| h.is_absolute());
    match home.and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

/// What "Copiar o erro" puts on the clipboard: what the screen says, with the whole path.
fn report(s: &State, e: &OpenError, tr: &T) -> String {
    let (sentence, detail) = explain(e, tr);
    let path = path_of(s, e).map(|p| p.display().to_string());
    [Some(title(e, tr)), Some(sentence), path.as_deref(), detail]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
}

/// Opens the same file again (or looks for the path again, if even that was not known).
fn retry(s: &mut State) {
    open_chat(s);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use rune::{Key, KeyEvent, Mods};

    use rune::clipboard;

    use crate::app::MONO;
    use crate::compose::OpenError;
    use crate::state::Screen;
    use crate::testing::{click, el, rt, rt_in, state, text_of};
    use crate::theme::theme;

    fn broken_db() -> (tempfile::TempDir, std::path::PathBuf, crate::state::State) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ibid.db");
        std::fs::write(&path, "migração: não é só texto").unwrap();
        let mut s = state(Screen::Fatal(OpenError::NotADatabase {
            path: path.clone(),
            detail: "database disk image is malformed".into(),
        }));
        s.db = Some(path.clone());
        (dir, path, s)
    }

    #[test]
    fn not_a_database_shows_the_title_the_path_in_mono_the_detail_and_three_buttons() {
        let (_dir, path, s) = broken_db();
        let rt = rt(s);
        assert_eq!(text_of(&rt, "fatal-tag"), "Erro");
        assert_eq!(
            text_of(&rt, "fatal-title"),
            "Não foi possível abrir o banco de notas"
        );
        assert!(text_of(&rt, "fatal-body").starts_with("O arquivo existe, mas o SQLite"));
        assert_eq!(text_of(&rt, "fatal-path"), path.display().to_string());
        let family = |key| el(&rt, key).text_style.and_then(|s| s.family);
        assert_eq!(family("fatal-path").as_deref(), Some(MONO));
        assert_eq!(
            text_of(&rt, "fatal-detail"),
            "database disk image is malformed"
        );
        assert_eq!(family("fatal-detail").as_deref(), Some(MONO));
        assert_eq!(text_of(&rt, "fatal-retry"), "Tentar de novo");
        assert_eq!(text_of(&rt, "fatal-folder"), "Abrir a pasta");
        assert_eq!(text_of(&rt, "fatal-copy"), "Copiar o erro");
        let t = theme(false);
        assert_eq!(
            el(&rt, "fatal-retry").fill.hex(),
            t.primary.hex(),
            "only the first is the primary"
        );
        assert_eq!(
            el(&rt, "fatal-folder").border_color.map(|c| c.hex()),
            Some(t.border.hex())
        );
        assert_eq!(
            el(&rt, "fatal-copy").border_color.map(|c| c.hex()),
            Some(t.border.hex())
        );
        assert!(rt.find("sidebar").is_none(), "full screen, no sidebar");
    }

    /// Another window holds the notes: one sentence and one action, «Fechar», which closes this
    /// window. Nothing to retry, no folder, no error to copy.
    #[test]
    fn already_open_says_so_and_offers_only_to_close() {
        let mut rt = rt(state(Screen::Fatal(OpenError::AlreadyOpen)));
        // Its own true title, not «Não foi possível abrir o banco de notas», and no «Erro» tag.
        assert_eq!(
            text_of(&rt, "fatal-title"),
            "O ibid já está aberto em outra janela"
        );
        assert!(
            rt.find("fatal-tag").is_none(),
            "nothing failed: no error tag"
        );
        assert_eq!(
            text_of(&rt, "fatal-body"),
            "Feche esta janela e use a que já está aberta."
        );
        for k in ["fatal-retry", "fatal-folder", "fatal-copy", "fatal-path"] {
            assert!(rt.find(k).is_none(), "{k}");
        }
        assert_eq!(text_of(&rt, "fatal-close"), "Fechar");
        click(&mut rt, "fatal-close");
        // The headless runtime holds the request; the window's host carries it out.
        assert!(rt.core().has_quit_consent(), "«Fechar» asks to quit");
        let mut s = state(Screen::Fatal(OpenError::AlreadyOpen));
        s.lang = crate::i18n::Lang::En;
        let rt = rt_in(s, true);
        assert_eq!(
            text_of(&rt, "fatal-title"),
            "ibid is already open in another window"
        );
        assert_eq!(
            text_of(&rt, "fatal-body"),
            "Close this window and use the one already open."
        );
        assert_eq!(text_of(&rt, "fatal-close"), "Close");
    }

    #[test]
    fn try_again_opens_the_database_again_and_moves_to_the_chat_when_it_works() {
        let (_dir, path, s) = broken_db();
        let mut rt = rt(s);
        click(&mut rt, "fatal-retry");
        assert!(
            matches!(
                &rt.state.screen,
                Screen::Fatal(OpenError::NotADatabase { .. })
            ),
            "the file is still broken"
        );
        std::fs::remove_file(&path).unwrap();
        click(&mut rt, "fatal-retry");
        assert!(matches!(&rt.state.screen, Screen::Chat));
        assert!(rt.state.worker.is_some(), "the worker started");
        assert!(
            path.exists(),
            "the new database was created in the same place"
        );
        crate::testing::settle(&mut rt, "o chat lido", |rt| {
            rt.find("empty-title").is_some()
        });
    }

    #[test]
    fn enter_presses_the_focused_button() {
        let (_dir, path, s) = broken_db();
        let mut rt = rt(s);
        std::fs::remove_file(&path).unwrap();
        rt.key(KeyEvent {
            key: Key::Tab,
            mods: Mods::default(),
        });
        rt.frame(0.016);
        assert!(
            el(&rt, "fatal-retry").focused,
            "Tab reaches «Tentar de novo»"
        );
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(0.016);
        assert!(
            matches!(&rt.state.screen, Screen::Chat),
            "Enter tried again"
        );
    }

    #[test]
    fn try_again_reads_only_the_injected_environment() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("ação.db");
        let asked = Rc::new(RefCell::new(Vec::<String>::new()));
        let mut s = state(Screen::Fatal(OpenError::Newer));
        let (a, d) = (asked.clone(), db.clone());
        s.env = Box::new(move |k| {
            a.borrow_mut().push(k.to_owned());
            (k == "IBID_DB").then(|| d.clone().into())
        });
        let mut rt = rt(s);
        click(&mut rt, "fatal-retry");
        assert!(
            asked.borrow().contains(&"IBID_DB".to_owned()),
            "{:?}",
            asked.borrow()
        );
        assert!(matches!(&rt.state.screen, Screen::Chat));
        assert!(db.exists(), "opened the test environment's database");
        assert_eq!(rt.state.db.as_deref(), Some(db.as_path()));
    }

    #[test]
    fn no_data_folder_offers_no_try_again() {
        let rt = rt(state(Screen::Fatal(OpenError::NoDataDir)));
        assert!(
            rt.find("fatal-retry").is_none(),
            "without a data folder, trying again never works"
        );
        assert!(rt.find("fatal-copy").is_some());
    }

    #[test]
    fn a_foreign_file_has_no_detail_line_and_a_folder_that_will_not_open_shows_where_it_is() {
        let (dir, path, mut s) = broken_db();
        s.screen = Screen::Fatal(OpenError::NotADatabase {
            path,
            detail: String::new(),
        });
        s.open_folder = |_| false;
        let mut rt = rt(s);
        assert!(rt.find("fatal-detail").is_none());
        assert!(rt.find("fatal-folder-error").is_none());
        click(&mut rt, "fatal-folder");
        let line = text_of(&rt, "fatal-folder-error");
        assert!(
            line.starts_with("Não foi possível abrir a pasta."),
            "{line}"
        );
        assert!(line.ends_with(&dir.path().display().to_string()), "{line}");
    }

    thread_local! {
        static OPENED: RefCell<Vec<std::path::PathBuf>> = const { RefCell::new(Vec::new()) };
    }

    #[test]
    fn open_the_folder_opens_the_database_folder_and_copy_puts_the_error_on_the_clipboard() {
        let (dir, path, mut s) = broken_db();
        s.open_folder = |p| {
            OPENED.with(|o| o.borrow_mut().push(p.to_path_buf()));
            true
        };
        let board = clipboard::memory();
        let mut rt = rt(s);
        rt.use_clipboard(&board);
        click(&mut rt, "fatal-folder");
        assert_eq!(
            OPENED.with(|o| o.borrow().clone()),
            [dir.path().to_path_buf()]
        );
        click(&mut rt, "fatal-copy");
        rt.frame(0.016);
        let copied = board.text().expect("text copied").to_string();
        assert!(
            copied.starts_with("Não foi possível abrir o banco de notas\n"),
            "{copied}"
        );
        assert!(copied.contains(&path.display().to_string()), "{copied}");
        assert!(
            copied.ends_with("database disk image is malformed"),
            "{copied}"
        );
    }

    #[test]
    fn a_newer_database_has_no_detail_line_and_follows_the_dark_system() {
        let mut s = state(Screen::Fatal(OpenError::Newer));
        s.lang = crate::i18n::Lang::En;
        let rt = rt_in(s, true);
        assert_eq!(
            text_of(&rt, "fatal-title"),
            "The notes database could not be opened"
        );
        assert!(rt.find("fatal-detail").is_none() && rt.find("fatal-path").is_none());
        assert!(
            rt.find("fatal-folder").is_none(),
            "no path, no folder to open"
        );
        assert_eq!(el(&rt, "fatal-retry").fill.hex(), theme(true).primary.hex());
    }
}
