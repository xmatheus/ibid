//! The requests of a card that the whole window knows: `Ctrl Z` / `Ctrl Shift Z` and the line
//! that says why a card's last request did not work.

use ibid_core::card::Card;
use ibid_core::ids::MessageId;
use ibid_core::model::MessageState;
use ibid_core::ports::StoreError;
use ibid_core::state::Standing;
use ibid_core::usecases::UndoError;
use rune::{El, KeyEvent, Tx, el, row, text};

use super::message::{act, with_chat};
use super::parts::{Button, Tag, error_row, link, tag};
use crate::i18n::T;
use crate::state::{Chat, Screen, State};
use crate::theme::{Theme, type_};
use crate::worker::{Job, JobError};

/// The note that `Ctrl Z` undoes (and `Ctrl Shift Z` redoes): the newest organized one with
/// items, undone or not. None while the newest note is being submitted, waiting or organized: the
/// shortcut does not jump to an older card.
pub(crate) fn undo_target(chat: &Chat) -> Option<&Card> {
    let newest_waiting = chat
        .stream
        .cards
        .last()
        .is_some_and(|c| c.state == MessageState::Waiting);
    if newest_waiting || !chat.composer.sending.is_empty() {
        return None;
    }
    chat.stream
        .cards
        .iter()
        .rev()
        .find(|c| c.state == MessageState::Structured && (!c.lines.is_empty() || c.undone))
}

/// The person is writing: text or undo history in the field, images attached or being
/// read, or the draft of an answer in any card.
pub(crate) fn writing(c: &Chat) -> bool {
    !c.composer.field.text.is_empty()
        || c.composer.field.history_len() != (0, 0)
        || !c.composer.attached.is_empty()
        || c.composer.reading > 0
        || c.stream
            .drafts
            .values()
            .any(|d| d.open || !d.field.text.is_empty())
}

/// `Ctrl Z` belongs to the cards now: nothing written, no menu, dialog or sidebar open. The "Ctrl
/// Z" on the Desfazer button shows up only with this (and on the `undo_target` card).
pub(crate) fn undo_key_acts(c: &Chat) -> bool {
    !writing(c) && c.stream.purge.is_none() && c.stream.menu.is_none() && !c.shell.drawer
}

/// `Ctrl Z` and `Ctrl Shift Z` of the whole window (`App::on_key_capture`). While the person writes
/// (`writing`), they belong to the field; only with nothing written do they undo or redo the
/// message of `undo_target`. With another field focused, or a menu or the dialog open, the key goes
/// on to them.
pub fn undo_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !ev.is_command('z') || ev.mods.alt {
        return false;
    }
    let c = &s.chat;
    let other_field = tx.text_focused() && tx.focused() != Some("field");
    if other_field || !undo_key_acts(c) {
        return false;
    }
    // In the chat, the newest message; on a project page, only the note written on it.
    let target = match &s.screen {
        Screen::Chat => undo_target(c),
        Screen::Project(p) => undo_target(c).filter(|k| Some(k.message.id) == p.sent_here),
        Screen::Fatal(_) | Screen::Settings(_) | Screen::Deleted(_) | Screen::Todo(_) => None,
    };
    let Some(card) = target else {
        return false;
    };
    let id = card.message.id;
    let job = match (ev.mods.shift, card.undone) {
        (false, false) => Job::Undo(id),
        (true, true) => Job::Redo(id),
        _ => return false,
    };
    act(s, id, job);
    true
}

/// A request of this card has not been answered yet.
pub(crate) fn busy(chat: &Chat, id: MessageId) -> bool {
    chat.stream.acting.values().any(|(m, _)| *m == id)
}

/// Why the database did not make the request, for the person.
pub(crate) fn store_why<'a>(tr: &'a T, e: &StoreError) -> &'a str {
    match e {
        StoreError::NotFound => tr.note_gone(),
        StoreError::Conflict => tr.note_changed(),
        _ => tr.create_no_answer(),
    }
}

/// The error of a card's last request: the label (with key `key`), why and, depending on the
/// case, "Ver a nota" (another note blocked the undo) or "Tentar de novo" (the answer by option
/// was not saved).
pub(crate) struct CardError {
    key: String,
    what: String,
    why: El,
    see: Option<El>,
    retry: Option<El>,
}

impl CardError {
    /// `.status` of a message or of a question: "Ver a nota" goes to the end of the line.
    pub(crate) fn row(self, t: &Theme) -> El {
        let see = self.see.map(|l| row().grow(1.0).justify_end().child(l));
        error_row(t, &self.key, &self.what, self.why, see.or(self.retry))
    }

    /// The loose pieces, for the result card's foot, which has its own space.
    pub(crate) fn parts(self, t: &Theme) -> Vec<El> {
        let mut parts = vec![tag(t, Tag::Danger, &self.key, self.what), self.why];
        if let Some(see) = self.see {
            parts.push(el().grow(1.0));
            parts.push(see);
        }
        parts.extend(self.retry);
        parts
    }
}

pub(crate) fn card_error(
    chat: &Chat,
    card: &Card,
    (job, e): &(Job, JobError),
    t: &Theme,
    tr: &T,
) -> CardError {
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    let redo = matches!(job, Job::Redo(_));
    let undo_tag = if redo {
        tr.redo_not_done()
    } else {
        tr.undo_not_done()
    };
    let field_open = chat.stream.drafts.get(&id).is_some_and(|d| d.open);
    let mut see: Option<MessageId> = None;
    let mut retry = false;
    let (undo, what, why) = match (job, e) {
        (_, JobError::Undo(UndoError::Blocked { by })) if redo => {
            // The blocking item is from another note; if its card is loaded, the link
            // goes to it.
            let newer = chat
                .stream
                .cards
                .iter()
                .find_map(|c| c.lines.iter().find(|l| l.claim.id == *by).map(|l| (c, l)));
            see = newer.map(|(c, _)| c.message.id);
            let concluded = match newer {
                Some((_, l)) => l.replaces.is_empty() && !l.concludes.is_empty(),
                None => card.lines.iter().all(|l| l.replaces.is_empty()),
            };
            (true, undo_tag, tr.redo_blocked(concluded).to_owned())
        }
        (_, JobError::Undo(UndoError::Blocked { by })) => {
            let hit = card.lines.iter().find_map(|l| match l.standing {
                Standing::SupersededBy(b) if b == *by => Some((l, false, l.replaced_by.as_ref())),
                Standing::ConcludedBy(b) if b == *by => Some((l, true, l.concluded_by.as_ref())),
                _ => None,
            });
            see = hit.and_then(|(_, _, c)| c).map(|c| c.message);
            let why = match hit {
                Some((l, concluded, _)) => tr.undo_blocked(l.claim.kind, concluded),
                None => tr.undo_blocked_any().to_owned(),
            };
            (true, undo_tag, why)
        }
        (_, JobError::Undo(UndoError::NothingToUndo)) => {
            let why = if redo {
                tr.nothing_to_redo()
            } else {
                tr.nothing_to_undo()
            };
            (true, undo_tag, why.to_owned())
        }
        (_, JobError::Undo(UndoError::AwaitingAnswer)) => {
            (true, undo_tag, tr.undo_awaits_answer().to_owned())
        }
        (_, JobError::Undo(UndoError::Store(e))) => (true, undo_tag, store_why(tr, e).to_owned()),
        // The item's row says so; here only if it is not showing («Mostrar mais»).
        (Job::Move { .. }, _) => {
            let (what, why) = super::picker::not_moved(chat, job, e, tr);
            (false, what, why)
        }
        (Job::UndoItem(now), _) => {
            let line = card.lines.iter().find(|l| l.claim.id == *now);
            let why = match line {
                Some(l) => super::picker::not_undone(l, e, tr),
                None => tr.nothing_to_undo().to_owned(),
            };
            (true, tr.item_not_undone(), why)
        }
        (_, JobError::Panicked) => (false, tr.not_done(), tr.internal_error().to_owned()),
        // With the field open, Enter tries again; by option, the link.
        (Job::Answer(..), JobError::Store(StoreError::Backend(_))) if field_open => (
            false,
            tr.answer_not_saved(),
            tr.answer_no_answer().to_owned(),
        ),
        (Job::Answer(..), JobError::Store(e)) => {
            retry = matches!(e, StoreError::Backend(_));
            (false, tr.answer_not_saved(), store_why(tr, e).to_owned())
        }
        (_, JobError::Store(e)) => (false, tr.not_done(), store_why(tr, e).to_owned()),
        // A card request does not return another error; if it does, it was ibid's.
        _ => (false, tr.not_done(), tr.internal_error().to_owned()),
    };
    let (tag_key, why_key) = if undo {
        (k("blocked"), k("blocked-why"))
    } else {
        (k("card-error"), k("card-error-why"))
    };
    CardError {
        key: tag_key,
        what: what.into(),
        why: text(why)
            .key(why_key)
            .font(type_::SMALL)
            .color(t.text_muted)
            .min_w(0.0)
            .wrap(),
        see: see.map(|msg| {
            link(t, &k("see-note"), tr.see_note().into(), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    with_chat(s, |c| c.stream.expanded.insert(msg));
                    tx.scroll_into_view(format!("msg-{}", msg.0));
                },
            )
        }),
        retry: retry.then(|| {
            let again = job.clone();
            Button::new(&k("card-retry"), tr.try_again())
                .on_press(move |s: &mut State| {
                    act(s, id, again.clone());
                })
                .el(t)
        }),
    }
}
