//! The compose field (boards 01 and 07): the text with its tags, the key hint, submit and the
//! `#` and `@` list above the cursor.

use std::ops::Range;

use ibid_core::mentions::Offer;
use ibid_core::tags::{TagKind, tag_name, tag_spans};
use ibid_core::usecases::{NameError, valid_name};
use rune::{Cx, El, TextEdit, Tx, auto_grow, col, el, row, text, text_input};

use super::attach;
use super::parts::{Button, Kind, Size, chip, error_row, key_hints};
use super::popup;
use crate::compose_text::{note_text, offerable, trigger};
use crate::i18n::T;
use crate::state::{Chat, PopupState, Screen, SendError, State};
use crate::theme::{Theme, radius, size, space, type_};
use crate::worker::{Job, Worker};

/// Changes the chat from the field, without mounting the flow again (unlike `with_chat`), with the
/// worker to ask for what it stores or reads.
pub(crate) fn with_field<R>(
    s: &mut State,
    f: impl FnOnce(&mut Chat, Option<&Worker>) -> R,
) -> Option<R> {
    s.screen.live().then(|| f(&mut s.chat, s.worker.as_ref()))
}

/// The tags chosen in the field: where they sit and the name with the sign (`#água viva`).
pub(crate) fn pills(field: &TextEdit) -> Vec<(Range<usize>, String)> {
    field.pills().map(|(r, id)| (r, id.to_owned())).collect()
}

/// The text that goes to `capture`.
pub(crate) fn note_of(chat: &Chat) -> String {
    let text = note_text(&chat.composer.field.text, &pills(&chat.composer.field));
    // Only markers: an images-only note, with no text line.
    if crate::attach::only_markers(&text) {
        return String::new();
    }
    text
}

/// The projects the note already tags, by name.
pub(crate) fn tagged_projects(note: &str) -> Vec<String> {
    tag_spans(note)
        .into_iter()
        .filter(|(_, k)| *k == TagKind::Project)
        .map(|(r, _)| tag_name(&note[r]).to_owned())
        .collect()
}

/// Opens, changes or closes the list according to the `#` or `@` the cursor is writing. A new `#`
/// asks the worker what to offer, only from the repositories of the projects already tagged; until
/// it arrives, the list offers what it already had.
pub(crate) fn sync_popup(chat: &mut Chat, worker: Option<&Worker>) {
    let f = &chat.composer.field;
    let ranges: Vec<Range<usize>> = f.pills().map(|(r, _)| r).collect();
    let Some(at) = (f.focused && f.anchor == f.focus)
        .then(|| trigger(&f.text, f.focus, &ranges))
        .flatten()
    else {
        chat.composer.popup = None;
        return;
    };
    let same = chat
        .composer
        .popup
        .take()
        .filter(|p| p.at.start == at.start && p.at.sigil == at.sigil);
    if same.is_none()
        && let Some(w) = worker
    {
        // One read per `#` or `@` written, not per key.
        let _ = w.send(Job::LoadSource(tagged_projects(&note_of(chat))));
    }
    let (selected, closed_at) = match same {
        Some(p) if p.at.query == at.query => (p.selected, p.closed_at),
        Some(p) => (0, p.closed_at),
        None => (0, None),
    };
    // Only names that a tag reads whole; "Criar" never for a name the core refuses.
    let mut offers =
        ibid_core::mentions::offers(at.sigil, &at.query, &offerable(&chat.composer.source));
    if let Some(Offer::CreateProject(n) | Offer::CreatePerson(n)) = &offers.create
        && !valid_name(n)
    {
        offers.create = None;
    }
    chat.composer.popup = Some(PopupState {
        offers,
        at,
        selected,
        closed_at,
    });
}

/// A note that was not saved goes back to the field, with its tags: after the ones that already
/// came back and before what was written since then on another line, on a line of its own (it
/// starts a line and, if text follows, ends with a break). Never in the middle of a line.
// shortcut: `restored` is a size in bytes; if the person edits the notes that came back before the
// next one comes back, it enters at the old point (adjusted to the text). Marking the span in the
// field would fix it.
pub(crate) fn put_back(c: &mut Chat, note: &TextEdit) {
    let f = &mut c.composer.field;
    let caret = f.focus;
    let mut at = c.composer.restored.min(f.text.len());
    while !f.text.is_char_boundary(at) {
        at -= 1;
    }
    // A point in the middle of a line (the person edited or wrote pasted text) goes to after it:
    // the person's sentence is not split, and the note continues after the ones that came back
    // before.
    if at > 0 && !f.text[..at].ends_with('\n') {
        at = f.text[at..].find('\n').map_or(f.text.len(), |n| at + n + 1);
    }
    let after = f.text.len() - at;
    f.set_caret(at);
    if at > 0 && !f.text[..at].ends_with('\n') {
        f.insert("\n");
    }
    let mut from = 0;
    for (r, id) in note.pills() {
        f.insert(&note.text[from..r.start]);
        f.insert_pill(id, &note.text[r.clone()]);
        from = r.end;
    }
    f.insert(&note.text[from..]);
    if after > 0 {
        f.insert("\n");
    }
    // The next one to come back starts here: at the start of the line of what was written.
    c.composer.restored = f.focus;
    let grew = f.text.len() - at - after;
    f.set_caret(if caret >= at { caret + grew } else { caret });
}

/// Enter or "Enviar": the note and the images go to the worker and the field clears at once; if it
/// is not saved, the text and the images go back to the field. An empty field with no image, or an
/// image still being read, does nothing; without a database or without a worker, everything stays.
pub(crate) fn submit(s: &mut State, tx: &mut Tx) {
    // On a project page, the note goes tagged with it.
    let typed = note_of(&s.chat);
    let note = match &s.screen {
        Screen::Project(p) => p.tagged(&typed),
        _ => typed.clone(),
    };
    let sent = with_field(s, |c, w| {
        // With an image still being read, Enter waits: it would be missing from the note.
        if c.composer.reading > 0 || (typed.trim().is_empty() && c.composer.attached.is_empty()) {
            return None;
        }
        let images = c
            .composer
            .attached
            .iter()
            .map(|a| a.image.clone())
            .collect();
        let sent = w.and_then(|w| w.send(Job::Send { text: note, images }).ok());
        let Some(seq) = sent else {
            c.composer.send_error = Some(SendError::Note);
            return None;
        };
        c.composer.sending.push((
            seq,
            c.composer.field.clone(),
            std::mem::take(&mut c.composer.attached),
        ));
        c.composer.field.clear();
        c.composer.restored = 0;
        c.composer.popup = None;
        c.composer.send_error = None;
        c.composer.refused = None;
        Some(seq)
    });
    if let Some(seq) = sent.flatten() {
        // The previous note's result line leaves: this one's takes its place.
        if let Screen::Project(p) = &mut s.screen {
            p.sending = Some(seq);
            p.sent_here = None;
        }
        tx.scroll_to_bottom("stream");
    }
}

/// `label`: the field's name for the screen reader; `placeholder`: what the empty field says;
/// `hints`: the keys of something else the screen shows, in place of the tagging ones.
pub(crate) fn view(
    chat: &Chat,
    t: &Theme,
    tr: &T,
    cx: &mut Cx<State>,
    (label, placeholder, hints): (&str, &str, Option<El>),
    model: Option<El>,
    // Another primary is on screen (the item's «Salvar»): «Enviar» steps back to bordered.
    quiet: bool,
) -> El {
    let style = chip(t);
    let field = text_input(&chat.composer.field, type_::BODY)
        .key("field")
        .label(label)
        .placeholder(placeholder, t.text_placeholder)
        .color(t.text)
        .w_full()
        .pill_style(move |_| style)
        .on_edit_opt(|s: &mut State| s.screen.live().then_some(&mut s.chat.composer.field))
        .on_input_change(|s: &mut State, _: &mut Tx| {
            with_field(s, |c, w| {
                c.composer.send_error = None;
                c.composer.refused = None;
                sync_popup(c, w);
            });
        })
        .on_input_key(popup::on_key)
        .on_input_paste(crate::attach::paste)
        .on_submit(submit);
    let mut input = col()
        .key("field-box")
        .px(space::S16)
        .pt(space::S16)
        .pb(space::S4)
        .min_h(size::INPUT_MIN);
    // `.composer.is-drop`: in place of the text, where to drop; the text stays, hidden, to come
    // back.
    input = if chat.composer.dropping {
        input
            .child(auto_grow(field, 1, size::FIELD_LINES).opacity(0.0).inert())
            .child(attach::drop_here(t, tr))
    } else {
        input.child(auto_grow(field, 1, size::FIELD_LINES))
    };
    let left = match &chat.composer.send_error {
        Some(e) => error(t, tr, e),
        None if chat.shell.closing => text(tr.closing())
            .key("closing")
            .font(type_::HINT)
            .color(t.text_muted)
            .min_w(0.0)
            .shrink()
            .wrap(),
        None => attach::status(chat, t, tr)
            .or(hints)
            .unwrap_or_else(|| hint(t, tr)),
    };
    let ready = chat.composer.reading == 0
        && (!note_of(chat).trim().is_empty() || !chat.composer.attached.is_empty());
    let mut bar = row()
        .items_center()
        .gap(space::S8)
        .padding(space::S8)
        .child(attach::button(t, tr))
        .child(left)
        .child(el().grow(1.0))
        // The model menu (board 09): right before «Enviar».
        .children(model)
        .child(send(t, tr, ready, quiet));
    if chat.composer.dropping {
        bar = bar.opacity(0.4);
    }
    let focused = chat.composer.field.focused;
    let edge = match (chat.composer.dropping, focused) {
        (true, _) => t.primary,
        (false, true) => t.focus,
        (false, false) => t.border,
    };
    let mut composer = col()
        .key("composer")
        .w_full()
        .max_w(crate::screens::width::content(&chat.shell))
        .border(size::STROKE, edge)
        .radius(radius::LG)
        .fill(t.surface)
        .child(input);
    if chat.composer.dropping {
        composer = composer.border_dash(space::S4, space::S4);
    }
    if !chat.composer.attached.is_empty() {
        composer = composer.child(attach::thumbs(chat, t, tr));
    }
    composer = composer.child(bar);
    if !focused && !chat.composer.dropping {
        composer = composer.hover_border(t.border_hover);
    }
    // The list sits at the cursor's x, above the field's top edge: it does not cover what is being
    // written.
    if let (Some(p), Some(caret), Some(edge)) =
        (popup::shown(chat), cx.caret("field"), cx.layout("composer"))
    {
        let at = [caret[0], edge[1], caret[2].max(1.0), 0.0];
        composer = composer.child(popup::view(chat, p, (t, tr), at));
    }
    composer
}

/// `.hint`: the tagging and new-line keys. In a narrow window it is the one that shrinks.
fn hint(t: &Theme, tr: &T) -> El {
    key_hints(
        t,
        "composer-hint",
        &[
            (tr.hash(), tr.hint_project()),
            (tr.at(), tr.hint_person()),
            (tr.shift_enter(), tr.hint_newline()),
        ],
    )
}

/// The label and the why of `e`: the window's and the ones the screen reader hears.
pub(crate) fn error_parts<'a>(tr: &'a T, e: &SendError) -> (&'a str, &'a str) {
    let why = |n: &NameError, taken| match n {
        NameError::Empty => tr.name_empty(),
        NameError::Reserved => tr.name_reserved(),
        NameError::Taken => taken,
        NameError::Invalid => tr.name_invalid(),
        // Creating never meets an excluded project.
        NameError::Excluded => tr.project_in_deleted(),
        NameError::Store(_) => tr.create_no_answer(),
    };
    match e {
        SendError::Note => (tr.not_saved(), tr.store_no_answer()),
        SendError::NotShown => (tr.not_shown(), tr.reload_no_answer()),
        SendError::Project(n) => (tr.project_not_created(), why(n, tr.project_taken())),
        SendError::Person(n) => (tr.person_not_created(), why(n, tr.person_taken())),
        SendError::Store => (tr.not_done(), tr.create_no_answer()),
        SendError::Internal => (tr.not_done(), tr.internal_error()),
    }
}

/// In place of the hint, what was not stored and why (like "Não anexado" of board 07); on the
/// settings screen, which has no field, the shell draws it at the foot of the page.
pub(crate) fn error(t: &Theme, tr: &T, e: &SendError) -> El {
    let (what, why) = error_parts(tr, e);
    error_row(
        t,
        "send-error-tag",
        what,
        text(why)
            .key("send-error-why")
            .font(type_::HINT)
            .color(t.text_muted)
            .wrap(),
        None,
    )
    .key("send-error")
    .shrink()
    .min_w(0.0)
    .clip_x()
}

/// `.btn.primary` with the ↵: the screen's only primary button (bordered while `quiet`); disabled
/// with the field empty.
fn send(t: &Theme, tr: &T, ready: bool, quiet: bool) -> El {
    Button::new("send", tr.send())
        .kind(if quiet { Kind::Bordered } else { Kind::Primary })
        .size(Size::Md)
        .cap(tr.enter())
        .disabled(!ready)
        .on_press(submit)
        .el(t)
}

#[cfg(test)]
mod tests {
    use rune::{ClipboardContent, Ime, Key, KeyEvent, Mods, Runtime, clipboard};

    use pollster::block_on;

    use crate::sample::{MARIA, SITE, mentions};
    use crate::state::{Chat, SendError, State};
    use crate::testing::{Db, chat_of, chat_rt, db, el, on, settle, text_of};

    /// The chat with the field in focus: the click focuses, as the person does.
    fn focused(chat: Chat) -> Runtime<State> {
        let mut rt = chat_rt(chat);
        let (x, y) = rt.find("field").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        assert!(
            chat_of(&rt).composer.field.focused,
            "the click focuses the field"
        );
        rt
    }

    /// Without a database, with the sample list.
    fn offline() -> Runtime<State> {
        focused(Chat {
            composer: crate::state::Composer {
                source: mentions(),
                ..Default::default()
            },
            ..Default::default()
        })
    }

    /// With a database in a temporary folder and the worker.
    fn with_db() -> (Db, Runtime<State>) {
        let db = db();
        let rt = on(&db);
        (db, rt)
    }

    /// Waits for the saved notes to appear in the flow.
    fn stored_soon(rt: &mut Runtime<State>, n: usize) -> Vec<String> {
        settle(rt, "a nota salva no fluxo", |rt| {
            chat_of(rt).stream.cards.len() >= n
        });
        stored(rt)
    }

    fn press(rt: &mut Runtime<State>, key: Key, mods: Mods) {
        rt.key(KeyEvent { key, mods });
        rt.frame(0.016);
        rt.frame(0.016);
    }

    fn hit(rt: &mut Runtime<State>, key: Key) {
        press(rt, key, Mods::default());
    }

    fn typ(rt: &mut Runtime<State>, s: &str) {
        for c in s.chars() {
            hit(rt, Key::Text(c.to_string()));
        }
    }

    fn text(rt: &Runtime<State>) -> String {
        chat_of(rt).composer.field.text.clone()
    }

    fn pills(rt: &Runtime<State>) -> Vec<String> {
        chat_of(rt)
            .composer
            .field
            .pills()
            .map(|(r, _)| chat_of(rt).composer.field.text[r].to_owned())
            .collect()
    }

    fn stored(rt: &Runtime<State>) -> Vec<String> {
        chat_of(rt)
            .stream
            .cards
            .iter()
            .map(|c| c.message.text.clone())
            .collect()
    }

    const SHIFT: Mods = Mods {
        shift: true,
        ..Mods::NONE
    };

    #[test]
    fn the_field_is_focused_when_the_chat_opens() {
        let mut rt = chat_rt(Chat::default());
        typ(&mut rt, "água");
        assert_eq!(text(&rt), "água", "writes without clicking first");
        let focus = crate::theme::theme(false).focus.hex();
        assert_eq!(el(&rt, "composer").border_color.unwrap().hex(), focus);
    }

    #[test]
    fn accents_arrive_by_key_and_by_the_input_method() {
        let mut rt = offline();
        typ(&mut rt, "ação não");
        rt.ime(Ime::Preedit("´".into(), Some((0, 2)), Vec::new()));
        rt.frame(0.016);
        rt.ime(Ime::Commit(" é só".into()));
        rt.frame(0.016);
        assert_eq!(text(&rt), "ação não é só");
    }

    #[test]
    fn enter_sends_and_clears_and_shift_enter_is_a_new_line() {
        let (_dir, mut rt) = with_db();
        typ(&mut rt, "migração do banco");
        press(&mut rt, Key::Enter, SHIFT);
        assert_eq!(
            text(&rt),
            "migração do banco\n",
            "Shift+Enter only breaks the line"
        );
        assert!(stored(&rt).is_empty());
        typ(&mut rt, "não é só trocar");
        hit(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "", "the field clears at once");
        assert_eq!(
            stored_soon(&mut rt, 1),
            ["migração do banco\nnão é só trocar"]
        );
        assert!(chat_of(&rt).composer.field.focused, "and stays focused");
        assert!(el(&rt, "send").disabled);
    }

    #[test]
    fn enter_on_an_empty_or_blank_field_does_nothing() {
        let (_dir, mut rt) = with_db();
        assert!(el(&rt, "send").disabled, "empty: Enviar disabled");
        hit(&mut rt, Key::Enter);
        typ(&mut rt, "   ");
        assert!(el(&rt, "send").disabled, "only spaces: disabled");
        hit(&mut rt, Key::Enter);
        assert!(stored(&rt).is_empty());
        assert!(chat_of(&rt).composer.send_error.is_none());
    }

    #[test]
    fn the_send_button_sends_and_is_the_only_primary_one() {
        let (_dir, mut rt) = with_db();
        typ(&mut rt, "água viva");
        for _ in 0..30 {
            rt.frame(0.05);
        }
        let send = el(&rt, "send");
        assert!(!send.disabled);
        let primary = crate::theme::theme(false).primary.hex();
        assert_eq!(send.fill.hex(), primary);
        let primaries = rt
            .elements()
            .into_iter()
            .filter(|e| e.fill.hex() == primary)
            .count();
        assert_eq!(primaries, 1, "a single primary button");
        rt.click("send");
        rt.frame(0.016);
        assert_eq!(text(&rt), "");
        assert_eq!(stored_soon(&mut rt, 1), ["água viva"]);
    }

    #[test]
    fn a_note_that_could_not_be_stored_stays_in_the_field() {
        let mut rt = offline();
        typ(&mut rt, "ação importante");
        hit(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "ação importante", "the text is not lost");
        assert_eq!(chat_of(&rt).composer.send_error, Some(SendError::Note));
        assert_eq!(text_of(&rt, "send-error-tag"), "Não salva");
        assert_eq!(
            text_of(&rt, "send-error-why"),
            "o banco de notas não respondeu. O texto continua no campo; Enter tenta de novo."
        );
        assert!(
            rt.find("composer-hint").is_none(),
            "the error stays in place of the hint"
        );
        typ(&mut rt, "!");
        assert!(
            chat_of(&rt).composer.send_error.is_none(),
            "writing removes the notice"
        );
    }

    #[test]
    fn hash_lists_projects_issues_and_pulls_above_the_caret() {
        let mut rt = offline();
        typ(&mut rt, "reunião do ");
        assert!(rt.find("popup").is_none());
        typ(&mut rt, "#");
        assert_eq!(text_of(&rt, "popup-projects"), "Projetos");
        assert_eq!(text_of(&rt, "popup-issues"), "Issues em");
        assert_eq!(
            text_of(&rt, "popup-issues-place"),
            "notas",
            "the repository's project, as on the board"
        );
        assert_eq!(text_of(&rt, "popup-pulls"), "PRs em");
        assert_eq!(text_of(&rt, "popup-pulls-place"), "notas");
        // A repository of two projects: its name, as it is stored.
        let mut two = mentions();
        two.linked
            .push(("acme/site".parse().unwrap(), "site da cooperativa".into()));
        let mut rt = focused(Chat {
            composer: crate::state::Composer {
                source: two,
                ..Default::default()
            },
            ..Default::default()
        });
        typ(&mut rt, "reunião do #");
        assert_eq!(text_of(&rt, "popup-issues-place"), "acme/site");
        let popup = rt.presented("popup").unwrap().0;
        let caret = rt.presented("field").unwrap().0;
        assert!(
            popup[1] + popup[3] <= caret[1],
            "above the field: {popup:?} {caret:?}"
        );
        assert!(
            popup[0] > caret[0] + 40.0,
            "next to the cursor, not the edge: {popup:?}"
        );
        assert_eq!(popup[2], 320.0);
        assert!(
            rt.presented("popup-list").unwrap().0[3] <= 272.0 + 0.5,
            "the long list scrolls"
        );
    }

    #[test]
    fn arrows_and_enter_insert_a_pill_and_backspace_removes_it_whole() {
        let mut rt = offline();
        typ(&mut rt, "ver #");
        hit(&mut rt, Key::Down);
        hit(&mut rt, Key::Down);
        hit(&mut rt, Key::Up);
        assert_eq!(chat_of(&rt).composer.popup.as_ref().unwrap().selected, 1);
        hit(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "ver #notas-fiscais-importador-legado ");
        assert_eq!(pills(&rt), ["#notas-fiscais-importador-legado"]);
        assert!(rt.find("popup").is_none(), "the list closes");
        assert!(stored(&rt).is_empty(), "Enter tagged, did not submit");
        hit(&mut rt, Key::Backspace);
        hit(&mut rt, Key::Backspace);
        assert_eq!(text(&rt), "ver ", "the tag comes out whole");
    }

    #[test]
    fn tab_picks_too_and_a_long_name_goes_quoted_to_the_note() {
        let db = db();
        // With a database, the list comes from the database: the person has to exist.
        block_on(ibid_core::usecases::create_person(
            &*db.store, &db.clock, MARIA,
        ))
        .unwrap();
        let mut rt = on(&db);
        typ(&mut rt, "reunião com a ");
        typ(&mut rt, "@mari");
        settle(&mut rt, "a lista lida do banco", |rt| {
            !chat_of(rt).composer.source.people.is_empty()
        });
        hit(&mut rt, Key::Tab);
        assert_eq!(pills(&rt), [format!("@{MARIA}")]);
        typ(&mut rt, "sobre a ação");
        hit(&mut rt, Key::Enter);
        assert_eq!(
            stored_soon(&mut rt, 1),
            [format!("reunião com a @\"{MARIA}\" sobre a ação")]
        );
    }

    /// Presses and releases with the mouse where `key` is drawn, one frame between the two.
    fn mouse(rt: &mut Runtime<State>, key: &str) {
        let [x, y, w, h] = rt.presented(key).unwrap().0;
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        rt.pointer_down(x, y);
        rt.frame(0.016);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        rt.frame(0.016);
    }

    #[test]
    fn a_mouse_click_on_an_offer_picks_it_and_the_field_keeps_focus() {
        let mut rt = offline();
        typ(&mut rt, "ver #");
        mouse(&mut rt, "opt-1");
        assert_eq!(pills(&rt), ["#notas-fiscais-importador-legado"]);
        assert!(
            chat_of(&rt).composer.field.focused,
            "the field stays focused"
        );
        assert!(rt.find("popup").is_none());
        typ(&mut rt, "ação");
        assert_eq!(text(&rt), "ver #notas-fiscais-importador-legado ação");
    }

    #[test]
    fn a_press_on_a_section_title_or_the_list_padding_keeps_the_field_and_the_list() {
        let mut rt = offline();
        typ(&mut rt, "ver #");
        mouse(&mut rt, "popup-projects");
        assert!(
            chat_of(&rt).composer.field.focused,
            "the title does not take focus from the field"
        );
        assert!(rt.find("popup").is_some(), "nor close the list");
        let [x, y, ..] = rt.presented("popup").unwrap().0;
        rt.pointer_down(x + 2.0, y + 2.0);
        rt.frame(0.016);
        rt.pointer_up(x + 2.0, y + 2.0);
        rt.frame(0.016);
        rt.frame(0.016);
        assert!(
            chat_of(&rt).composer.field.focused,
            "the list's edge does not take focus away"
        );
        assert!(rt.find("popup").is_some(), "nor close the list");
        typ(&mut rt, "no");
        assert_eq!(text(&rt), "ver #no", "the writing continues");
    }

    #[test]
    fn a_locked_database_keeps_the_note_and_its_pills_in_the_field() {
        let db = db();
        block_on(ibid_core::usecases::create_project(
            &*db.store, &db.clock, "notas",
        ))
        .unwrap();
        db.store
            .set_busy_timeout(std::time::Duration::from_millis(50))
            .unwrap();
        let mut rt = on(&db);
        let file = db.dir.path().join("ibid de teste.db");
        typ(&mut rt, "migração #nota");
        settle(&mut rt, "a lista lida do banco", |rt| {
            !chat_of(rt).composer.source.projects.is_empty()
        });
        hit(&mut rt, Key::Enter);
        typ(&mut rt, "não é só trocar");
        let before = text(&rt);
        assert_eq!(pills(&rt), ["#notas"]);

        let lock = rusqlite::Connection::open(&file).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        hit(&mut rt, Key::Enter);
        settle(&mut rt, "o aviso de não salva", |rt| {
            chat_of(rt).composer.send_error.is_some()
        });
        assert_eq!(text(&rt), before, "the text goes back to the field");
        assert_eq!(pills(&rt), ["#notas"], "the tags stay");
        assert_eq!(chat_of(&rt).composer.send_error, Some(SendError::Note));
        assert_eq!(text_of(&rt, "send-error-tag"), "Não salva");
        assert!(stored(&rt).is_empty());

        lock.execute_batch("ROLLBACK").unwrap();
        hit(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "");
        assert_eq!(stored_soon(&mut rt, 1), ["migração #notas não é só trocar"]);
    }

    /// Closing with a note being saved: the window waits, says why and closes afterward.
    #[test]
    fn quitting_while_a_note_is_being_stored_waits_for_it_then_quits() {
        let db = db();
        db.store
            .set_busy_timeout(std::time::Duration::from_secs(3))
            .unwrap();
        let mut rt = on(&db);
        let file = db.dir.path().join("ibid de teste.db");
        let lock = rusqlite::Connection::open(&file).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        typ(&mut rt, "enviada ao fechar: migração");
        hit(&mut rt, Key::Enter);
        assert_eq!(
            rt.request_quit(rune::QuitReason::User),
            rune::QuitResponse::Defer,
            "the note has not been saved yet"
        );
        rt.frame(0.016);
        assert!(!rt.quitted());
        assert_eq!(
            text_of(&rt, "closing"),
            "Salvando a nota; a janela fecha em seguida."
        );
        lock.execute_batch("ROLLBACK").unwrap();
        // Saved, the window closes. (The windowless runtime stores the request made from inside an
        // event without serving it: the test reads it.)
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut asked = None;
        while asked.is_none() {
            assert!(std::time::Instant::now() < limit, "did not ask to close");
            rt.frame(0.016);
            asked = rt.take_shell_request();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(asked, Some(rune::Shell::Quit));
        let saved: Vec<String> = block_on(ibid_core::ports::Store::messages_before(
            &*db.store, None, 10,
        ))
        .unwrap()
        .into_iter()
        .map(|m| m.text)
        .collect();
        assert_eq!(saved, ["enviada ao fechar: migração"]);
    }

    /// The note was not saved: the window stays open, with the text back and «Não salva».
    #[test]
    fn quitting_while_a_note_fails_to_be_stored_keeps_the_window_open_with_the_text() {
        let db = db();
        db.store
            .set_busy_timeout(std::time::Duration::from_millis(500))
            .unwrap();
        let mut rt = on(&db);
        let file = db.dir.path().join("ibid de teste.db");
        let lock = rusqlite::Connection::open(&file).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        typ(&mut rt, "não é só trocar o banco");
        hit(&mut rt, Key::Enter);
        assert_eq!(
            rt.request_quit(rune::QuitReason::User),
            rune::QuitResponse::Defer
        );
        settle(&mut rt, "o aviso de não salva", |rt| {
            chat_of(rt).composer.send_error.is_some()
        });
        for _ in 0..5 {
            rt.frame(0.016);
        }
        assert_eq!(rt.take_shell_request(), None, "the window stays");
        assert!(!rt.quitted());
        assert_eq!(text(&rt), "não é só trocar o banco");
        assert_eq!(text_of(&rt, "send-error-tag"), "Não salva");
        assert!(rt.find("closing").is_none());
        lock.execute_batch("ROLLBACK").unwrap();
    }

    #[test]
    fn a_locked_database_brings_the_text_and_both_images_back_and_the_retry_stores_them_once() {
        let db = db();
        db.store
            .set_busy_timeout(std::time::Duration::from_millis(50))
            .unwrap();
        let mut rt = on(&db);
        let file = db.dir.path().join("ibid de teste.db");
        let pics = tempfile::tempdir().unwrap();
        let bytes = [
            crate::sample::print_png(64, 40),
            crate::sample::print_png(40, 64),
        ];
        let paths: Vec<_> = ["print do erro às 14h.png", "lousa da reunião.png"]
            .iter()
            .zip(&bytes)
            .map(|(name, b)| {
                let p = pics.path().join(name);
                std::fs::write(&p, b).unwrap();
                p
            })
            .collect();
        typ(&mut rt, "prints da migração");
        rt.drop_files(paths, Some((640.0, 300.0)));
        settle(&mut rt, "as duas no campo", |rt| {
            chat_of(rt).composer.attached.len() == 2
        });

        let lock = rusqlite::Connection::open(&file).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        hit(&mut rt, Key::Enter);
        settle(&mut rt, "o aviso de não salva", |rt| {
            chat_of(rt).composer.send_error.is_some()
        });
        assert_eq!(text(&rt), "prints da migração [imagem 1] [imagem 2]");
        let back: Vec<Vec<u8>> = chat_of(&rt)
            .composer
            .attached
            .iter()
            .map(|a| a.image.bytes.to_vec())
            .collect();
        assert_eq!(back, bytes, "both back, with the same bytes, in order");
        assert!(stored(&rt).is_empty());

        lock.execute_batch("ROLLBACK").unwrap();
        hit(&mut rt, Key::Enter);
        stored_soon(&mut rt, 1);
        let cards = &chat_of(&rt).stream.cards;
        assert_eq!(cards.len(), 1, "a single message");
        assert_eq!(cards[0].message.attachments.len(), 2);
        assert!(chat_of(&rt).composer.attached.is_empty());
    }

    #[test]
    fn a_quoted_query_finds_a_name_with_spaces_and_the_pick_replaces_the_quote() {
        let mut rt = offline();
        typ(&mut rt, "no #\"água vi");
        assert!(rt.find("popup").is_some(), "the list opens with quotes");
        assert_eq!(text_of(&rt, "opt-0"), "água viva");
        hit(&mut rt, Key::Enter);
        assert_eq!(text(&rt), "no #água viva ");
        assert_eq!(pills(&rt), ["#água viva"]);
    }

    #[test]
    fn create_is_offered_for_the_unquoted_text_and_never_for_a_name_the_core_refuses() {
        let mut rt = offline();
        typ(&mut rt, "#\"nova frente");
        let create = chat_of(&rt)
            .composer
            .popup
            .as_ref()
            .unwrap()
            .offers
            .create
            .clone();
        assert_eq!(
            create,
            Some(ibid_core::mentions::Offer::CreateProject(
                "nova frente".into()
            ))
        );
        hit(&mut rt, Key::Escape);
        let mut rt = offline();
        typ(&mut rt, "#ab\"c");
        let p = chat_of(&rt).composer.popup.as_ref().unwrap();
        assert_eq!(p.offers.create, None, "quotes in the name: no Criar");
    }

    /// The whole list inside the window and above the field's top edge.
    fn above_the_field(rt: &Runtime<State>, size: (f32, f32)) {
        let popup = rt.presented("popup").expect("the list opens").0;
        let composer = rt.presented("composer").unwrap().0;
        assert!(popup[1] >= -0.5, "inside the window: {popup:?}");
        assert!(
            popup[0] + popup[2] <= size.0 + 0.5,
            "inside the window: {popup:?}"
        );
        assert!(
            popup[1] + popup[3] <= composer[1] + 0.5,
            "does not cover the field: {popup:?} {composer:?}"
        );
        assert!(popup[3] >= 40.0, "some option in view: {popup:?}");
    }

    #[test]
    fn the_list_sits_above_the_field_border_and_inside_small_windows() {
        let mut rt = chat_rt(Chat {
            composer: crate::state::Composer {
                source: mentions(),
                ..Default::default()
            },
            ..Default::default()
        });
        typ(&mut rt, "ver #");
        above_the_field(&rt, crate::app::SIZE);
        let caret = rt.presented("popup").unwrap().0;
        assert!(
            caret[0] > rt.presented("composer").unwrap().0[0] + 20.0,
            "at the cursor's x"
        );

        let size = (720.0, 480.0);
        let mut rt = crate::testing::rt_sized(
            crate::testing::chat_state(Chat {
                composer: crate::state::Composer {
                    source: mentions(),
                    ..Default::default()
                },
                ..Default::default()
            }),
            size,
            false,
        );
        for i in 0..7 {
            typ(&mut rt, &format!("linha {i} da migração"));
            press(&mut rt, Key::Enter, SHIFT);
        }
        typ(&mut rt, "fim #");
        above_the_field(&rt, size);

        let size = (1280.0, 220.0);
        let mut rt = crate::testing::rt_sized(
            crate::testing::chat_state(Chat {
                composer: crate::state::Composer {
                    source: mentions(),
                    ..Default::default()
                },
                ..Default::default()
            }),
            size,
            false,
        );
        typ(&mut rt, "#");
        above_the_field(&rt, size);
    }

    #[test]
    fn a_pill_in_the_field_takes_no_extra_space_after_it() {
        let mut rt = chat_rt(Chat::default());
        rt.update(|s, _| {
            if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                c.composer.field.insert("ver ");
                c.composer.field.insert_pill("@João", "@João");
                c.composer.field.insert("x");
            }
        });
        rt.frame(0.016);
        let field = rt.presented("field").unwrap().0;
        let fill = crate::theme::theme(false).fill_2;
        let line = |r: [f32; 4]| r[1] >= field[1] && r[1] < field[1] + 30.0;
        let pill = rt
            .instances()
            .iter()
            .find(|i| {
                line(i.rect) && i.rect[2] > 30.0 && i.rect[2] < 100.0 && {
                    let f = fill.hex();
                    let ch = |k: usize| {
                        f32::from(u8::from_str_radix(&f[1 + 2 * k..3 + 2 * k], 16).unwrap()) / 255.0
                    };
                    (0..3).all(|k| (i.fill[k] - ch(k)).abs() < 0.02)
                }
            })
            .map(|i| i.rect)
            .expect("the tag's background");
        let end = pill[0] + pill[2];
        let next = rt
            .instances()
            .iter()
            .filter(|i| {
                line(i.rect) && i.rect[0] >= end - 2.0 && i.rect[2] > 4.0 && i.rect[3] < 16.0
            })
            .map(|i| i.rect[0])
            .fold(f32::MAX, f32::min);
        assert!(
            next - end <= 1.5,
            "the letter after the tag: {next} vs {end}"
        );
    }

    #[test]
    fn escape_closes_the_list_until_the_query_changes() {
        let mut rt = offline();
        typ(&mut rt, "#no");
        assert!(rt.find("popup").is_some());
        hit(&mut rt, Key::Escape);
        assert!(rt.find("popup").is_none(), "Escape closes");
        assert_eq!(text(&rt), "#no", "and does not touch the text");
        rt.frame(0.016);
        assert!(rt.find("popup").is_none(), "stays closed");
        typ(&mut rt, "t");
        assert!(rt.find("popup").is_some(), "another query opens again");
        hit(&mut rt, Key::Backspace);
        assert_eq!(text(&rt), "#no");
        assert!(rt.find("popup").is_none(), "the closed query stays closed");
    }

    #[test]
    fn shift_enter_with_the_list_open_adds_a_line_and_picks_nothing() {
        let mut rt = offline();
        typ(&mut rt, "#no");
        press(&mut rt, Key::Enter, SHIFT);
        assert_eq!(text(&rt), "#no\n");
        assert!(pills(&rt).is_empty());
        assert!(stored(&rt).is_empty());
    }

    #[test]
    fn arrows_wrap_both_ways() {
        let mut rt = offline();
        typ(&mut rt, "@jo");
        let n = super::popup::rows(&chat_of(&rt).composer.popup.as_ref().unwrap().offers).len();
        assert!(n >= 2);
        let sel = |rt: &Runtime<State>| chat_of(rt).composer.popup.as_ref().unwrap().selected;
        hit(&mut rt, Key::Up);
        assert_eq!(sel(&rt), n - 1, "from the top to the last");
        hit(&mut rt, Key::Down);
        assert_eq!(sel(&rt), 0, "from the last to the first");
    }

    #[test]
    fn the_list_hides_when_the_field_loses_focus_or_has_a_selection() {
        let mut rt = offline();
        typ(&mut rt, "ver #no");
        assert!(rt.find("popup").is_some());
        // A selection that ends at the cursor: the query is the same, only the selection closes the
        // list.
        rt.update(|s, _| {
            if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                c.composer.field.anchor = 0;
            }
        });
        rt.frame(0.016);
        let f = &chat_of(&rt).composer.field;
        assert_ne!(f.anchor, f.focus, "selection");
        assert!(rt.find("popup").is_none(), "with a selection, closed");
        hit(&mut rt, Key::End);
        assert!(
            rt.find("popup").is_some(),
            "without a selection, opens again"
        );
        // Pressing outside the field takes focus from it.
        let [x, y, ..] = rt.presented("stream").unwrap().0;
        rt.pointer_down(x + 10.0, y + 10.0);
        rt.pointer_up(x + 10.0, y + 10.0);
        rt.frame(0.016);
        rt.frame(0.016);
        assert!(!chat_of(&rt).composer.field.focused, "no focus");
        assert!(rt.find("popup").is_none(), "no focus, closed");
    }

    #[test]
    fn the_stream_goes_to_the_bottom_after_sending() {
        let db = db();
        for i in 0..30 {
            db.clock.advance(1);
            let text = format!("nota {i}: a migração não é só ação");
            block_on(ibid_core::usecases::capture(
                &*db.store,
                &db.clock,
                &text,
                vec![],
            ))
            .unwrap();
        }
        let mut rt = on(&db);
        rt.frame(0.016);
        rt.update(|_, tx| tx.scroll_to_instant("stream", 0.0, 0.0));
        rt.frame(0.016);
        typ(&mut rt, "água viva no fim");
        hit(&mut rt, Key::Enter);
        stored_soon(&mut rt, 31);
        for _ in 0..60 {
            rt.frame(0.05);
        }
        let last = chat_of(&rt).stream.cards.last().unwrap().message.id;
        let stream = rt.presented("stream").unwrap().0;
        let msg = rt
            .presented(&crate::testing::key("msg", last))
            .expect("the new one drawn")
            .0;
        assert!(
            msg[1] + msg[3] <= stream[1] + stream[3] + 1.0 && msg[1] >= stream[1] - 1.0,
            "the new one in view: {msg:?} {stream:?}"
        );
    }

    #[test]
    fn hash_relat_enter_creates_the_project_and_inserts_the_pill() {
        let (_db, mut rt) = with_db();
        typ(&mut rt, "#relat");
        assert_eq!(
            text_of(&rt, "popup-note"),
            "Nenhum projeto, issue ou PR com «relat»."
        );
        assert_eq!(text_of(&rt, "opt-0"), "Criar o projeto «relat»");
        hit(&mut rt, Key::Enter);
        settle(&mut rt, "o projeto criado", |rt| {
            !chat_of(rt).shell.projects.is_empty() && !pills(rt).is_empty()
        });
        assert_eq!(pills(&rt), ["#relat"]);
        assert_eq!(text(&rt), "#relat ");
        let names: Vec<_> = chat_of(&rt)
            .shell
            .projects
            .iter()
            .map(|p| p.name.clone())
            .collect();
        assert_eq!(names, ["relat"], "the project exists");
        assert!(stored(&rt).is_empty(), "creating does not submit the note");
    }

    #[test]
    fn a_stored_note_whose_re_read_fails_leaves_the_field_and_says_so() {
        let (files, mut rt) = with_db();
        // Another program broke a table that only the chat read uses.
        let db = rusqlite::Connection::open(files.dir.path().join("ibid de teste.db")).unwrap();
        db.execute_batch("DROP TABLE question_followups").unwrap();
        typ(&mut rt, "migração não é só trocar");
        hit(&mut rt, Key::Enter);
        settle(&mut rt, "o aviso", |rt| {
            chat_of(rt).composer.send_error.is_some()
        });
        let n: i64 = db
            .query_row("SELECT count(*) FROM messages", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1, "saved");
        assert_eq!(text(&rt), "", "saved: the field clears");
        assert_eq!(chat_of(&rt).composer.send_error, Some(SendError::NotShown));
        assert_eq!(text_of(&rt, "send-error-tag"), "Salva, mas não exibida");
    }

    #[test]
    fn a_create_that_fails_says_why() {
        let db = db();
        block_on(ibid_core::usecases::create_project(
            &*db.store, &db.clock, "notas",
        ))
        .unwrap();
        let mut rt = on(&db);
        typ(&mut rt, "#relat");
        // The list read from the database (with "notas") already arrived: the creation below comes
        // after it.
        settle(&mut rt, "a lista lida do banco", |rt| {
            !chat_of(rt).composer.source.projects.is_empty()
        });
        assert_eq!(text_of(&rt, "opt-0"), "Criar o projeto «relat»");
        // Another window created the same name while the list was open.
        block_on(ibid_core::usecases::create_project(
            &*db.store, &db.clock, "relat",
        ))
        .unwrap();
        hit(&mut rt, Key::Enter);
        settle(&mut rt, "o aviso", |rt| {
            chat_of(rt).composer.send_error.is_some()
        });
        assert!(pills(&rt).is_empty(), "nothing tagged");
        assert_eq!(text(&rt), "#relat");
        assert_eq!(
            chat_of(&rt).composer.send_error,
            Some(SendError::Project(ibid_core::usecases::NameError::Taken))
        );
        assert_eq!(text_of(&rt, "send-error-tag"), "Projeto não criado");
        assert_eq!(
            text_of(&rt, "send-error-why"),
            "Já existe um projeto com esse nome."
        );
    }

    #[test]
    fn pasted_text_stays_plain_text() {
        let board = clipboard::memory();
        let mut rt = offline();
        rt.use_clipboard(&board);
        board.set_content(ClipboardContent::new("reunião #notas com @João"));
        let ctrl = Mods {
            ctrl: true,
            ..Mods::NONE
        };
        press(&mut rt, Key::Command('v'), ctrl);
        assert_eq!(text(&rt), "reunião #notas com @João");
        assert!(pills(&rt).is_empty(), "pasting does not become a tag");
    }

    #[test]
    fn a_400_line_paste_keeps_the_field_at_eight_lines() {
        let board = clipboard::memory();
        let mut rt = offline();
        rt.use_clipboard(&board);
        let pasted: Vec<String> = (0..400).map(|i| format!("linha {i}: migração")).collect();
        board.set_content(ClipboardContent::new(pasted.join("\n")));
        press(
            &mut rt,
            Key::Command('v'),
            Mods {
                ctrl: true,
                ..Mods::NONE
            },
        );
        for _ in 0..30 {
            rt.frame(0.05);
        }
        assert_eq!(text(&rt).lines().count(), 400);
        let field = rt.presented("field-box").unwrap().0;
        assert!(
            field[3] <= 8.0 * 24.0 + 20.0 + 0.5,
            "8 lines and the field's space: {field:?}"
        );
        assert!(
            rt.presented("composer").unwrap().0[1] > 400.0,
            "the field does not cover the flow"
        );
    }

    #[test]
    fn a_tagged_project_narrows_issues_and_pulls_to_its_repositories() {
        use ibid_core::host::HostItemKind::{Issue, PullRequest};
        use ibid_core::ports::Repos;
        use ibid_core::usecases::{create_project, link_repo};
        use pollster::block_on;

        let db = db();
        {
            let (store, clock) = (&*db.store, &db.clock);
            for (project, repo) in [("notas", "acme/notas"), (SITE, "acme/site")] {
                let id = block_on(create_project(store, clock, project)).unwrap();
                block_on(link_repo(store, clock, id, &repo.parse().unwrap())).unwrap();
            }
            block_on(store.put_host_items(&[
                crate::sample::host_item("acme/notas#14", Issue, "Busca não acha acento"),
                crate::sample::host_item("acme/site#22", Issue, "Formulário de adesão"),
                crate::sample::host_item("acme/site#19", PullRequest, "Troca a migração"),
            ]))
            .unwrap();
        }
        let mut rt = on(&db);
        typ(&mut rt, "#");
        settle(&mut rt, "sem marca: todos", |rt| {
            rt.find("popup-pulls").is_some()
        });
        typ(&mut rt, "nota");
        hit(&mut rt, Key::Enter);
        assert_eq!(pills(&rt), ["#notas"]);
        typ(&mut rt, "#");
        settle(&mut rt, "só os do projeto marcado", |rt| {
            rt.find("popup-pulls").is_none()
        });
        assert_eq!(text_of(&rt, "popup-issues-place"), "notas");
        assert!(
            rt.find("popup-pulls").is_none(),
            "the PR belongs to another repository"
        );
        let issues: Vec<String> = chat_of(&rt)
            .composer
            .popup
            .as_ref()
            .unwrap()
            .offers
            .issues
            .iter()
            .map(|o| match o {
                ibid_core::mentions::Offer::Item(i) => i.at.to_string(),
                _ => String::new(),
            })
            .collect();
        assert_eq!(issues, ["acme/notas#14"]);
    }
}
