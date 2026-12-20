//! `.quiet` above the field: what happened to the note written on this page — organizing, what
//! it turned into (with «ver» and «Desfazer») or that it was not organized. It goes away when
//! another note is submitted or the page is left behind.

use ibid_core::model::{MessageState, StructureFailure};
use rune::{El, Tx, row, text};

use crate::i18n::T;
use crate::screens::project::{ProjectScreen, reveal};
use crate::state::{Screen, State};
use crate::theme::{Theme, size, space, type_};
use crate::view::actions::{undo_key_acts, undo_target};
use crate::view::message::{act, cancelled_parts, organizing_parts};
use crate::view::parts::{Button, Tag, link, spinner, tag};
use crate::worker::Job;

/// The line, if a note was written on this page.
pub(crate) fn line(s: &State, p: &ProjectScreen, t: &Theme, tr: &T) -> Option<El> {
    let chat = &s.chat;
    let quiet = || {
        row()
            .key("sent")
            .w_full()
            .min_h(size::STATUS)
            .mb(space::S16)
            .flex_wrap()
            .items_center()
            .gap(space::S8)
    };
    let small = |key: &str, says: String| {
        text(says)
            .key(key.to_owned())
            .font(type_::SMALL)
            .color(t.text_muted)
            .min_w(0.0)
            .wrap()
    };
    let organizing = |label: String| {
        quiet()
            .child(spinner(t, "sent-spin"))
            .child(small("sent-says", label))
    };
    if p.sending.is_some() {
        return Some(organizing(tr.organizing().into()));
    }
    let id = p.sent_here?;
    let card = chat.stream.cards.iter().find(|c| c.message.id == id)?;
    let down = chat.shell.health.down_since().is_some();
    Some(match &card.state {
        MessageState::Waiting
            if (chat.shell.queued || down) && !chat.stream.started.contains_key(&id) =>
        {
            quiet().child(tag(t, Tag::Neutral, "sent-queued", tr.queued().into()))
        }
        // The seconds and, after 10 s, «Cancelar», as in the flow (board 08).
        MessageState::Waiting => quiet()
            .child(spinner(t, "sent-spin"))
            .children(organizing_parts(chat, id, "sent-says".into(), t, tr)),
        // Cancelled by the person: neutral label and «Organizar», never the red error.
        MessageState::Unstructured(StructureFailure::Cancelled) => {
            let keys = ["sent-failed", "sent-says", "sent-organize"].map(String::from);
            quiet().children(cancelled_parts(id, keys, t, tr))
        }
        MessageState::Unstructured(why) => quiet()
            .child(tag(
                t,
                Tag::Danger,
                "sent-failed",
                tr.not_organized().into(),
            ))
            .child(small(
                "sent-says",
                format!(
                    "{}; {}",
                    tr.failure(*why, chat.shell.provider.as_deref()),
                    tr.note_is_saved()
                ),
            ))
            .child(
                Button::new("sent-retry", tr.try_again())
                    .on_press(move |s: &mut State| {
                        if let Some(w) = &s.worker {
                            let _ = w.send(Job::Retry(id));
                        }
                    })
                    .el(t),
            ),
        MessageState::AwaitingAnswer => quiet()
            .child(tag(
                t,
                Tag::Neutral,
                "sent-question",
                tr.question_tag().into(),
            ))
            .child(
                link(t, "sent-answer", tr.answer_in_chat().into(), false).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        crate::nav::go(s, tx, crate::nav::Dest::ChatAt(id));
                    },
                ),
            ),
        MessageState::Structured => {
            let (says, pills) = crate::view::result::summary(card, t, tr);
            let mut line = quiet().child(
                text(says)
                    .key("sent-says")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .min_w(0.0)
                    .wrap()
                    .pills(pills),
            );
            // The new item of this page (the first, if the note became several).
            let name = p.stored_name();
            let mine = card
                .lines
                .iter()
                .find(|l| l.projects.iter().any(|n| n == name))
                .map(|l| l.claim.id);
            if let (Some(claim), false) = (mine, card.undone) {
                line = line.child(link(t, "sent-see", tr.see().into(), false).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        if let Screen::Project(p) = &mut s.screen {
                            reveal(p, tx, claim);
                        }
                    },
                ));
            }
            if !card.undone && !card.lines.is_empty() {
                let mut undo =
                    Button::new("sent-undo", tr.delete_items()).on_press(move |s: &mut State| {
                        act(s, id, Job::Undo(id));
                    });
                if undo_key_acts(chat) && undo_target(chat).is_some_and(|c| c.message.id == id) {
                    undo = undo.cap(tr.ctrl_z());
                }
                line = line.child(undo.el(t));
            }
            line
        }
    })
}
