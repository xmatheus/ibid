//! What the worker reports becomes a change in the state, and what the window does on every frame:
//! the seconds of "Organizando", the day of "Hoje" and the 60 s request.

use std::time::Duration;

use chrono::Utc;
use ibid_core::card::{Card, CardLine};
use ibid_core::model::MessageState;
use rune::{AppHandle, LiveRegion, QuitCleanup, QuitReason, QuitResponse, Tx};

use crate::load::PAGE;
use crate::screens::settings;
use crate::state::{Chat, GuidanceStatus, Screen, SendError, State};
use crate::view::composer::sync_popup;
use crate::worker::{Event, Job, JobError, Seq};

/// How often the ones left without a model answer are retried.
pub const RETRY_EVERY: f64 = 60.0;
/// How often GitHub is read while the window is open.
pub const HOST_EVERY: f64 = 15.0 * 60.0;

/// On app close: the worker writes the notes already sent, off the window thread. Rune waits at
/// most `QUIT_WAIT`.
pub fn close_worker(s: &mut State, cleanup: QuitCleanup, _: &mut Tx) {
    if let Some(w) = s.worker.take() {
        std::thread::spawn(move || {
            w.close();
            cleanup.finish();
        });
    }
}

/// Close request: with notes still being saved, the window waits, says why and closes when all of
/// them are saved (or stays open, with the text back, if one is not).
pub fn quit_request(s: &mut State, reason: QuitReason, _: &mut Tx) -> QuitResponse {
    // shortcut: the system ending the session does not wait; the note counts only on `QUIT_WAIT`.
    // With a "still saving" notice to the system, it would wait here too.
    if reason.is_session_end() {
        return QuitResponse::Quit;
    }
    // On any screen with a compose field: the note sent from a project page too.
    match (s.screen.live(), &mut s.chat) {
        (true, c) if !c.composer.sending.is_empty() => {
            c.shell.closing = true;
            QuitResponse::Defer
        }
        _ => QuitResponse::Quit,
    }
}

/// Closing and no note to save: closes (the close of the notes already sent, `close_worker`, runs).
fn close_if_saved(c: &Chat, tx: &mut Tx) {
    if c.shell.closing && c.composer.sending.is_empty() {
        tx.quit();
    }
}

/// How long closing waits for the notes to be written: the busy-database wait (5 s) and some slack.
pub const QUIT_WAIT: Duration = Duration::from_secs(6);

/// What the worker reports becomes a change in the state, on the window thread.
pub fn report_to(handle: AppHandle<State>) -> impl Fn(Event) + Send + Sync + 'static {
    move |ev| handle.update(move |s, tx| apply(s, tx, ev))
}

/// The sidebar with the lines of the projects a note touched (`rows`; the inbox's count when it
/// is `Some`) in place of theirs, and whether the open page is one of them.
fn touched(
    s: &State,
    inbox: Option<usize>,
    rows: Vec<ibid_core::usecases::SidebarRow>,
) -> (usize, Vec<ibid_core::usecases::SidebarRow>, bool) {
    let page = match &s.screen {
        Screen::Project(p) => match p.id {
            Some(id) => rows.iter().any(|r| r.id == id) || (p.inbox() && inbox.is_some()),
            None => inbox.is_some(),
        },
        _ => false,
    };
    let mut all = s.chat.shell.projects.clone();
    for row in rows {
        match all.iter_mut().find(|r| r.id == row.id) {
            Some(r) => *r = row,
            None => all.push(row),
        }
    }
    all.sort_by_cached_key(|r| ibid_core::fold::fold(&r.name));
    (inbox.unwrap_or(s.chat.shell.inbox_open), all, page)
}

/// Applies what the worker reported and asks for the missing thumbnails.
pub fn apply(s: &mut State, tx: &mut Tx, ev: Event) {
    // A move of the panel's item (through the project list) that failed: the panel says so too.
    if let Event::Failed(Some(seq), e) = &ev
        && let Some((_, Job::Move { claim, .. })) = s.chat.stream.acting.get(seq)
    {
        let claim = *claim;
        crate::screens::item::move_failed(s, tx, claim, e);
    }
    // A colour the database refused: the old one stays, and the field's line says so (below).
    if let Event::Failed(Some(seq), _) = &ev {
        crate::screens::color::failed(s, *seq);
    }
    // What belongs to a page: only it changes.
    let ev = match ev {
        Event::Item(seq, page) => {
            s.page_asks.remove(&seq);
            crate::screens::item::landed(s, tx, seq, page.map(|p| *p));
            ask_thumbs(s);
            return;
        }
        // An action of the item's panel: only the panel changes (and what it changed arrives as
        // `Changed` and `Sidebar`).
        Event::Done(seq) if crate::screens::item::done(s, tx, seq) => return,
        Event::Done(seq) if crate::screens::complete::done(s, tx, seq) => return,
        Event::Failed(Some(seq), ref e) if crate::screens::complete::failed(s, tx, seq, e) => {
            return;
        }
        Event::Done(seq) if crate::screens::color::done(s, tx, seq) => return,
        Event::Done(seq) if crate::screens::project_acts::done(s, tx, seq) => return,
        Event::Failed(Some(seq), ref e) if crate::screens::project_acts::failed(s, tx, seq, e) => {
            return;
        }
        Event::Failed(Some(seq), ref e) if crate::screens::item::failed(s, tx, seq, e) => return,
        Event::Project(seq, page) => {
            s.page_asks.remove(&seq);
            crate::screens::project::landed(s, seq, page.map(|p| *p));
            ask_thumbs(s);
            return;
        }
        Event::Deleted(seq, rows) => {
            s.page_asks.remove(&seq);
            crate::screens::deleted::landed(s, seq, rows);
            return;
        }
        Event::Todo(seq, read) => {
            crate::screens::todo::landed(s, seq, read);
            ask_thumbs(s);
            return;
        }
        // «Novo projeto» and «Vincular repositórios»: only the dialog changes; an answer to a request
        // that is no longer its own disappears, never into the field.
        Event::Accounts(seq, accounts) => {
            crate::screens::new_project::accounts(s, seq, accounts);
            return;
        }
        Event::Repos(seq, r) => {
            crate::screens::new_project::listed(s, tx, seq, r);
            return;
        }
        Event::Imported {
            seq,
            made,
            not_made,
        } => {
            crate::screens::new_project::imported(s, tx, seq, made, not_made);
            return;
        }
        // The footer changes only for this project's repositories (each one's sentence and the
        // count).
        Event::Linked {
            seq,
            not_linked,
            read,
        } => {
            let merged = s.chat.shell.host.with_project(&read, s.chat.shell.wall);
            crate::screens::new_project::linked(s, tx, seq, not_linked, read.failed);
            match merged {
                Some(h) => Event::Host(h),
                None => return,
            }
        }
        Event::Done(seq) if s.new_project_asks.contains(&seq) => {
            crate::screens::new_project::created(s, tx, seq);
            return;
        }
        Event::Failed(Some(seq), e) if s.new_project_asks.contains(&seq) => {
            crate::screens::new_project::failed(s, seq, e);
            return;
        }
        Event::Picture(sha, pixels) => {
            crate::screens::viewer::arrived(s, &sha, pixels);
            return;
        }
        Event::Found(seq, found) => {
            crate::screens::palette::landed(s, tx, seq, *found);
            return;
        }
        // Deleted for good: its items leave the search's recents, and the project list over one of
        // its items closes.
        Event::Removed(id) => {
            crate::screens::palette::forget_message(s, id);
            if s.picker.as_ref().is_some_and(|p| p.message == id) {
                s.picker = None;
            }
            crate::screens::item::removed(s, tx, id);
            // «Ver no chat» was looking for it: stops loading the history.
            s.chat.stream.seeking.take_if(|m| *m == id);
            ev
        }
        // A search that failed: it disappears, never into the field.
        Event::Failed(Some(seq), _) if s.finds.contains(&seq) => {
            crate::screens::palette::failed(s, seq);
            return;
        }
        // A page request: says so on the page, if it is still its own; otherwise it disappears.
        // Never into the field.
        Event::Failed(Some(seq), _) if s.page_asks.remove(&seq) => {
            crate::screens::project::failed(s, seq);
            crate::screens::deleted::failed(s, seq);
            settings::not_read(s, seq);
            settings::focus_program_if_shown(s, tx);
            crate::screens::item::not_read(s, seq);
            return;
        }
        Event::Settings(seq, data) => {
            s.page_asks.remove(&seq);
            settings::landed(s, seq, *data);
            settings::focus_program_if_shown(s, tx);
            return;
        }
        Event::Installed(list) => {
            settings::installed(s, tx, list);
            return;
        }
        Event::Saved(seq, what) => {
            settings::saved(s, seq, what);
            if s.settings.guidance.status == GuidanceStatus::SavedNow
                && what == crate::worker::Setting::Guidance
            {
                let tr = crate::i18n::T(s.lang);
                tx.announce(tr.guidance_saved_now(), LiveRegion::Polite);
            }
            return;
        }
        // A setting that was not saved: said in settings, never into the field.
        Event::Failed(Some(seq), _) if s.settings.saving.contains_key(&seq) => {
            settings::failed(s, seq);
            let tr = crate::i18n::T(s.lang);
            tx.announce(
                format!("{}: {}", tr.setting_not_saved(), tr.create_no_answer()),
                LiveRegion::Assertive,
            );
            return;
        }
        Event::FirstRun(decided) => {
            settings::first_run(s, decided);
            s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
            return;
        }
        Event::FirstRunSkipped => {
            s.settings.first_run_looking = false;
            s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
            return;
        }
        // Every change the sidebar reports can change the open page.
        Event::Sidebar(inbox, mut rows) => {
            crate::screens::color::listed(s, &mut rows);
            crate::screens::project::refresh(s);
            crate::screens::item::ask(s);
            crate::screens::deleted::ask(s);
            crate::screens::todo::ask(s);
            Event::Sidebar(inbox, rows)
        }
        // The lines of the projects a note touched take the place of theirs; the open page is read
        // again only if it is one of them.
        Event::SidebarRows(inbox, rows) => {
            let (inbox, mut rows, page) = touched(s, inbox, rows);
            crate::screens::color::listed(s, &mut rows);
            if page {
                crate::screens::project::refresh(s);
            }
            crate::screens::item::ask(s);
            crate::screens::deleted::ask(s);
            crate::screens::todo::ask(s);
            Event::Sidebar(inbox, rows)
        }
        // The items of the message that changed stay as they are now in the search's recents. The
        // cards a newly organized note replaced or completed arrive here too, after its `Finished`.
        Event::Changed(ref card) => {
            crate::screens::palette::refresh_recent(s, card);
            ev
        }
        Event::Captured(seq, ref card) => {
            crate::screens::project::captured(s, seq, card.message.id);
            // Written while the chat shows the past: the chat goes back to the end, where it is.
            if s.chat.stream.more_below {
                crate::screens::history::to_latest(s);
            }
            ev
        }
        Event::Moved { seq, was, now } => {
            crate::screens::picker::moved(s, tx, seq, was, now);
            crate::screens::item::moved(s, tx, was, now);
            crate::screens::palette::moved_recent(s, was, now);
            return;
        }
        Event::Edited { seq, was, now } => {
            crate::screens::item::edited(s, tx, seq, was, now);
            crate::screens::palette::moved_recent(s, was, now);
            return;
        }
        // The move request answered: the list that was waiting for it closes; the 8 s «Desfazer»
        // that was waiting goes away.
        // A note written on the page that was not saved (or not shown): the line does not keep
        // saying «Organizando».
        Event::Done(seq) | Event::Failed(Some(seq), _) => {
            if let Event::Failed(_, e) = &ev {
                crate::screens::picker::failed(s, tx, seq, e);
                crate::screens::project::not_captured(s, seq);
                crate::screens::settings::not_looked_up(s, seq);
            }
            crate::screens::picker::answered(s, tx, seq);
            crate::screens::picker::undo_answered(s, seq);
            ev
        }
        ev => ev,
    };
    // The sentence of a renamed repository names its project: the links as they are now.
    let relink = matches!(ev, Event::Host(crate::health::HostHealth::Failed { .. }));
    if let Event::Removed(id) = &ev {
        crate::screens::viewer::note_removed(s, tx, *id);
    }
    let tr = crate::i18n::T(s.lang);
    let c = &mut s.chat;
    let before = Heard::of(c);
    let finished = match &ev {
        Event::Finished(card, _) => Some(card.clone()),
        _ => None,
    };
    let loaded = matches!(ev, Event::Loaded(_));
    let host_done = matches!(&ev, Event::Host(h) if *h != crate::health::HostHealth::Reading);
    let sidebar = matches!(ev, Event::Sidebar(..) | Event::Loaded(_));
    let older = matches!(ev, Event::Older(_) | Event::Jumped(_));
    change(c, tx, &tr, ev);
    if let Some((text, how)) = before.news(c, finished.as_ref(), &tr) {
        tx.announce(text, how);
    }
    if sidebar {
        crate::screens::palette::forget_gone_projects(s);
    }
    if older {
        crate::nav::seek_more(s, tx);
    }
    // Chat read for the first time: what settings store (for the model menu) and the first launch,
    // which only chooses if no program was saved.
    if host_done && matches!(s.screen, crate::state::Screen::Settings(_)) {
        settings::refresh(s);
    }
    // With the project page open, the issues and PRs and the «lidos há» come from the new cache.
    if host_done && matches!(s.screen, crate::state::Screen::Project(_)) {
        crate::screens::project::refresh(s);
    }
    if loaded {
        crate::screens::deleted::ask(s);
        crate::screens::todo::ask(s);
    }
    if loaded && !s.settings.started {
        s.settings.started = true;
        settings::refresh(s);
        if let Some(w) = &s.worker {
            let _ = w.send(Job::FirstRun);
        }
    }
    ask_thumbs(s);
    let c = &mut s.chat;
    if relink && let Some(w) = &s.worker {
        let tagged = crate::view::composer::tagged_projects(&crate::view::composer::note_of(c));
        let _ = w.send(Job::LoadSource(tagged));
    }
}

/// What the screen reader has already heard, to say only what changed: the banner, the field's
/// error, the last attachment refusal and the delete error.
pub(crate) struct Heard {
    banner: Option<crate::health::Banner>,
    send_error: Option<SendError>,
    refused: Option<(u64, usize)>,
    purge_failed: bool,
}

impl Heard {
    pub(crate) fn of(c: &Chat) -> Self {
        Heard {
            banner: crate::health::banner(&c.shell.health),
            send_error: c.composer.send_error.clone(),
            refused: c.composer.refused.as_ref().map(|r| (r.batch, r.count)),
            purge_failed: purge_failed(c),
        }
    }

    /// One sentence only, the most urgent: what was not saved, attached or deleted interrupts; the
    /// new banner and a note's result wait for the person to stop.
    pub(crate) fn news(
        &self,
        c: &Chat,
        finished: Option<&Card>,
        tr: &crate::i18n::T,
    ) -> Option<(String, LiveRegion)> {
        let joined = |what: &str, why: &str| format!("{what}: {why}");
        if let Some(e) = &c.composer.send_error
            && self.send_error.as_ref() != Some(e)
        {
            let (what, why) = crate::view::composer::error_parts(tr, e);
            return Some((joined(what, why), LiveRegion::Assertive));
        }
        if let Some(r) = &c.composer.refused
            && self.refused != Some((r.batch, r.count))
        {
            let why = tr.not_attached_why(r.name.as_deref(), r.count, (!r.mixed).then_some(r.why));
            return Some((joined(tr.not_attached(), &why), LiveRegion::Assertive));
        }
        if purge_failed(c) && !self.purge_failed {
            return Some((
                joined(tr.not_purged(), tr.purge_no_answer()),
                LiveRegion::Assertive,
            ));
        }
        let banner = crate::health::banner(&c.shell.health);
        if let Some(b) = &banner
            && self.banner.as_ref() != Some(b)
        {
            return Some((crate::view::banner::sentence(c, b, tr), LiveRegion::Polite));
        }
        let card = finished?;
        let text = match card.state {
            MessageState::Structured => {
                joined(tr.organized(), &crate::view::result::what_saved(card, tr))
            }
            MessageState::Unstructured(ibid_core::model::StructureFailure::Cancelled) => {
                tr.heard_cancelled().into()
            }
            MessageState::Unstructured(why) => joined(
                tr.not_organized(),
                &tr.failure(why, c.shell.provider.as_deref()),
            ),
            MessageState::Waiting | MessageState::AwaitingAnswer => return None,
        };
        Some((text, LiveRegion::Polite))
    }
}

fn purge_failed(c: &Chat) -> bool {
    c.stream
        .purge
        .as_ref()
        .is_some_and(|d| matches!(d.error, Some((Job::Purge(_), _))))
}

/// The images on show (the messages, the open page's rows and the panel's item) that have no
/// thumbnail nor request yet: one request only.
fn ask_thumbs(s: &mut State) {
    let Some(w) = &s.worker else { return };
    let mut lines: Vec<&CardLine> = Vec::new();
    match &s.screen {
        Screen::Project(p) => {
            if let Some(page) = &p.page {
                let kinds = page
                    .sections
                    .iter()
                    .flat_map(|x| x.listed.iter().chain(&x.past));
                lines.extend(kinds.chain(&page.dated).chain(&page.inactive));
            }
        }
        Screen::Todo(p) => lines.extend(p.sections.iter().flatten().flat_map(|x| &x.rows)),
        _ => {}
    }
    lines.extend(
        s.panel
            .iter()
            .filter_map(|p| p.page.as_ref())
            .map(|p| &p.line),
    );
    let stream = &mut s.chat.stream;
    let sent = stream.cards.iter().flat_map(|k| &k.message.attachments);
    let mut missing = Vec::new();
    for sha in lines
        .into_iter()
        .flat_map(|l| &l.images)
        .chain(sent.map(|a| &a.sha256))
    {
        if !stream.thumbs.contains_key(sha) {
            stream.thumbs.insert(sha.clone(), None);
            missing.push(sha.clone());
        }
    }
    if !missing.is_empty() {
        let _ = w.send(Job::Thumbs(missing));
    }
}

fn change(c: &mut Chat, tx: &mut Tx, tr: &crate::i18n::T, ev: Event) {
    match ev {
        Event::Loaded(fresh) => {
            let fresh = *fresh;
            // The layout is already in place from the start (`load::layout`): a read asked before
            // the person's last change does not bring the old choice back.
            if c.shell
                .layout_asked
                .is_none_or(|chosen| c.shell.reloading.is_some_and(|read| read > chosen))
            {
                c.shell.collapsed = fresh.shell.collapsed;
                c.shell.sidebar_hidden = fresh.shell.sidebar_hidden;
                c.shell.page_order = fresh.shell.page_order;
                c.shell.theme = fresh.shell.theme;
            }
            c.stream.cards = fresh.stream.cards;
            c.stream.more_above = fresh.stream.more_above;
            c.shell.inbox_open = fresh.shell.inbox_open;
            c.shell.projects = fresh.shell.projects;
            c.shell.now = fresh.shell.now;
            c.shell.wall = c.shell.wall.max(fresh.shell.now);
            c.shell.tz = fresh.shell.tz;
            if c.shell
                .item_opening_asked
                .is_none_or(|chosen| c.shell.reloading.is_some_and(|read| read > chosen))
            {
                c.shell.item_opening = fresh.shell.item_opening;
            }
            if c.shell
                .content_width_asked
                .is_none_or(|saved| c.shell.reloading.is_some_and(|read| read > saved))
                && c.shell.width_drag.is_none()
            {
                c.shell.content_width = fresh.shell.content_width;
            }
            c.composer.source = fresh.composer.source;
            c.shell.stale = fresh.shell.stale;
            c.shell.loaded = true;
            c.shell.reloading = None;
            c.shell.load_failed = false;
            c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
            drop_closed_drafts(c);
            sync_popup(c, None);
        }
        Event::Captured(seq, card) => {
            c.composer.sending.retain(|(s, ..)| *s != seq);
            upsert(c, card, true);
            // Away in the past, the newest page asked for in `apply` goes to the end when it lands.
            if !c.stream.more_below {
                tx.scroll_to_bottom("stream");
            }
            close_if_saved(c, tx);
        }
        Event::Started(id) => {
            c.stream.started.insert(id, c.shell.clock);
            // A «Cancelar» pressed late (the note had already finished) does not count for this
            // time.
            c.stream.cancelling.remove(&id);
            c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        }
        Event::ImagesNotRead(id) => {
            c.stream.images_not_read.insert(id);
            c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        }
        Event::Thumb(sha, thumb) => {
            c.stream.thumbs.insert(sha, thumb);
            c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        }
        Event::Finished(card, took) => {
            // Whoever structures notes finished again: a new failure from it shows up again.
            c.shell.organizer_error = None;
            c.stream.started.remove(&card.message.id);
            // Structured or cancelled: the «Cancelando…» ends with what the worker reported.
            c.stream.cancelling.remove(&card.message.id);
            c.stream.took.insert(card.message.id, took);
            upsert(c, card, false);
        }
        // Redraws only a loaded card: an old message, outside the page, does not enter at the end.
        Event::Changed(card) => {
            if let Some(k) = c
                .stream
                .cards
                .iter_mut()
                .find(|k| k.message.id == card.message.id)
            {
                *k = card;
                c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
                drop_closed_drafts(c);
            }
        }
        Event::Removed(id) => {
            c.stream.cards.retain(|k| k.message.id != id);
            // Nothing of it stays in memory: counts, errors, answer field, menu and dialog.
            c.stream.took.remove(&id);
            c.stream.expanded.remove(&id);
            c.stream.full_text.remove(&id);
            c.stream.all_items.remove(&id);
            c.stream.images_not_read.remove(&id);
            c.stream.card_errors.remove(&id);
            c.stream.drafts.remove(&id);
            c.stream.menu.take_if(|m| *m == id);
            // Deleted through the dialog: focus goes to the compose field (the "more" left with
            // it).
            if c.stream.purge.take_if(|p| p.id == id).is_some() {
                tx.focus("field", false);
            }
            // The thumbnails only it used leave with it.
            let used: std::collections::HashSet<&str> = c
                .stream
                .cards
                .iter()
                .flat_map(|k| &k.message.attachments)
                .map(|a| a.sha256.as_str())
                .collect();
            c.stream.thumbs.retain(|sha, _| used.contains(sha.as_str()));
            c.stream.started.remove(&id);
            c.stream.cancelling.remove(&id);
            c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        }
        Event::Preview(id, p) => {
            if let Some(d) = c.stream.purge.as_mut().filter(|d| d.id == id) {
                d.preview = Some(p);
                d.error = None;
            }
        }
        Event::Older(older) => crate::view::stream::older_into(c, tx, older, PAGE),
        Event::Newer(newer) => crate::load::add_newer(c, newer, PAGE),
        Event::Jumped(page) => crate::view::stream::jumped(c, tx, tr, *page),
        Event::Days(days) => {
            c.stream.days = days;
            c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        }
        Event::Sidebar(inbox, rows) => {
            c.shell.inbox_open = inbox;
            c.shell.projects = rows;
        }
        Event::Questions(open) => c.shell.questions = open,
        // Made a whole `Sidebar` in `apply`.
        Event::SidebarRows(..) => {}
        Event::Source(src) => {
            c.composer.source = src;
            sync_popup(c, None);
        }
        Event::Created(offer) => crate::view::popup::created(c, &offer),
        Event::Model(p) => {
            c.shell.queued = p.is_none();
            c.shell.provider = p;
            c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        }
        Event::Done(seq) if c.shell.retrying == Some(seq) => {
            c.shell.retrying = None;
            // Still offline: the banner says it tried, and when. If it came back, there is nothing
            // to say.
            if c.shell.health.down_since().is_some() {
                c.shell.retried_at = Some(c.shell.wall);
            }
        }
        Event::Done(seq) => match c.stream.acting.remove(&seq) {
            // A card request: its error goes away; only the saved answer takes its draft with it.
            Some((id, job)) => {
                c.stream.card_errors.remove(&id);
                if matches!(job, Job::Answer(..) | Job::Dismiss(_)) {
                    c.stream.drafts.remove(&id);
                }
                c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
            }
            // Another request finished well: clears the error of another request, not «Não
            // guardada».
            None => {
                c.composer.send_error.take_if(|e| *e != SendError::Note);
            }
        },
        Event::Failed(seq, e) => failed(c, tx, seq, e),
        Event::Provider(h) => {
            // An attempt holds for the outage in which it was made: another outage (or the return)
            // forgets it.
            if h.down_since().is_none() || h.down_since() != c.shell.health.down_since() {
                c.shell.retried_at = None;
            }
            c.shell.health = h;
            c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        }
        Event::Host(h) => {
            if h != crate::health::HostHealth::Reading {
                c.shell.host_asked = false;
            }
            if matches!(h, crate::health::HostHealth::Failed { .. }) {
                c.shell.host_failed_at = Some(c.shell.wall);
            }
            c.shell.host = h;
        }
        Event::Stale(all) => {
            c.shell.stale = all;
            c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        }
        // Handled in `apply`, before the chat.
        Event::Project(..)
        | Event::Deleted(..)
        | Event::Todo(..)
        | Event::Settings(..)
        | Event::Installed(_)
        | Event::Saved(..)
        | Event::FirstRun(_)
        | Event::FirstRunSkipped
        | Event::Found(..)
        | Event::Moved { .. }
        | Event::Edited { .. }
        | Event::Accounts(..)
        | Event::Repos(..)
        | Event::Imported { .. }
        | Event::Linked { .. }
        | Event::Picture(..)
        | Event::Item(..) => {}
    }
}

/// Asks for the GitHub read, if none is in progress; says whether it asked.
pub(crate) fn read_host(c: &mut Chat, w: &crate::worker::Worker) -> bool {
    if c.shell.host_asked || w.send(Job::ReadHost).is_err() {
        return false;
    }
    c.shell.host_asked = true;
    true
}

/// Puts the card in place of the one for the same message. Without it: the note that was just saved
/// (`new`) goes to the end; another one, in message order, if it fits in the loaded page (it is
/// newer than the first, or there is nothing above). One older than the page stays out: it would
/// enter at the end and become the Ctrl Z target.
fn upsert(c: &mut Chat, card: Card, new: bool) {
    let id = card.message.id;
    match c.stream.cards.iter_mut().find(|k| k.message.id == id) {
        Some(k) => *k = card,
        // The chat shows the past: the note comes with the newest page (`Job::Jump(None)`).
        None if new && c.stream.more_below => return,
        None if new => c.stream.cards.push(card),
        None => {
            let above = c.stream.more_above
                && c.stream
                    .cards
                    .first()
                    .is_some_and(|f| id.0 < f.message.id.0);
            if above {
                return;
            }
            let at = c.stream.cards.partition_point(|k| k.message.id.0 < id.0);
            c.stream.cards.insert(at, card);
        }
    }
    c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
    drop_closed_drafts(c);
}

/// The text answer of a card with no open question (answered, discarded) has nowhere left to go: it
/// leaves, and does not hold Ctrl Z as if the person were still writing.
fn drop_closed_drafts(c: &mut Chat) {
    let cards = &c.stream.cards;
    c.stream.drafts.retain(|id, _| {
        cards
            .iter()
            .find(|k| k.message.id == *id)
            .is_none_or(|k| k.question.is_some())
    });
}

/// Only the request that failed changes: its note goes back to the field, whole and with the marks;
/// one from a card says why under it (or in the delete dialog) and leaves the card as it was.
fn failed(c: &mut Chat, tx: &mut Tx, seq: Option<Seq>, e: JobError) {
    // The chat read did not come: the stream says so (the 60 s request reads again).
    if seq.is_some() && seq == c.shell.reloading {
        c.shell.reloading = None;
        c.shell.load_failed = !c.shell.loaded;
        c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        return;
    }
    if let Some((id, job)) = seq.and_then(|seq| c.stream.acting.remove(&seq)) {
        let dialog = matches!(job, Job::Preview(_) | Job::Purge(_));
        match c.stream.purge.as_mut().filter(|d| d.id == id && dialog) {
            Some(d) => d.error = Some((job, e)),
            // The note is already gone (deleted): the error that arrived later has nowhere to
            // stay.
            None if !c.stream.cards.iter().any(|k| k.message.id == id)
                // An old note's question answered on a project page keeps its error.
                && !c.shell.questions.iter().any(|q| q.message == id) => {}
            None => {
                c.stream.card_errors.insert(id, (job, e));
            }
        }
        c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        return;
    }
    if let Some(at) = seq.and_then(|seq| c.composer.sending.iter().position(|(s, ..)| *s == seq)) {
        let (_, note, images) = c.composer.sending.remove(at);
        // Saved (only not shown): nothing goes back, not even the images, and closing carries on.
        if e != JobError::NotShown {
            // Not saved: the window stays open, with the text back.
            c.shell.closing = false;
            crate::attach::put_back(c, note, images);
        }
        close_if_saved(c, tx);
    }
    if seq.is_none() {
        // Whoever structures notes stopped: the count would stop at a number that no longer moves.
        c.stream.started.clear();
        c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        // Again for the same cause: the line does not repeat every minute.
        if c.shell.organizer_error.as_ref() == Some(&e) {
            return;
        }
        c.shell.organizer_error = Some(e.clone());
    }
    c.composer.send_error = match e {
        JobError::Note => Some(SendError::Note),
        JobError::NotShown => Some(SendError::NotShown),
        JobError::Project(n) => Some(SendError::Project(n)),
        JobError::Person(n) => Some(SendError::Person(n)),
        JobError::Older => {
            c.stream.loading_older = false;
            c.stream.loading_newer = false;
            // «Ver no chat» does not wait for a page that will not come.
            c.stream.seeking = None;
            return;
        }
        JobError::Undo(_) | JobError::Store(_) => Some(SendError::Store),
        // Only a stale popup asks to colour an excluded project: the popup goes with its row.
        JobError::Color(_) => return,
        JobError::Panicked => Some(SendError::Internal),
        // Said in settings or in the model menu (`apply`), never in the field.
        JobError::Setting(_) => return,
        // Said on the item's line, never in the field; a request that no longer holds disappears.
        JobError::Move(_) | JobError::Item(_) | JobError::Edit(_) => return,
        // Said on the project's page or on its row in «Excluídos».
        JobError::ProjectTrash(_) => return,
    };
}

/// Some read finished, and the «lidos há» it left moves with the clock.
fn reading_ages(host: &crate::health::HostHealth) -> bool {
    use crate::health::HostHealth::*;
    matches!(host, Read { .. } | Failed { .. } | NotRead)
}

/// On every frame (and when it asks to wake): the seconds of "Organizando", the day of "Hoje" by
/// the wall clock (which also moves while the computer sleeps) and, every `RETRY_EVERY`, the ones
/// left without a model answer. `t`: the frame clock, in seconds.
pub fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let State {
        screen,
        chat,
        worker,
        retry_at,
        host_at,
        now,
        copied,
        moved,
        panel,
        settings,
        projects,
        ..
    } = s;
    // The chat holds on every screen with a compose field: the clocks, the 60 s request and the
    // GitHub read also move with a project page open.
    let mut changed = false;
    let mut new_day = false;
    if let Screen::Project(p) = screen {
        if let Some(key) = p.reveal.take() {
            // A row a read revealed is also chosen: the focus goes to it.
            if std::mem::take(&mut p.reveal_focus) {
                tx.focus(key.clone(), true);
            }
            tx.scroll_into_view(key);
        }
        // The page's arrows and Enter act: focus on a row, or nowhere (they walk from the chosen
        // one). In a field or another control, no: the key hint disappears. In the open item panel,
        // the arrows walk through the items and it follows.
        let acts = match tx.focused() {
            None => true,
            Some(k) => {
                crate::screens::project::rows(p)
                    .iter()
                    .any(|r| r.key() == k)
                    || (panel.is_some() && k == crate::screens::item::KEY)
            }
        };
        if p.keys_act != acts {
            p.keys_act = acts;
            changed = true;
        }
    }
    let (true, c) = (screen.live(), chat) else {
        return changed;
    };
    let ticked = c
        .stream
        .started
        .values()
        .any(|at| (c.shell.clock - at).floor() != (t - at).floor());
    c.shell.clock = t;
    if ticked {
        c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        changed = true;
    }
    if let Some(now) = now {
        let wall = now();
        // "lidos há 2 min" moves minute by minute.
        if wall.timestamp() / 60 != c.shell.wall.timestamp() / 60 {
            changed = true;
        }
        c.shell.wall = wall;
        if reading_ages(&c.shell.host) {
            let left = 60 - wall.timestamp().rem_euclid(60);
            tx.wake_after(Duration::from_secs(left as u64));
        }
        let local = wall.with_timezone(&c.shell.tz);
        if local.date_naive() != c.shell.now.with_timezone(&c.shell.tz).date_naive() {
            c.shell.now = wall;
            changed = true;
            new_day = true;
        }
        let midnight = local
            .date_naive()
            .succ_opt()
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .and_then(|m| m.and_local_timezone(c.shell.tz).single());
        if let Some(m) = midnight {
            tx.wake_at_wall_time(m.with_timezone(&Utc).into());
        }
    }
    // «Copiado» goes back to «Copiar» after two seconds.
    let (back, mut next) = crate::clip::tick(copied, t);
    changed |= back;
    // «Verificar de novo» stops turning once its least time is over.
    let (stopped, turn_left) = crate::screens::settings::tick(settings, t);
    changed |= stopped;
    if let Some(left) = turn_left {
        next = Some(next.map_or(left, |n| n.min(left)));
    }
    // After the 8 s of «Desfazer», the «Mover» link comes back, and the focus that was on the
    // button goes to it.
    let was = moved.as_ref().map(|m| m.now);
    let (gone, undo_left) = crate::screens::picker::tick(moved, t);
    if gone {
        c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
        changed = true;
        let card = was.and_then(|now| {
            let c = c
                .stream
                .cards
                .iter()
                .find(|c| c.lines.iter().any(|l| l.claim.id == now));
            c.map(|c| (now, c.message.id))
        });
        if let Some((now, msg)) = card
            && tx.focused() == Some(crate::screens::picker::undo_key(now, msg).as_str())
        {
            tx.focus_when_shown(crate::screens::picker::link_key(now, msg), true);
        }
    }
    if let Some(left) = undo_left {
        next = Some(next.map_or(left, |n| n.min(left)));
    }
    // The 8 s after excluding a project.
    let (ended, strip_left) = crate::screens::project_acts::tick(projects, t);
    changed |= ended;
    if let Some(left) = strip_left {
        next = Some(next.map_or(left, |n| n.min(left)));
    }
    if let Some(w) = worker {
        let at = *retry_at.get_or_insert(t + RETRY_EVERY);
        if t >= at {
            let _ = w.send(Job::RetryStalled);
            // The chat has not been read yet (the first read failed): reads again.
            if !c.shell.loaded && c.shell.reloading.is_none() {
                c.shell.reloading = w.send(Job::Reload).ok();
            }
            *retry_at = Some(t + RETRY_EVERY);
        }
        let retry = retry_at.map_or(RETRY_EVERY, |at| at - t);
        next = Some(next.map_or(retry, |n| n.min(retry)));
        // On open and every 15 minutes; with a read in progress, this time it does not read.
        let at = *host_at.get_or_insert(t);
        if t >= at {
            read_host(c, w);
            *host_at = Some(t + HOST_EVERY);
        }
        let to_read = host_at.map_or(HOST_EVERY, |a| a - t);
        next = Some(next.map_or(to_read, |n| n.min(to_read)));
    }
    for at in c.stream.started.values() {
        let tick = 1.0 - (t - at).rem_euclid(1.0);
        next = Some(next.map_or(tick, |n| n.min(tick)));
    }
    // An image read that goes past 20 s: the hint now offers to cancel.
    if let Some(since) = c.composer.reading_since {
        let left = since + crate::attach::CANCEL_AFTER - t;
        if left > 0.0 {
            next = Some(next.map_or(left, |n| n.min(left)));
        } else if left > -1.0 {
            changed = true;
        }
    }
    if let Some(next) = next {
        tx.wake_after(Duration::from_secs_f64(next.max(0.001)));
    }
    // What was due tomorrow is due today.
    if new_day {
        crate::screens::todo::ask(s);
    }
    changed
}

#[cfg(test)]
mod tests {
    mod window_side {
        use std::cell::Cell;
        use std::rc::Rc;

        use chrono::{DateTime, Utc};
        use rune::{Key, KeyEvent, Mods, Runtime, TextEdit};

        use crate::events::apply;
        use crate::sample::Notes;
        use crate::state::{Chat, Screen, SendError, State};
        use crate::testing::{chat_of, chat_rt, chat_state, key, text_of};
        use crate::worker::{Event, Job, JobError, Worker};

        fn note(text: &str, pill: &str) -> TextEdit {
            let mut f = TextEdit::new("").rich();
            f.insert(text);
            f.insert_pill(pill, pill);
            f
        }

        fn tell(rt: &mut Runtime<State>, ev: Event) {
            rt.update(move |s, tx| apply(s, tx, ev));
            rt.frame(0.016);
        }

        fn pills(f: &TextEdit) -> Vec<String> {
            f.pills()
                .map(|(r, id)| format!("{id}@{}", r.start))
                .collect()
        }

        /// The screen reader hears what arrives without the person looking: results and banners
        /// calmly, what was not saved right away. A banner that did not change is not said again.
        #[test]
        fn results_banners_and_failures_are_announced() {
            use crate::health::ProviderHealth;
            use rune::LiveRegion::{Assertive, Polite};
            let notes = crate::sample::board_01();
            let chat = notes.chat();
            let last = chat
                .stream
                .cards
                .iter()
                .rev()
                .find(|c| c.state == ibid_core::model::MessageState::Structured)
                .unwrap()
                .clone();
            let mut rt = chat_rt(chat);
            rt.take_announcements();
            tell(
                &mut rt,
                Event::Finished(last, std::time::Duration::from_secs(4)),
            );
            let heard = rt.take_announcements();
            assert_eq!(heard.len(), 1, "{heard:?}");
            assert_eq!(heard[0].1, Polite);
            assert!(heard[0].0.starts_with("Organizada: "), "{heard:?}");
            let offline = ProviderHealth::Offline {
                since: chrono::DateTime::parse_from_rfc3339("2026-12-18T17:20:00Z")
                    .unwrap()
                    .to_utc(),
            };
            tell(&mut rt, Event::Provider(offline.clone()));
            assert_eq!(
                rt.take_announcements(),
                vec![(
                    "Sem rede. As notas são salvas e organizadas quando a rede voltar.".to_owned(),
                    Polite
                )]
            );
            tell(&mut rt, Event::Provider(offline));
            assert!(rt.take_announcements().is_empty(), "same banner");
            tell(&mut rt, Event::Failed(Some(7), JobError::Note));
            assert_eq!(
                rt.take_announcements(),
                vec![(
                    "Não salva: o banco de notas não respondeu. O texto continua no campo; Enter tenta de novo."
                        .to_owned(),
                    Assertive
                )]
            );
        }

        /// «Ver no chat» waiting for older notes whose read failed: it stops waiting, so a later
        /// page of older notes does not jump the view to it.
        #[test]
        fn a_failed_read_of_older_notes_ends_the_seek() {
            let mut chat = Chat::default();
            chat.stream.seeking = Some(ibid_core::ids::MessageId::new(
                chrono::DateTime::parse_from_rfc3339("2026-12-18T14:02:00Z")
                    .unwrap()
                    .to_utc(),
            ));
            chat.stream.loading_older = true;
            let mut rt = chat_rt(chat);
            tell(&mut rt, Event::Failed(Some(90), JobError::Older));
            assert!(!chat_of(&rt).stream.loading_older);
            assert_eq!(chat_of(&rt).stream.seeking, None);
        }

        /// «Não salva» only goes away by writing or sending; the error of whoever structures
        /// notes shows up once per cause, not every minute.
        #[test]
        fn the_error_line_keeps_not_saved_and_says_an_organizer_error_once() {
            let mut rt = chat_rt(Chat {
                composer: crate::state::Composer {
                    send_error: Some(SendError::Note),
                    ..Default::default()
                },
                ..Default::default()
            });
            tell(&mut rt, Event::Failed(Some(90), JobError::Older));
            assert_eq!(
                chat_of(&rt).composer.send_error,
                Some(SendError::Note),
                "the earlier ones"
            );
            tell(&mut rt, Event::Done(91));
            assert_eq!(
                chat_of(&rt).composer.send_error,
                Some(SendError::Note),
                "another request"
            );
            let busy = || JobError::Store(ibid_core::ports::StoreError::Backend("travado".into()));
            rt.update(|s, _| {
                if let (Screen::Chat, c) = (&s.screen, &mut s.chat) {
                    c.composer.send_error = None;
                }
            });
            tell(&mut rt, Event::Failed(None, busy()));
            assert_eq!(chat_of(&rt).composer.send_error, Some(SendError::Store));
            rt.update(|s, _| {
                if let (Screen::Chat, c) = (&s.screen, &mut s.chat) {
                    c.composer.send_error = None;
                }
            });
            tell(&mut rt, Event::Failed(None, busy()));
            assert_eq!(
                chat_of(&rt).composer.send_error,
                None,
                "same cause again: no repeat"
            );
            tell(&mut rt, Event::Failed(None, JobError::Panicked));
            assert_eq!(
                chat_of(&rt).composer.send_error,
                Some(SendError::Internal),
                "another cause"
            );
        }

        /// Before the first chat read there is no first-use screen; if it fails, its sentence, and
        /// the 60 s request reads again.
        #[test]
        fn the_first_load_shows_no_first_use_screen_and_a_failure_says_so_and_is_retried() {
            let (worker, inbox) = Worker::idle();
            let seq = worker.send(Job::Reload).unwrap();
            let chat = Chat {
                shell: crate::state::Shell {
                    reloading: Some(seq),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut rt = chat_rt(chat);
            rt.update(|s, _| s.worker = Some(worker));
            rt.frame(0.016);
            assert!(rt.find("empty-title").is_none(), "not read yet");
            tell(
                &mut rt,
                Event::Failed(
                    Some(seq),
                    JobError::Store(ibid_core::ports::StoreError::Backend("travado".into())),
                ),
            );
            assert!(rt.find("empty-title").is_none());
            assert_eq!(
                text_of(&rt, "load-failed"),
                "O banco de notas não respondeu ao carregar as notas. O ibid tenta de novo a cada minuto."
            );
            assert_eq!(
                chat_of(&rt).composer.send_error,
                None,
                "it is not the field that failed"
            );
            let _ = inbox.try_iter().count();
            rt.update(|s, tx| {
                crate::events::poll(s, 0.0, tx);
                crate::events::poll(s, 61.0, tx);
            });
            assert!(
                inbox.try_iter().any(|(_, j)| j == Job::Reload),
                "the 60 s request reads the chat again"
            );
            tell(&mut rt, Event::Loaded(Box::default()));
            assert!(rt.find("load-failed").is_none());
            assert!(
                rt.find("empty-title").is_some(),
                "read and empty: first use"
            );
        }

        /// 56 notes, the oldest one stalled: structured outside the loaded page, it does not enter
        /// at the end of the stream nor become the Ctrl Z target; one that fits among the loaded
        /// ones takes its place.
        #[test]
        fn a_card_outside_the_loaded_page_does_not_land_at_the_end() {
            use crate::view::actions::undo_target;
            let notes = Notes::new();
            let first = notes.note("a mais antiga: migração parada", None);
            for n in 1..56 {
                notes.note(
                    &format!("nota {n}: ação"),
                    Some(Ok(crate::sample::reply(
                        &[crate::sample::item("task", &format!("Ação {n}"), &[])],
                        &[],
                        None,
                    ))),
                );
            }
            let chat = notes.chat();
            assert!(chat.stream.more_above);
            assert!(!chat.stream.cards.iter().any(|c| c.message.id == first));
            let target = undo_target(&chat).map(|c| c.message.id);
            let fifth = chat.stream.cards[4].clone();
            let mut rt = chat_rt(chat);
            rt.update(|s, _| {
                if let (Screen::Chat, c) = (&s.screen, &mut s.chat) {
                    c.stream.cards.remove(4);
                }
            });
            let card = pollster::block_on(ibid_core::usecases::card_of(notes.store(), first))
                .unwrap()
                .unwrap();
            tell(
                &mut rt,
                Event::Finished(card, std::time::Duration::from_secs(4)),
            );
            let c = chat_of(&rt);
            assert!(
                !c.stream.cards.iter().any(|k| k.message.id == first),
                "outside the page"
            );
            assert_eq!(undo_target(c).map(|k| k.message.id), target);
            tell(
                &mut rt,
                Event::Finished(fifth.clone(), std::time::Duration::from_secs(4)),
            );
            assert_eq!(
                chat_of(&rt).stream.cards[4].message.id,
                fifth.message.id,
                "in its place"
            );
        }

        #[test]
        fn failed_sends_come_back_whole_in_order_with_their_pills_before_what_was_typed() {
            let mut chat = Chat {
                composer: crate::state::Composer {
                    sending: vec![
                        (1, note("primeira nota ", "#notas"), vec![]),
                        (2, note("segunda nota ", "@João"), vec![]),
                    ],
                    ..Default::default()
                },
                ..Default::default()
            };
            chat.composer.field.insert("depois");
            let mut rt = chat_rt(chat);
            tell(&mut rt, Event::Failed(Some(1), JobError::Note));
            tell(&mut rt, Event::Failed(Some(2), JobError::Note));
            let c = chat_of(&rt);
            assert_eq!(
                c.composer.field.text,
                "primeira nota #notas\nsegunda nota @João\ndepois"
            );
            assert_eq!(pills(&c.composer.field), ["#notas@14", "@João@34"]);
            assert!(c.composer.sending.is_empty());
            assert_eq!(c.composer.send_error, Some(SendError::Note));
        }

        #[test]
        fn two_failed_sends_into_an_empty_field_read_first_then_second() {
            let chat = Chat {
                composer: crate::state::Composer {
                    sending: vec![
                        (1, note("primeira nota ", "#notas"), vec![]),
                        (2, note("segunda nota ", "@João"), vec![]),
                    ],
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut rt = chat_rt(chat);
            tell(&mut rt, Event::Failed(Some(1), JobError::Note));
            tell(&mut rt, Event::Failed(Some(2), JobError::Note));
            let c = chat_of(&rt);
            assert_eq!(
                c.composer.field.text,
                "primeira nota #notas\nsegunda nota @João"
            );
            assert_eq!(pills(&c.composer.field), ["#notas@14", "@João@34"]);
        }

        #[test]
        fn a_failed_send_brings_its_images_back_once_and_a_stored_one_does_not() {
            use crate::attach::{Attached, Pending};
            let image = |id: u64| Attached {
                id,
                image: Pending {
                    mime: "image/png",
                    bytes: std::sync::Arc::new(vec![0x89, b'P', b'N', b'G']),
                    name: Some(format!("print do erro às 14h ({id}).png")),
                },
                thumb: None,
            };
            let chat = Chat {
                composer: crate::state::Composer {
                    sending: vec![
                        (
                            1,
                            note("primeira nota ", "#notas"),
                            vec![image(1), image(2)],
                        ),
                        (2, note("segunda nota ", "@João"), vec![image(3)]),
                    ],
                    attached: vec![image(4)],
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut rt = chat_rt(chat);
            let ids = |rt: &Runtime<State>| -> Vec<u64> {
                chat_of(rt).composer.attached.iter().map(|a| a.id).collect()
            };
            tell(&mut rt, Event::Failed(Some(1), JobError::Note));
            assert_eq!(
                ids(&rt),
                [1, 2, 4],
                "the note's come back before the ones attached later, like the text"
            );
            tell(&mut rt, Event::Failed(Some(1), JobError::Note));
            assert_eq!(ids(&rt), [1, 2, 4], "just once");
            tell(&mut rt, Event::Failed(Some(2), JobError::NotShown));
            assert_eq!(ids(&rt), [1, 2, 4], "saved: the images do not come back");
            assert!(chat_of(&rt).composer.sending.is_empty());
        }

        #[test]
        fn a_restored_note_starts_a_line_and_never_splits_what_was_written_glued_to_it() {
            let chat = Chat {
                composer: crate::state::Composer {
                    sending: vec![
                        (1, note("primeira nota ", "#notas"), vec![]),
                        (2, note("segunda nota ", "@João"), vec![]),
                    ],
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut rt = chat_rt(chat);
            tell(&mut rt, Event::Failed(Some(1), JobError::Note));
            // Written stuck to the end of the one that came back, with no line break.
            rt.update(|s, _| {
                if let (Screen::Chat, c) = (&s.screen, &mut s.chat) {
                    c.composer.field.set_caret(c.composer.field.text.len());
                    c.composer.field.insert("depois");
                }
            });
            tell(&mut rt, Event::Failed(Some(2), JobError::Note));
            assert_eq!(
                chat_of(&rt).composer.field.text,
                "primeira nota #notasdepois\nsegunda nota @João",
                "the second starts on a line and does not split what was written stuck to it"
            );
        }

        #[test]
        fn a_restore_point_left_inside_a_line_moves_past_the_end_of_that_line() {
            let chat = Chat {
                composer: crate::state::Composer {
                    sending: vec![
                        (1, note("primeira nota ", "#notas"), vec![]),
                        (2, note("segunda nota ", "@João"), vec![]),
                    ],
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut rt = chat_rt(chat);
            tell(&mut rt, Event::Failed(Some(1), JobError::Note));
            // The person changed everything: the old point (20) falls in the middle of the second
            // line.
            rt.update(|s, _| {
                if let (Screen::Chat, c) = (&s.screen, &mut s.chat) {
                    c.composer.field.clear();
                    c.composer
                        .field
                        .insert("ação\nmigração do banco de dados\nfim");
                }
            });
            tell(&mut rt, Event::Failed(Some(2), JobError::Note));
            assert_eq!(
                chat_of(&rt).composer.field.text,
                "ação\nmigração do banco de dados\nsegunda nota @João\nfim",
                "does not split the line the person wrote"
            );
        }

        #[test]
        fn removing_a_message_drops_the_thumbnails_only_it_used() {
            let notes = Notes::new();
            let png = crate::sample::print_png(16, 16);
            let shared = ("image/png".to_owned(), png.clone());
            let other = ("image/png".to_owned(), crate::sample::print_png(24, 16));
            let a = notes.note_with("print da migração", vec![shared.clone(), other], None);
            notes.note_with("o mesmo print, de novo", vec![shared], None);
            let mut chat = notes.chat();
            for att in chat
                .stream
                .cards
                .iter()
                .flat_map(|k| &k.message.attachments)
            {
                chat.stream.thumbs.insert(att.sha256.clone(), None);
            }
            assert_eq!(chat.stream.thumbs.len(), 2);
            let mut rt = chat_rt(chat);
            tell(&mut rt, Event::Removed(a));
            assert_eq!(
                chat_of(&rt).stream.thumbs.len(),
                1,
                "the one the other note uses stays"
            );
        }

        #[test]
        fn a_panicked_send_restores_its_own_text_and_the_next_captured_matches_its_stash() {
            let notes = Notes::new();
            notes.note("terceira nota: migração", None);
            let card = notes.chat().stream.cards.pop().unwrap();
            let mut chat = notes.chat();
            chat.stream.cards.clear();
            chat.composer.sending = vec![
                (1, note("primeira nota ", "#notas"), vec![]),
                (2, note("segunda nota ", "@João"), vec![]),
                (3, note("terceira nota: migração ", "@Ana"), vec![]),
            ];
            let mut rt = chat_rt(chat);
            tell(&mut rt, Event::Failed(Some(1), JobError::Panicked));
            assert_eq!(chat_of(&rt).composer.field.text, "primeira nota #notas");
            let left: Vec<_> = chat_of(&rt)
                .composer
                .sending
                .iter()
                .map(|(s, ..)| *s)
                .collect();
            assert_eq!(left, [2, 3]);
            // The third was saved before the second answered: its own goes out, not the first in
            // the queue.
            tell(&mut rt, Event::Captured(3, card));
            let left: Vec<_> = chat_of(&rt)
                .composer
                .sending
                .iter()
                .map(|(s, ..)| *s)
                .collect();
            assert_eq!(left, [2]);
            assert_eq!(
                chat_of(&rt).composer.field.text,
                "primeira nota #notas",
                "the field does not change"
            );
            tell(&mut rt, Event::Failed(Some(2), JobError::Note));
            assert_eq!(
                chat_of(&rt).composer.field.text,
                "primeira nota #notas\nsegunda nota @João"
            );
        }

        #[test]
        fn a_send_to_a_worker_that_is_gone_keeps_the_text_and_says_so() {
            let (worker, inbox) = Worker::idle();
            drop(inbox);
            let mut rt = crate::testing::rt(State {
                worker: Some(worker),
                ..chat_state(Default::default())
            });
            for c in "nota que fica".chars() {
                rt.key(KeyEvent {
                    key: Key::Text(c.to_string()),
                    mods: Mods::default(),
                });
            }
            rt.key(KeyEvent {
                key: Key::Enter,
                mods: Mods::default(),
            });
            rt.frame(0.016);
            let c = chat_of(&rt);
            assert_eq!(c.composer.field.text, "nota que fica");
            assert!(c.composer.sending.is_empty());
            assert_eq!(c.composer.send_error, Some(SendError::Note));
        }

        #[test]
        fn a_failed_short_job_keeps_the_counters_and_the_next_success_clears_the_error() {
            let notes = Notes::new();
            let a = notes.note("organizando: ação", None);
            let b = notes.note("outra: migração", None);
            let mut chat = notes.chat();
            chat.stream.started.insert(a, 0.0);
            let mut rt = chat_rt(chat);
            tell(
                &mut rt,
                Event::Failed(
                    Some(7),
                    JobError::Project(ibid_core::usecases::NameError::Taken),
                ),
            );
            assert!(
                chat_of(&rt).stream.started.contains_key(&a),
                "the count carries on"
            );
            assert!(chat_of(&rt).composer.send_error.is_some());
            tell(&mut rt, Event::Done(8));
            assert_eq!(
                chat_of(&rt).composer.send_error,
                None,
                "the next one that succeeded clears the line"
            );
            tell(&mut rt, Event::Removed(a));
            assert!(chat_of(&rt).stream.started.is_empty(), "deleted, no count");
            rt.update(move |s, _| {
                if let (Screen::Chat, c) = (&s.screen, &mut s.chat) {
                    c.stream.started.insert(b, 0.0);
                }
            });
            tell(
                &mut rt,
                Event::Failed(
                    None,
                    JobError::Store(ibid_core::ports::StoreError::NotFound),
                ),
            );
            assert!(
                chat_of(&rt).stream.started.is_empty(),
                "whoever structures notes stopped"
            );
        }

        #[test]
        fn a_reload_brings_the_stale_notes_of_the_cache() {
            let (fresh, _) = crate::sample::closed_issue();
            let want = fresh.shell.stale.clone();
            assert!(!want.is_empty());
            let mut rt = chat_rt(Notes::new().chat());
            tell(&mut rt, Event::Loaded(Box::new(fresh)));
            assert_eq!(chat_of(&rt).shell.stale, want);
        }

        #[test]
        fn stalled_ones_are_asked_at_sixty_seconds_and_not_at_fifty_nine() {
            let (worker, inbox) = Worker::idle();
            let mut rt = crate::testing::rt(State {
                worker: Some(worker),
                ..chat_state(Default::default())
            });
            let start = rt.state.retry_at.expect("set on the first frame") - 60.0;
            let asked = |inbox: &std::sync::mpsc::Receiver<_>| {
                inbox
                    .try_iter()
                    .filter(|(_, j)| *j == Job::RetryStalled)
                    .count()
            };
            rt.frame(59.0 - start);
            assert_eq!(asked(&inbox), 0, "at 59 s, nothing");
            rt.frame(1.0);
            assert_eq!(asked(&inbox), 1, "at 60 s, once");
        }

        /// The sentence of a renamed repository names its project: a read that failed asks for the
        /// links again, so the name is up to date.
        #[test]
        fn a_failed_github_reading_asks_for_the_links_again() {
            let (worker, inbox) = Worker::idle();
            let mut rt = crate::testing::rt(State {
                worker: Some(worker),
                ..chat_state(Default::default())
            });
            let loads = |inbox: &std::sync::mpsc::Receiver<_>| {
                inbox
                    .try_iter()
                    .filter(|(_, j)| matches!(j, Job::LoadSource(_)))
                    .count()
            };
            let _ = loads(&inbox);
            tell(&mut rt, Event::Host(crate::health::HostHealth::NoRepos));
            assert_eq!(loads(&inbox), 0, "no failure, nothing");
            let (failed, _) = crate::sample::renamed(1);
            tell(&mut rt, Event::Host(failed));
            assert_eq!(loads(&inbox), 1, "the failure asks for the links");
        }

        #[test]
        fn github_is_read_at_start_and_every_fifteen_minutes_never_twice_at_once() {
            use crate::health::HostHealth;
            let (worker, inbox) = Worker::idle();
            let mut rt = crate::testing::rt(State {
                worker: Some(worker),
                ..chat_state(Default::default())
            });
            let reads = |inbox: &std::sync::mpsc::Receiver<_>| {
                inbox
                    .try_iter()
                    .filter(|(_, j)| *j == Job::ReadHost)
                    .count()
            };
            assert_eq!(reads(&inbox), 1, "on open");
            rt.frame(899.0);
            assert_eq!(reads(&inbox), 0, "at 14 min 59 s, nothing");
            // The open read has not finished yet: the 15-minute one does not go out.
            rt.frame(1.0);
            assert_eq!(reads(&inbox), 0, "one at a time");
            tell(&mut rt, Event::Host(HostHealth::NoRepos));
            rt.frame(899.0);
            assert_eq!(reads(&inbox), 0);
            rt.frame(1.0);
            assert_eq!(reads(&inbox), 1, "at 30 min");
        }

        #[test]
        fn today_moves_to_yesterday_by_the_wall_clock_after_midnight() {
            let notes = Notes::new();
            // 23:59:58 in Brasília.
            notes.at("2026-12-19T02:59:00Z");
            let id = notes.note("fim do dia: migração revista", None);
            notes.at("2026-12-19T02:59:58Z");
            let wall: Rc<Cell<DateTime<Utc>>> =
                Rc::new(Cell::new("2026-12-19T02:59:58Z".parse().unwrap()));
            let w = wall.clone();
            let mut rt = crate::testing::rt(State {
                now: Some(Box::new(move || w.get())),
                ..chat_state(notes.chat())
            });
            assert!(text_of(&rt, "day-2026-12-18").starts_with("Hoje"));
            // The computer slept: the frame clock barely moved, the wall clock went past midnight.
            wall.set("2026-12-19T09:00:00Z".parse().unwrap());
            rt.frame(0.016);
            rt.frame(0.016);
            assert!(
                text_of(&rt, "day-2026-12-18").starts_with("Ontem"),
                "{}",
                text_of(&rt, "day-2026-12-18")
            );
            assert!(rt.find(&key("msg", id)).is_some());
        }
    }

    mod with_the_worker {
        use std::sync::atomic::Ordering;
        use std::sync::mpsc::Sender;

        use ibid_core::ids::MessageId;
        use ibid_core::model::{MessageState, StructureFailure};
        use ibid_core::ports::{Clock, StructurerError};
        use ibid_core::testing::{FixedClock, MemStore};
        use rune::{Key, KeyEvent, Mods, Runtime};

        use crate::sample::{Notes, item, reply};
        use crate::state::State;
        use crate::testing::{
            Reply, Scripted, TestBackend, chat_of, click, key, settle, text_of, worker_rt,
        };
        use crate::worker::Job;

        /// The notes chat with a worker and the fake model; the field in focus.
        fn window(notes: &Notes) -> (Runtime<State>, Sender<Reply>, Scripted2) {
            let (model, replies, calls) = Scripted::new();
            let backend = TestBackend::new(
                notes.shared(),
                FixedClock::at(&notes.clock().now().to_rfc3339()),
                Some(model),
            );
            let mut rt = worker_rt(notes.chat(), backend);
            let (x, y) = rt.find("field").unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.016);
            (rt, replies, calls)
        }

        type Scripted2 = std::sync::Arc<std::sync::atomic::AtomicUsize>;

        fn typ(rt: &mut Runtime<State>, s: &str) {
            for c in s.chars() {
                rt.key(KeyEvent {
                    key: Key::Text(c.to_string()),
                    mods: Mods::default(),
                });
                rt.frame(0.016);
            }
        }

        fn enter(rt: &mut Runtime<State>) {
            rt.key(KeyEvent {
                key: Key::Enter,
                mods: Mods::default(),
            });
            rt.frame(0.016);
        }

        fn id_of(rt: &Runtime<State>, text: &str) -> Option<MessageId> {
            chat_of(rt)
                .stream
                .cards
                .iter()
                .find(|c| c.message.text == text)
                .map(|c| c.message.id)
        }

        fn task(text: &str) -> Reply {
            Reply::Ok(reply(&[item("task", text, &["notas"])], &[], None))
        }

        /// A structured note with one item: the open card at the end of the stream.
        fn organized() -> (Notes, MessageId) {
            let notes = Notes::new();
            notes.project("notas");
            let id = notes.note(
                "ideia: tema escuro #notas",
                Some(Ok(reply(
                    &[item("idea", "Tema escuro", &["notas"])],
                    &[],
                    None,
                ))),
            );
            (notes, id)
        }

        #[test]
        fn a_sent_note_shows_at_once_with_the_spinner_and_typing_goes_on_while_the_model_works() {
            let (notes, old) = organized();
            let (mut rt, model, calls) = window(&notes);
            typ(&mut rt, "migração do banco");
            enter(&mut rt);
            settle(&mut rt, "a nota no fluxo", |rt| {
                id_of(rt, "migração do banco").is_some()
            });
            let a = id_of(&rt, "migração do banco").unwrap();
            assert!(rt.find(&key("spin", a)).is_some(), "with the ring");
            settle(&mut rt, "o modelo chamado", |_| {
                calls.load(Ordering::SeqCst) == 1
            });

            // The model did not answer: writing carries on and the second note is saved.
            let thirty = "migração não é só trocar banco";
            assert_eq!(thirty.chars().count(), 30);
            typ(&mut rt, thirty);
            assert_eq!(chat_of(&rt).composer.field.text, thirty);
            enter(&mut rt);
            settle(&mut rt, "a segunda nota no fluxo", |rt| {
                id_of(rt, thirty).is_some()
            });
            let b = id_of(&rt, thirty).unwrap();
            assert!(rt.find(&key("spin", b)).is_some());
            assert!(
                rt.find(&key("result", old)).is_some(),
                "the old one still open"
            );

            model.send(task("Rever a migração do banco")).unwrap();
            settle(&mut rt, "a primeira organizada", |rt| {
                rt.find(&key("result", a)).is_some()
            });
            assert!(rt.find(&key("result", old)).is_none(), "the old one closed");
            assert!(rt.find(&key("summary", old)).is_some(), "compact line");
            assert!(
                rt.find(&key("spin", b)).is_some(),
                "the second still waiting"
            );
        }

        #[test]
        fn organizing_counts_seconds_and_says_still_after_ten_and_the_footer_says_how_long() {
            let (notes, old) = organized();
            let (mut rt, model, _) = window(&notes);
            typ(&mut rt, "o cache do build quebrou de novo");
            enter(&mut rt);
            settle(&mut rt, "começou a organizar", |rt| {
                !chat_of(rt).stream.started.is_empty()
            });
            let a = id_of(&rt, "o cache do build quebrou de novo").unwrap();
            assert_eq!(text_of(&rt, &key("waiting", a)), "Organizando · 0 s");
            rt.frame(3.0);
            rt.frame(0.016);
            assert_eq!(text_of(&rt, &key("waiting", a)), "Organizando · 3 s");
            rt.frame(6.0);
            rt.frame(0.016);
            assert_eq!(text_of(&rt, &key("waiting", a)), "Organizando · 9 s");
            rt.frame(1.0);
            assert_eq!(text_of(&rt, &key("waiting", a)), "Ainda organizando · 10 s");
            rt.frame(2.0);
            assert_eq!(text_of(&rt, &key("waiting", a)), "Ainda organizando · 12 s");
            model.send(task("Limpar o cache do build")).unwrap();
            settle(&mut rt, "organizada", |rt| {
                rt.find(&key("result", a)).is_some()
            });
            let via = text_of(&rt, &key("via", a));
            assert!(
                via.starts_with("Sonnet via Claude Code · ") && via.ends_with(" s"),
                "{via}"
            );
            rt.update(move |s, _| {
                if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                    c.stream.expanded.insert(old);
                    c.stream.stream_rev += 1;
                }
            });
            rt.frame(0.016);
            assert_eq!(
                text_of(&rt, &key("via", old)),
                "Sonnet via Claude Code",
                "structured before this session: no seconds"
            );
        }

        #[test]
        fn closing_the_app_writes_the_note_just_sent_and_lets_go_of_the_worker() {
            let notes = Notes::new();
            let store = notes.shared();
            let (mut rt, _model, _) = window(&notes);
            typ(&mut rt, "enviada ao fechar: migração");
            enter(&mut rt);
            // Still being saved, closing waits; saved, the window closes (the windowless runtime
            // does not serve a request made from inside the event: the test closes again).
            let first = rt.request_quit(rune::QuitReason::User);
            settle(&mut rt, "salva", |rt| {
                chat_of(rt).composer.sending.is_empty()
            });
            if first == rune::QuitResponse::Defer {
                assert_eq!(rt.take_shell_request(), Some(rune::Shell::Quit));
                rt.request_quit(rune::QuitReason::User);
            }
            let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while rt.quit_cleanup_status() == rune::QuitCleanupStatus::Waiting {
                assert!(std::time::Instant::now() < limit, "closing did not finish");
                rt.frame(0.016);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            assert_eq!(rt.quit_cleanup_status(), rune::QuitCleanupStatus::Completed);
            assert!(rt.state.worker.is_none());
            let texts: Vec<String> =
                pollster::block_on(ibid_core::ports::Store::messages_before(&*store, None, 10))
                    .unwrap()
                    .into_iter()
                    .map(|m| m.text)
                    .collect();
            assert!(
                texts.contains(&"enviada ao fechar: migração".to_string()),
                "{texts:?}"
            );
        }

        #[test]
        fn try_again_on_a_failed_message_shows_the_spinner_again() {
            let (notes, _) = organized();
            let failed = notes.note(
                "deploy na Fly falhou",
                Some(Err(StructurerError::Failed("resposta cortada".into()))),
            );
            let (mut rt, model, _) = window(&notes);
            assert!(rt.find(&key("spin", failed)).is_none());
            click(&mut rt, &key("retry", failed));
            settle(&mut rt, "o anel de novo", |rt| {
                rt.find(&key("spin", failed)).is_some()
            });
            assert!(rt.find(&key("failed", failed)).is_none());
            model.send(task("Ver o healthcheck do deploy")).unwrap();
            settle(&mut rt, "organizada", |rt| {
                rt.find(&key("result", failed)).is_some()
            });
        }

        #[test]
        fn without_a_model_a_sent_note_waits_queued_without_the_spinner() {
            let notes = Notes::new();
            let backend = TestBackend::<MemStore>::new(
                notes.shared(),
                FixedClock::at(&notes.clock().now().to_rfc3339()),
                None,
            );
            let mut rt = worker_rt(notes.chat(), backend);
            let _ = rt.state.worker.as_ref().unwrap().send(Job::Reload);
            settle(&mut rt, "lido", |rt| chat_of(rt).shell.queued);
            typ(&mut rt, "sem modelo: ação");
            enter(&mut rt);
            settle(&mut rt, "salva", |rt| {
                id_of(rt, "sem modelo: ação").is_some()
            });
            let a = id_of(&rt, "sem modelo: ação").unwrap();
            assert_eq!(text_of(&rt, &key("waiting", a)), "Na fila");
            assert!(rt.find(&key("spin", a)).is_none());
        }

        #[test]
        fn stalled_messages_are_asked_again_every_sixty_seconds_of_the_window() {
            let notes = Notes::new();
            let stalled = notes.note("sem resposta: ação", Some(Err(StructurerError::Timeout)));
            let (mut rt, model, calls) = window(&notes);
            for _ in 0..3 {
                model.send(Reply::Err(StructurerError::Timeout)).unwrap();
            }
            // At start, once.
            settle(&mut rt, "a primeira tentativa", |_| {
                calls.load(Ordering::SeqCst) == 1
            });
            settle(&mut rt, "de volta a não organizada", |rt| {
                chat_of(rt).stream.cards.iter().any(|c| {
                    c.message.id == stalled
                        && c.state == MessageState::Unstructured(StructureFailure::Timeout)
                }) && chat_of(rt).stream.started.is_empty()
            });
            // The 59 s with no request are in
            // `stalled_ones_are_asked_at_sixty_seconds_and_not_at_fifty_nine`.
            rt.frame(61.0);
            settle(&mut rt, "a segunda tentativa", |_| {
                calls.load(Ordering::SeqCst) == 2
            });
        }

        /// A file left with a note the model cannot organize and a GitHub that cannot be read: once
        /// both failed, nothing draws and nothing runs until the 60 s request.
        #[test]
        fn a_note_that_cannot_be_organized_leaves_the_window_still_until_the_next_request() {
            let (notes, _) = organized();
            crate::sample::link(&notes, &[("notas", "acme/site")]);
            let waiting = notes.note("sem resposta: ação #notas", None);
            let (model, replies, calls) = Scripted::new();
            // No one answers: every call is «indisponível» at once.
            drop(replies);
            let mut backend = TestBackend::new(
                notes.shared(),
                FixedClock::at(&notes.clock().now().to_rfc3339()),
                Some(model),
            );
            let host =
                crate::testing::TestHost::new(ibid_core::testing::FakeHost::new().unavailable());
            let fake = host.fake.clone();
            backend.host = Some(host);
            let mut rt = crate::testing::started(worker_rt(notes.chat(), backend));
            settle(&mut rt, "both failed", |rt| {
                let c = chat_of(rt);
                c.stream.cards.iter().any(|k| {
                    k.message.id == waiting
                        && k.state
                            == MessageState::Unstructured(StructureFailure::ProviderUnavailable)
                }) && c.stream.started.is_empty()
                    && matches!(c.shell.host, crate::health::HostHealth::Failed { .. })
            });
            // Without the blinking cursor of the field (Rune's, which rests on its own).
            rt.update(|_, tx| tx.blur());
            rt.frame(0.016);
            let (asked, read) = (calls.load(Ordering::SeqCst), fake.calls().len());
            let retry_at = rt.state.retry_at.expect("set on the first frame");
            let mut drawn = 0;
            while chat_of(&rt).shell.clock + 0.5 < retry_at {
                drawn += usize::from(rt.frame(0.5));
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert_eq!(drawn, 0, "frames asked for with nothing happening");
            assert_eq!(
                calls.load(Ordering::SeqCst),
                asked,
                "model calls before 60 s"
            );
            assert_eq!(fake.calls().len(), read, "GitHub reads before 60 s");
            let wake = rt.next_wake().expect("the 60 s request wakes it");
            assert!(wake <= std::time::Duration::from_secs(1), "{wake:?}");
        }

        #[test]
        fn reaching_the_top_loads_older_ones_through_the_worker() {
            let notes = Notes::new();
            for i in 0..60 {
                notes.note(&format!("nota {i}: ação"), Some(Ok(reply(&[], &[], None))));
            }
            let (mut rt, _model, _) = window(&notes);
            assert_eq!(chat_of(&rt).stream.cards.len(), 50);
            rt.update(|_, tx| tx.scroll_to_instant("stream", 0.0, 0.0));
            rt.frame(0.016);
            settle(&mut rt, "as anteriores", |rt| {
                chat_of(rt).stream.cards.len() == 60
            });
            assert!(!chat_of(&rt).stream.loading_older);
            assert!(!chat_of(&rt).stream.more_above);
        }

        #[test]
        fn older_ones_that_fail_to_load_let_the_top_ask_again() {
            let notes = Notes::new();
            let mut chat = notes.chat();
            chat.stream.loading_older = true;
            let mut rt = crate::testing::chat_rt(chat);
            rt.update(|s, tx| {
                crate::events::apply(
                    s,
                    tx,
                    crate::worker::Event::Failed(Some(1), crate::worker::JobError::Older),
                )
            });
            rt.frame(0.016);
            assert!(!chat_of(&rt).stream.loading_older);
        }
    }

    /// With a project page open, the chat stays in force: nothing it does stops.
    mod on_a_project_page {
        use std::time::Duration;

        use chrono::{DateTime, Utc};
        use ibid_core::ids::{EntityId, MessageId};
        use rune::{Key, KeyEvent, Mods, Runtime};

        use crate::nav::{Dest, go};
        use crate::screens::project::ProjectScreen;
        use crate::state::{Screen, SendError, State};
        use crate::testing::{chat_of, chat_state, db, on, settle, text_of};
        use crate::worker::{Job, Worker};

        fn press(rt: &mut Runtime<State>, key: Key) {
            rt.key(KeyEvent {
                key,
                mods: Mods::default(),
            });
            rt.frame(0.016);
            rt.frame(0.016);
        }

        /// «lidos há 12 min» moves minute by minute while some read has finished, also when the
        /// last one failed and the list read before stays on screen.
        #[test]
        fn the_reading_age_ticks_after_a_failed_reading_too() {
            use crate::health::HostHealth::*;
            let at = "2026-12-18T13:08:00Z".parse().unwrap();
            let failed = Failed {
                failed: vec![(
                    crate::sample::REPO.parse().unwrap(),
                    ibid_core::ports::HostError::Timeout,
                )],
                of: 1,
                last: Some(at),
            };
            for (h, ticks) in [
                (Read { at }, true),
                (failed, true),
                (NotRead, true),
                (Reading, false),
                (NotYet, false),
                (NoGh, false),
                (NoRepos, false),
            ] {
                assert_eq!(super::super::reading_ages(&h), ticks, "{h:?}");
            }
        }

        fn typ(rt: &mut Runtime<State>, s: &str) {
            for c in s.chars() {
                press(rt, Key::Text(c.to_string()));
            }
        }

        fn to(rt: &mut Runtime<State>, dest: Dest) {
            rt.update(move |s, tx| go(s, tx, dest));
            rt.frame(0.016);
        }

        fn project(rt: &Runtime<State>, name: &str) -> EntityId {
            chat_of(rt)
                .shell
                .projects
                .iter()
                .find(|p| p.name == name)
                .expect("the project")
                .id
        }

        /// What is written, from oldest to newest.
        fn saved(db: &crate::testing::Db) -> Vec<String> {
            let all: Vec<String> = pollster::block_on(ibid_core::ports::Store::messages_before(
                &*db.store, None, 10,
            ))
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect();
            all
        }

        fn with_project(name: &str, busy: Duration) -> (crate::testing::Db, Runtime<State>) {
            let db = db();
            pollster::block_on(ibid_core::usecases::create_project(
                &*db.store, &db.clock, name,
            ))
            .unwrap();
            db.store.set_busy_timeout(busy).unwrap();
            let rt = on(&db);
            (db, rt)
        }

        fn lock(db: &crate::testing::Db) -> rusqlite::Connection {
            let lock = rusqlite::Connection::open(db.dir.path().join("ibid de teste.db")).unwrap();
            lock.execute_batch("BEGIN IMMEDIATE").unwrap();
            lock
        }

        #[test]
        fn a_note_sent_before_leaving_the_chat_is_captured_or_put_back() {
            // The database lets go before the wait ends: the note is saved and shows up in the
            // chat.
            let (db, mut rt) = with_project("água viva", Duration::from_secs(3));
            let id = project(&rt, "água viva");
            let held = lock(&db);
            typ(&mut rt, "rever a migração");
            press(&mut rt, Key::Enter);
            to(&mut rt, Dest::Project(id));
            held.execute_batch("ROLLBACK").unwrap();
            settle(&mut rt, "a nota salva", |rt| {
                chat_of(rt).composer.sending.is_empty() && !chat_of(rt).stream.cards.is_empty()
            });
            to(&mut rt, Dest::Chat);
            assert_eq!(
                chat_of(&rt).stream.cards[0].message.text,
                "rever a migração"
            );
            assert_eq!(saved(&db), ["rever a migração"], "from the chat: no mark");

            // The database does not let go: the text goes back to the field, with «Não salva»,
            // on the page too.
            let (db, mut rt) = with_project("água viva", Duration::from_millis(50));
            let id = project(&rt, "água viva");
            let held = lock(&db);
            typ(&mut rt, "não é só trocar");
            press(&mut rt, Key::Enter);
            to(&mut rt, Dest::Project(id));
            settle(&mut rt, "o aviso de não salva", |rt| {
                chat_of(rt).composer.send_error.is_some()
            });
            assert_eq!(chat_of(&rt).composer.field.text, "não é só trocar");
            assert_eq!(chat_of(&rt).composer.send_error, Some(SendError::Note));
            assert_eq!(text_of(&rt, "send-error-tag"), "Não salva");
            assert!(matches!(rt.state.screen, Screen::Project(_)));
            held.execute_batch("ROLLBACK").unwrap();
        }

        #[test]
        fn a_note_written_on_a_project_page_is_tagged_with_it() {
            let (db, mut rt) = with_project("água viva", Duration::from_secs(3));
            pollster::block_on(ibid_core::usecases::create_project(
                &*db.store, &db.clock, "notas",
            ))
            .unwrap();
            let id = project(&rt, "água viva");
            to(&mut rt, Dest::Project(id));
            typ(&mut rt, "rever a migração");
            press(&mut rt, Key::Enter);
            settle(&mut rt, "salva", |rt| chat_of(rt).stream.cards.len() == 1);
            // Already marked (written in the field without the list): does not mark twice.
            rt.update(|s, _| {
                s.chat
                    .composer
                    .field
                    .insert("ação do #\"Água Viva\" amanhã")
            });
            press(&mut rt, Key::Enter);
            settle(&mut rt, "salva", |rt| chat_of(rt).stream.cards.len() == 2);
            to(&mut rt, Dest::Inbox);
            typ(&mut rt, "sem projeto: migração");
            press(&mut rt, Key::Enter);
            settle(&mut rt, "salva", |rt| chat_of(rt).stream.cards.len() == 3);
            assert_eq!(
                saved(&db),
                [
                    "rever a migração #\"água viva\"",
                    "ação do #\"Água Viva\" amanhã",
                    "sem projeto: migração",
                ]
            );
        }

        #[test]
        fn quitting_from_a_project_page_waits_for_the_note_in_flight_and_stores_it() {
            let (db, mut rt) = with_project("notas", Duration::from_secs(3));
            let id = project(&rt, "notas");
            to(&mut rt, Dest::Project(id));
            let held = lock(&db);
            typ(&mut rt, "enviada ao fechar: migração");
            press(&mut rt, Key::Enter);
            assert_eq!(
                rt.request_quit(rune::QuitReason::User),
                rune::QuitResponse::Defer,
                "the note has not been saved yet"
            );
            held.execute_batch("ROLLBACK").unwrap();
            let limit = std::time::Instant::now() + Duration::from_secs(5);
            let mut asked = None;
            while asked.is_none() {
                assert!(std::time::Instant::now() < limit, "did not ask to close");
                rt.frame(0.016);
                asked = rt.take_shell_request();
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(asked, Some(rune::Shell::Quit));
            assert_eq!(saved(&db), ["enviada ao fechar: migração #notas"]);
        }

        #[test]
        fn with_a_project_open_the_clocks_the_retries_and_the_github_read_go_on() {
            let (worker, inbox) = Worker::idle();
            let wall: DateTime<Utc> = "2026-12-18T17:20:00Z".parse().unwrap();
            // No wall clock: its wake-ups (the minute, midnight) count from the computer's real
            // time and would confuse what is checked here.
            let mut s = State {
                worker: Some(worker),
                screen: Screen::Project(Box::new(ProjectScreen::new(None, String::new()))),
                ..chat_state(Default::default())
            };
            s.chat.stream.started.insert(MessageId::new(wall), 0.0);
            let jobs = |inbox: &std::sync::mpsc::Receiver<(u64, Job)>| {
                inbox.try_iter().map(|(_, j)| j).collect::<Vec<_>>()
            };
            let mut rt = crate::testing::rt(s);
            assert!(
                jobs(&inbox).contains(&Job::ReadHost),
                "GitHub is read on open"
            );
            let rev = chat_of(&rt).stream.stream_rev;
            let start = rt.state.retry_at.expect("set on the first frame") - 60.0;
            rt.frame(1.5);
            assert_ne!(
                chat_of(&rt).stream.stream_rev,
                rev,
                "«Organizando · 1 s» moves"
            );
            rt.frame(60.0 - start);
            assert!(jobs(&inbox).contains(&Job::RetryStalled), "at 60 s");
            // Without the blinking cursor in the field, the note's clock is what asks for the next
            // frame.
            rt.update(|_, tx| tx.blur());
            rt.frame(0.016);
            rt.frame(0.016);
            let wake = rt.next_wake().expect("the poll asks to wake up again");
            assert!(
                wake > Duration::ZERO && wake <= Duration::from_secs(1),
                "at the next second: {wake:?}"
            );
            assert!(matches!(rt.state.screen, Screen::Project(_)));
        }

        #[test]
        fn try_now_works_from_a_project_page() {
            let mut chat = crate::sample::board_01().chat();
            chat.shell.health = crate::health::ProviderHealth::Offline {
                since: "2026-12-18T17:20:00Z".parse().unwrap(),
            };
            let mut rt = crate::testing::rt(chat_state(chat));
            let (worker, inbox) = Worker::idle();
            rt.update(|s, _| s.worker = Some(worker));
            to(&mut rt, Dest::Inbox);
            let _ = inbox.try_iter().count();
            crate::testing::click(&mut rt, "banner-retry");
            assert!(inbox.try_iter().any(|(_, j)| j == Job::RetryNow));
            assert!(chat_of(&rt).shell.retrying.is_some());
        }

        #[test]
        fn an_image_attached_on_a_project_page_is_sent_with_the_note() {
            let (db, mut rt) = with_project("notas", Duration::from_secs(3));
            let id = project(&rt, "notas");
            to(&mut rt, Dest::Project(id));
            let pics = tempfile::tempdir().unwrap();
            let path = pics.path().join("print do erro às 14h.png");
            std::fs::write(&path, crate::sample::print_png(64, 40)).unwrap();
            rt.drop_files(vec![path], Some((640.0, 300.0)));
            settle(&mut rt, "a imagem no campo", |rt| {
                chat_of(rt).composer.attached.len() == 1
            });
            typ(&mut rt, "print da migração");
            press(&mut rt, Key::Enter);
            settle(&mut rt, "salva", |rt| chat_of(rt).stream.cards.len() == 1);
            let card = &chat_of(&rt).stream.cards[0];
            assert_eq!(card.message.attachments.len(), 1);
            assert_eq!(card.message.text, "[imagem 1]print da migração #notas");
            assert_eq!(saved(&db), ["[imagem 1]print da migração #notas"]);

            // Dropped on the chat and leaves it before the read finishes: the image goes into the
            // field.
            to(&mut rt, Dest::Chat);
            let path = pics.path().join("lousa da reunião.png");
            std::fs::write(&path, crate::sample::print_png(40, 64)).unwrap();
            rt.drop_files(vec![path], Some((640.0, 300.0)));
            to(&mut rt, Dest::Project(id));
            settle(&mut rt, "a imagem lida no campo", |rt| {
                chat_of(rt).composer.attached.len() == 1 && chat_of(rt).composer.reading == 0
            });
        }
    }
}
