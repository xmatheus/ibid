//! The image viewer (board `chat/12`): a sent image of a note, whole, over the window. State and
//! keys only; the drawing is `view/viewer.rs`. It walks the images of the one note it was opened
//! from, wrapping at the ends (nothing disabled, nothing that disappears under the focus).

use std::collections::HashMap;

use ibid_core::ids::MessageId;
use rune::{Key, KeyEvent, Pixels, Tx};

use crate::state::State;
use crate::worker::Job;

pub const CLOSE: &str = "viewer-close";
pub const PREV: &str = "viewer-prev";
pub const NEXT: &str = "viewer-next";

/// The key of the thumbnail of image `i` of a note: where the viewer opens from and returns to.
pub fn thumb_key(id: MessageId, i: usize) -> String {
    format!("msg-thumb-{}-{i}", id.0)
}

/// What the viewer has of one image.
pub enum Pic {
    /// Asked of the worker, which reads and decodes it off the window thread.
    Loading,
    Ready(Pixels),
    /// Missing from the database or not drawable.
    Unreadable,
}

pub struct Viewer {
    /// The note the images belong to: its removal closes the viewer.
    pub note: MessageId,
    /// The sha256 of each image of the note, in order.
    pub images: Vec<String>,
    pub at: usize,
    pub pics: HashMap<String, Pic>,
    /// The thumbnail it was opened from: focus returns to it on close.
    pub back_to: String,
}

impl Viewer {
    pub fn current(&self) -> Option<&Pic> {
        self.images.get(self.at).and_then(|sha| self.pics.get(sha))
    }
}

/// Opens image `at` of the note `id`, from its thumbnail in the chat.
pub fn open(s: &mut State, tx: &mut Tx, id: MessageId, at: usize) {
    let Some(card) = s.chat.stream.cards.iter().find(|c| c.message.id == id) else {
        return;
    };
    let all = &card.message.attachments;
    let images = all.iter().map(|a| a.sha256.clone()).collect();
    open_from(s, tx, id, images, at, thumb_key(id, at));
}

/// Opens image `at` of `images`, those of the note `id`, which may not be loaded in the chat; the
/// focus returns to `back_to`. Never over another overlay.
pub fn open_from(
    s: &mut State,
    tx: &mut Tx,
    id: MessageId,
    images: Vec<String>,
    at: usize,
    back_to: String,
) {
    if !s.screen.live()
        || s.viewer.is_some()
        || s.new_project.is_some()
        || s.picker.is_some()
        || s.palette.is_some()
        || s.chat.stream.purge.is_some()
        || at >= images.len()
    {
        return;
    }
    s.viewer = Some(Viewer {
        note: id,
        images,
        at,
        pics: HashMap::new(),
        back_to,
    });
    ask(s);
    tx.focus_when_shown(CLOSE, false);
}

/// Closes and returns focus to the thumbnail.
pub fn close(s: &mut State, tx: &mut Tx) {
    if let Some(v) = s.viewer.take() {
        crate::nav::focus_back(s, tx, Some(&v.back_to));
    }
}

/// The previous or next image of the note; past the last one it comes back to the first.
pub fn step(s: &mut State, forward: bool) {
    let Some(v) = &mut s.viewer else { return };
    let n = v.images.len();
    if n < 2 {
        return;
    }
    v.at = if forward {
        (v.at + 1) % n
    } else {
        (v.at + n - 1) % n
    };
    ask(s);
}

/// Asks the worker for the shown image, once, and lets go of every decoded image but it and its
/// two neighbours.
fn ask(s: &mut State) {
    let Some(v) = &mut s.viewer else { return };
    let n = v.images.len();
    let keep = [(v.at + n - 1) % n, v.at, (v.at + 1) % n].map(|i| v.images[i].clone());
    v.pics.retain(|sha, _| keep.contains(sha));
    let sha = v.images[v.at].clone();
    if v.pics.contains_key(&sha) {
        return;
    }
    v.pics.insert(sha.clone(), Pic::Loading);
    if let Some(w) = &s.worker
        && w.send(Job::Image(sha.clone())).is_err()
    {
        v.pics.insert(sha, Pic::Unreadable);
    }
}

/// The note `id` was removed: if the viewer shows its images it closes, and the focus goes home (the
/// thumbnail it would go back to is gone).
pub fn note_removed(s: &mut State, tx: &mut Tx, id: MessageId) {
    if s.viewer.as_ref().is_some_and(|v| v.note == id) {
        s.viewer = None;
        crate::nav::focus_home(s, tx);
    }
}

/// The worker answered: only an image this viewer asked for is kept.
pub fn arrived(s: &mut State, sha: &str, pixels: Option<Pixels>) {
    if let Some(slot) = s.viewer.as_mut().and_then(|v| v.pics.get_mut(sha)) {
        *slot = pixels.map_or(Pic::Unreadable, Pic::Ready);
    }
}

/// The keys while the viewer is open: ← → walk, `Esc` closes (through `nav::escape`); the rest
/// stays with Rune (Tab inside the dialog) and none reaches the screen below.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !ev.mods.is_empty() {
        return false;
    }
    match ev.key {
        Key::Escape => crate::nav::escape(s, tx),
        Key::Left | Key::Right => {
            step(s, ev.key == Key::Right);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests;
