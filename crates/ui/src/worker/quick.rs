//! The thread of short jobs: save, answer, undo, delete, create and read, in the order they arrive.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use ibid_core::card::Card;
use ibid_core::ids::{EntityId, MessageId};
use ibid_core::mentions::Offer;
use ibid_core::ports::{Repos, Store, StoreError};
use ibid_core::project_view::stale_notes;
use ibid_core::usecases::{
    ColorError, ItemError, MoveError, answer, capture, card_of, create_person, create_project,
    delete_project, dismiss, edit_claim, guidance, inbox_or_new, mention_source, mentions_to_read,
    model, move_claim, oldest_read, provider, purge, purge_preview, purge_touches, redo_message,
    rename_and_restore_project, rename_project, reset_guidance, restore_project, retract_item,
    retry, save_collapsed, save_guidance, save_model, save_sidebar_hidden, set_project_color,
    sidebar, switch_provider, undo_message,
};
use ibid_providers::{ProviderKind, default_model, kind_named, model_choice, provider_choice};
use pollster::block_on;

use super::{Backend, Event, Job, JobError, MoveTo, Poke, Report, Seq, Setting, take};
use crate::load::{PAGE, days, jump, load_chat, load_newer, load_older};
use crate::screens::settings::SettingsData;

/// The thread of short jobs.
pub(super) struct Quick<'a, D: Backend> {
    /// Shared: the thumbnails read the database in a separate task.
    pub(super) deps: &'a Arc<D>,
    pub(super) report: &'a Report,
    pub(super) turn: &'a Mutex<()>,
    /// Wakes the organizer thread.
    pub(super) wake: Sender<Poke>,
    /// The GitHub read thread: reads a note's cited items missing from the cache.
    pub(super) reads: Sender<(Seq, Job)>,
    /// The notes waiting for that read.
    pub(super) held: &'a Arc<super::Held>,
    pub(super) closing: &'a AtomicBool,
    /// Set when the program or the model is saved: the organizer forgets what it found.
    pub(super) forget: &'a Arc<AtomicBool>,
}

impl<D: Backend> Quick<'_, D> {
    pub(super) fn run(&self, seq: Seq, job: Job) {
        // Closing: what only reads serves no one any more; what writes (the note, the answer, undo,
        // delete…) the person asked for and is done.
        if self.closing.load(Ordering::SeqCst) && job.reads() {
            return;
        }
        // Broke midway: the note was not saved, the earlier ones did not arrive.
        let broke = match &job {
            Job::Send { .. } => JobError::Note,
            Job::LoadOlder(_) | Job::LoadNewer(_) | Job::Jump(_) => JobError::Older,
            _ => JobError::Panicked,
        };
        let report = self.report;
        let background = job.background();
        let _turn = take(self.turn);
        match catch_unwind(AssertUnwindSafe(|| self.serve(seq, job))) {
            Ok(Ok(())) if background => {}
            Ok(Ok(())) => report(Event::Done(seq)),
            Ok(Err(e)) => report(Event::Failed(Some(seq), e)),
            Err(_) => report(Event::Failed(Some(seq), broke)),
        }
    }

    fn serve(&self, seq: Seq, job: Job) -> Result<(), JobError> {
        let (store, clock) = (self.deps.store(), self.deps.clock());
        let report = self.report;
        let card = |id| -> Result<Card, JobError> {
            block_on(card_of(store, id))
                .map_err(JobError::Store)?
                .ok_or(JobError::Store(StoreError::NotFound))
        };
        let questions_now = || -> Result<(), JobError> {
            let open = block_on(store.open_questions()).map_err(JobError::Store)?;
            report(Event::Questions(open));
            Ok(())
        };
        let sidebar_now = || -> Result<(), JobError> {
            let (inbox, rows) = block_on(sidebar(store)).map_err(JobError::Store)?;
            report(Event::Sidebar(inbox, rows));
            questions_now()
        };
        match job {
            Job::Send { text, images } => {
                // The field still holds the bytes (so the note comes back if it is not saved): the
                // copy for `capture` lasts only until the write.
                let images = images
                    .into_iter()
                    .map(|p| (p.mime.to_owned(), Arc::unwrap_or_clone(p.bytes)))
                    .collect();
                let id =
                    block_on(capture(store, clock, &text, images)).map_err(|_| JobError::Note)?;
                // Saved: from here on, nothing goes back to the field.
                let shown = catch_unwind(AssertUnwindSafe(|| card(id)))
                    .ok()
                    .and_then(Result::ok);
                let done = shown.is_some();
                if let Some(c) = shown {
                    report(Event::Captured(seq, c));
                }
                // The scroll bar counts it; without the count, the bar keeps the one it had. While
                // closing nothing is read.
                if let (false, Ok(d)) = (self.closing.load(Ordering::SeqCst), days(store, clock)) {
                    report(Event::Days(d));
                }
                // Cited issues and PRs missing from the cache are read first; the note is held
                // (still on this turn) and the read thread releases it and wakes the organizer.
                let cited = block_on(mentions_to_read(store, &text)).unwrap_or_default();
                if !cited.is_empty() {
                    self.held.hold(id);
                }
                if cited.is_empty() || self.reads.send((seq, Job::ReadItems(id, cited))).is_err() {
                    self.held.release(id);
                    self.organize(Poke::Organize);
                }
                done.then_some(()).ok_or(JobError::NotShown)
            }
            Job::Retry(id) => {
                block_on(retry(store, clock, id)).map_err(JobError::Store)?;
                report(Event::Changed(card(id)?));
                self.organize(Poke::Organize);
                Ok(())
            }
            Job::Answer(q, text) => {
                let message = block_on(answer(store, clock, q, &text)).map_err(JobError::Store)?;
                report(Event::Changed(card(message)?));
                self.organize(Poke::Organize);
                questions_now()
            }
            Job::Dismiss(q) => {
                let message = block_on(dismiss(store, clock, q)).map_err(JobError::Store)?;
                report(Event::Changed(card(message)?));
                sidebar_now()
            }
            Job::Undo(id) | Job::Redo(id) => {
                if matches!(job, Job::Undo(_)) {
                    block_on(undo_message(store, clock, id)).map_err(JobError::Undo)?;
                } else {
                    block_on(redo_message(store, clock, id)).map_err(JobError::Undo)?;
                }
                let changed = card(id)?;
                // The ones it replaced or concluded change along: they count again, or stop
                // counting.
                let touched: Vec<MessageId> = changed
                    .lines
                    .iter()
                    .chain(&changed.undone_lines)
                    .flat_map(|l| l.replaces.iter().chain(&l.concludes))
                    .map(|c| c.message)
                    .collect();
                report(Event::Changed(changed));
                self.redraw(touched, id)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::Purge(id) => {
                // The cards that point to its items (replace or conclude) and the ones that count
                // again also change: without this, they would show the deleted text until reload.
                let touched = block_on(purge_touches(store, id)).map_err(JobError::Store)?;
                block_on(purge(store, clock, id)).map_err(JobError::Store)?;
                report(Event::Removed(id));
                if let Ok(d) = days(store, clock) {
                    report(Event::Days(d));
                }
                // Was it the note that showed the model as down? The organizer checks.
                self.organize(Poke::Organize);
                self.redraw(touched, id)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::Preview(id) => {
                let p = block_on(purge_preview(store, id)).map_err(JobError::Store)?;
                report(Event::Preview(id, p));
                Ok(())
            }
            Job::CreateProject(name) => {
                block_on(create_project(store, clock, &name)).map_err(JobError::Project)?;
                report(Event::Created(Offer::CreateProject(name)));
                sidebar_now()
            }
            Job::CreatePerson(name) => {
                block_on(create_person(store, clock, &name)).map_err(JobError::Person)?;
                report(Event::Created(Offer::CreatePerson(name)));
                Ok(())
            }
            Job::LoadOlder(before) => {
                let older = load_older(store, before, PAGE).map_err(|_| JobError::Older)?;
                report(Event::Older(older));
                Ok(())
            }
            Job::LoadNewer(after) => {
                let newer = load_newer(store, after, PAGE).map_err(|_| JobError::Older)?;
                report(Event::Newer(newer));
                Ok(())
            }
            Job::Jump(at) => {
                let tz = *ibid_core::ports::Clock::now(clock)
                    .with_timezone(&chrono::Local)
                    .offset();
                let page = jump(store, at, tz, PAGE).map_err(|_| JobError::Older)?;
                report(Event::Jumped(Box::new(page)));
                Ok(())
            }
            Job::LoadSource(tagged) => {
                // Without an answer, the list keeps what it had.
                if let Ok(src) = block_on(mention_source(store, &tagged)) {
                    report(Event::Source(src));
                }
                Ok(())
            }
            Job::RetryStalled => {
                self.organize(Poke::Stalled);
                Ok(())
            }
            Job::RetryNow => {
                self.organize(Poke::Now(seq));
                Ok(())
            }
            // Goes straight to the read thread (`Worker::send`); does not arrive here.
            Job::ReadHost
            | Job::ReadItems(..)
            | Job::Repos(..)
            | Job::Import(..)
            | Job::Link { .. } => Ok(()),
            // Done by the handle itself (`Worker::send`); does not arrive here.
            Job::Cancel(_) => Ok(()),
            // Goes straight to the search thread (`Worker::send`); does not arrive here.
            Job::Find(_) | Job::Todo(_) => Ok(()),
            Job::Project(id, want) => {
                super::pages::project(store, clock, report, seq, Some(id), &want)
            }
            Job::Inbox(want) => super::pages::project(store, clock, report, seq, None, &want),
            Job::Thumbs(shas) => {
                // Reading and drawing takes time: a single task reads and draws them all, in order,
                // outside this thread that saves the notes and without holding up the window's
                // turn.
                let (deps, report) = (self.deps.clone(), report.clone());
                let _ = rune::task::spawn("ibid-miniaturas", move || {
                    for sha in shas {
                        // Without the bytes, the icon stays in place of the thumbnail.
                        let bytes = block_on(deps.store().attachment(&sha)).ok();
                        let thumb = bytes.and_then(|b| crate::attach::thumb(&b));
                        report(Event::Thumb(sha, thumb));
                    }
                });
                Ok(())
            }
            Job::Image(sha) => {
                // Same path as the thumbnails: read and decoded off this thread.
                let (deps, report) = (self.deps.clone(), report.clone());
                let _ = rune::task::spawn("ibid-imagem", move || {
                    let bytes = block_on(deps.store().attachment(&sha)).ok();
                    let pixels = bytes.and_then(|b| crate::attach::full(&b));
                    report(Event::Picture(sha, pixels));
                });
                Ok(())
            }
            Job::Settings => {
                let data = self.settings().map_err(JobError::Store)?;
                report(Event::Settings(seq, Box::new(data)));
                Ok(())
            }
            Job::Detect | Job::DetectAgain => {
                let again = job == Job::DetectAgain;
                super::detect::detect(self.deps.clone(), report.clone(), seq, again);
                Ok(())
            }
            Job::FirstRun => {
                super::detect::first_run(
                    self.deps.clone(),
                    report.clone(),
                    self.forget.clone(),
                    self.wake.clone(),
                );
                Ok(())
            }
            Job::SaveProvider(name) => {
                let refused = JobError::Setting(Setting::Provider);
                let kind = provider_choice(&name).map_err(|_| refused.clone())?;
                block_on(switch_provider(store, clock, &name, default_model(kind)))
                    .map_err(|_| refused)?;
                // First the «guardado», then the organizer wakes: the window listens in that order.
                report(Event::Saved(seq, Setting::Provider));
                self.model_changed();
                Ok(())
            }
            Job::SaveModel(name) => {
                let refused = JobError::Setting(Setting::Model);
                // A model of the saved program (with none, Claude Code, the default).
                let kind = block_on(provider(store))
                    .map_err(|_| refused.clone())?
                    .and_then(|p| kind_named(&p))
                    .unwrap_or(ProviderKind::Claude);
                model_choice(kind, &name).map_err(|_| refused.clone())?;
                block_on(save_model(store, clock, &name)).map_err(|_| refused)?;
                report(Event::Saved(seq, Setting::Model));
                self.model_changed();
                Ok(())
            }
            Job::SaveItemOpening(how) => {
                block_on(ibid_core::usecases::save_item_opening(store, clock, how))
                    .map_err(|_| JobError::Setting(Setting::ItemOpening))?;
                report(Event::Saved(seq, Setting::ItemOpening));
                Ok(())
            }
            Job::SaveGuidance(text) => {
                // The organizer reads the guidelines on every note: nothing to announce.
                let saved = match text {
                    Some(t) => block_on(save_guidance(store, clock, &t)).map_err(|_| ()),
                    None => block_on(reset_guidance(store, clock)).map_err(|_| ()),
                };
                saved.map_err(|()| JobError::Setting(Setting::Guidance))?;
                report(Event::Saved(seq, Setting::Guidance));
                Ok(())
            }
            Job::SaveCollapsed(group, closed) => {
                block_on(save_collapsed(store, clock, group, closed)).map_err(JobError::Store)
            }
            Job::SaveSidebarHidden(hidden) => {
                block_on(save_sidebar_hidden(store, clock, hidden)).map_err(JobError::Store)
            }
            Job::SavePageOrder(order) => {
                block_on(ibid_core::usecases::save_page_order(store, clock, order))
                    .map_err(JobError::Store)
            }
            Job::SaveTheme(choice) => {
                block_on(ibid_core::usecases::save_theme_choice(store, clock, choice))
                    .map_err(JobError::Store)
            }
            Job::SaveContentWidth(width) => {
                block_on(ibid_core::usecases::save_content_width(store, clock, width))
                    .map_err(JobError::Store)
            }
            Job::Move { claim, from, to } => {
                let refused = |e| JobError::Move(MoveError::Store(e));
                let old = block_on(store.claim(claim))
                    .map_err(refused)?
                    .ok_or(refused(StoreError::NotFound))?;
                let to = match to {
                    MoveTo::Project(id) => id,
                    // The reserved one is born here if no note has landed in it yet.
                    MoveTo::Inbox => block_on(inbox_or_new(store, clock)).map_err(refused)?,
                    // The person creates the project; if the move fails afterwards, it keeps
                    // existing (the sidebar already shows it) and the line says so.
                    MoveTo::New(name) => {
                        let id = block_on(create_project(store, clock, &name))
                            .map_err(JobError::Project)?;
                        let _ = sidebar_now();
                        id
                    }
                };
                let now =
                    block_on(move_claim(store, clock, claim, from, to)).map_err(JobError::Move)?;
                report(Event::Moved {
                    seq,
                    was: claim,
                    now,
                });
                report(Event::Changed(card(old.message)?));
                sidebar_now()
            }
            Job::Edit { claim, text } => {
                let now =
                    block_on(edit_claim(store, clock, claim, &text)).map_err(JobError::Edit)?;
                report(Event::Edited {
                    seq,
                    was: claim,
                    now,
                });
                let message = block_on(store.claim(now))
                    .map_err(JobError::Store)?
                    .ok_or(JobError::Store(StoreError::NotFound))?
                    .message;
                report(Event::Changed(card(message)?));
                sidebar_now()
            }
            Job::UndoItem(id) => {
                let copy = block_on(store.claim(id))
                    .map_err(|e| JobError::Item(ItemError::Store(e)))?
                    .ok_or(JobError::Item(ItemError::Store(StoreError::NotFound)))?;
                block_on(retract_item(store, clock, id)).map_err(JobError::Item)?;
                let changed = card(copy.message)?;
                // The ones it replaced or concluded change along, as in undoing the note.
                let touched: Vec<MessageId> = changed
                    .lines
                    .iter()
                    .flat_map(|l| l.replaces.iter().chain(&l.concludes))
                    .map(|c| c.message)
                    .collect();
                report(Event::Changed(changed));
                self.redraw(touched, copy.message)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::Item(id) => super::pages::item(store, report, seq, id),
            Job::Deleted => {
                let rows =
                    block_on(ibid_core::usecases::deleted(store)).map_err(JobError::Store)?;
                report(Event::Deleted(seq, rows));
                Ok(())
            }
            Job::ProjectColor(project, color) => {
                block_on(set_project_color(store, clock, project, color)).map_err(|e| match e {
                    ColorError::Store(e) => JobError::Store(e),
                    e => JobError::Color(e),
                })
            }
            Job::RenameProject(project, name) => {
                block_on(rename_project(store, clock, project, &name))
                    .map_err(JobError::Project)?;
                self.redraw_project(project)?;
                sidebar_now()
            }
            Job::DeleteProject(project) => {
                block_on(delete_project(store, clock, project)).map_err(JobError::ProjectTrash)?;
                self.redraw_project(project)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::RestoreProject(project) => {
                block_on(restore_project(store, clock, project)).map_err(JobError::ProjectTrash)?;
                self.redraw_project(project)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::RenameAndRestoreProject(project, name) => {
                block_on(rename_and_restore_project(store, clock, project, &name))
                    .map_err(JobError::ProjectTrash)?;
                self.redraw_project(project)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::ItemAct(id, act) => {
                let copy = block_on(store.claim(id))
                    .map_err(|e| JobError::Item(ItemError::Store(e)))?
                    .ok_or(JobError::Item(ItemError::Store(StoreError::NotFound)))?;
                // Nothing has been written yet: a read that fails here is «não gravou».
                let before = card(copy.message).map_err(|e| match e {
                    JobError::Store(e) => JobError::Item(ItemError::Store(e)),
                    e => e,
                })?;
                super::pages::item_act(store, clock, id, act)?;
                let changed = card(copy.message)?;
                // The notes at the other end of the item, before and after (the undone swap
                // disappears from the card), change along.
                let message = copy.message;
                let touched: Vec<MessageId> = [&before, &changed]
                    .into_iter()
                    .flat_map(|c| c.lines.iter().chain(&c.undone_lines))
                    .filter(|l| l.claim.id == id)
                    .flat_map(|l| {
                        l.replaces
                            .iter()
                            .chain(&l.concludes)
                            .chain(&l.replaced_by)
                            .chain(&l.concluded_by)
                    })
                    .map(|c| c.message)
                    .collect();
                report(Event::Changed(changed));
                self.redraw(touched, message)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::Reload => {
                let mut chat = load_chat(store, clock, PAGE).map_err(JobError::Store)?;
                chat.composer.source = block_on(mention_source(store, &[])).unwrap_or_default();
                report(Event::Loaded(Box::new(chat)));
                self.organize(Poke::Organize);
                Ok(())
            }
        }
    }

    /// Counts the cards of these messages again (without repeats, and without `except`).
    fn redraw(&self, mut ids: Vec<MessageId>, except: MessageId) -> Result<(), JobError> {
        ids.sort_by_key(|m| m.0);
        ids.dedup();
        for m in ids.into_iter().filter(|m| *m != except) {
            if let Some(c) = block_on(card_of(self.deps.store(), m)).map_err(JobError::Store)? {
                (self.report)(Event::Changed(c));
            }
        }
        Ok(())
    }

    /// The cards of the project's notes again: its name or its items changed.
    fn redraw_project(&self, project: EntityId) -> Result<(), JobError> {
        let claims =
            block_on(self.deps.store().claims_of_entity(project)).map_err(JobError::Store)?;
        let mut ids: Vec<MessageId> = claims.iter().map(|c| c.message).collect();
        ids.sort_by_key(|m| m.0);
        ids.dedup();
        for m in ids {
            if let Some(c) = block_on(card_of(self.deps.store(), m)).map_err(JobError::Store)? {
                (self.report)(Event::Changed(c));
            }
        }
        Ok(())
    }

    /// Undo, redo and delete change what counts: the "pode estar desatualizado" notice is redone.
    fn stale_again(&self) -> Result<(), JobError> {
        let all = block_on(stale_notes(self.deps.store())).map_err(JobError::Store)?;
        (self.report)(Event::Stale(all));
        Ok(())
    }

    /// The program or the model changed: the organizer switches before the next note; the one being
    /// organized continues with the earlier one.
    fn model_changed(&self) {
        self.forget.store(true, Ordering::SeqCst);
        self.organize(Poke::Organize);
    }

    /// What the settings show: what is saved, each linked repository with its last read and the
    /// size of the notes file.
    fn settings(&self) -> Result<SettingsData, StoreError> {
        let store = self.deps.store();
        let mut repos = Vec::new();
        for repo in block_on(store.linked_repos())? {
            let at = block_on(oldest_read(store, std::slice::from_ref(&repo)))?;
            repos.push((repo, at));
        }
        Ok(SettingsData {
            provider: block_on(provider(store))?,
            model: block_on(model(store))?,
            guidance: block_on(guidance(store))?,
            repos,
            db_bytes: self.deps.db_bytes(),
        })
    }

    fn organize(&self, why: Poke) {
        let _ = self.wake.send(why);
    }
}
