//! The command blocks to copy: what was just copied, and whether the clipboard accepted it. Valid
//! on any screen (`State::copied`).

use rune::Tx;

use crate::state::State;

/// How many seconds the block says «Copiado» (or «Não copiado»).
pub const SHOWN_FOR: f64 = 2.0;

/// The block with key `key` was copied (`ok`) or refused, and until when (frame clock) the button
/// says so.
#[derive(Debug, Clone, PartialEq)]
pub struct Copied {
    pub key: String,
    pub ok: bool,
    pub until: f64,
}

/// Copies `text` (the block `key`). The button only says «Copiado» when the clipboard accepts it;
/// now, if the state's `copy` already knows (tests), or when the answer arrives.
pub fn copy(s: &mut State, tx: &mut Tx, key: &str, text: &str) {
    if let Some(ok) = (s.copy)(tx, text, key) {
        done(s, tx, key, ok);
    }
}

/// The clipboard answered for the block `key`.
pub fn done(s: &mut State, tx: &mut Tx, key: &str, ok: bool) {
    s.copied = Some(Copied {
        key: key.to_owned(),
        ok,
        until: s.chat.shell.clock + SHOWN_FOR,
    });
    let tr = crate::i18n::T(s.lang);
    let said = if ok { tr.copied() } else { tr.not_copied() };
    tx.announce(said, rune::LiveRegion::Polite);
}

/// The app's `copy`: the real clipboard, which answers later.
pub fn system(tx: &mut Tx, text: &str, key: &str) -> Option<bool> {
    let key = key.to_owned();
    tx.copy_then(text.to_owned(), move |s: &mut State, r, tx| {
        done(s, tx, &key, r.is_ok())
    });
    None
}

/// After the two seconds, the button goes back to «Copiar». Says whether it changed and, if not, in
/// how many seconds it changes.
pub fn tick(copied: &mut Option<Copied>, t: f64) -> (bool, Option<f64>) {
    match copied {
        Some(c) if t >= c.until => {
            *copied = None;
            (true, None)
        }
        Some(c) => (false, Some(c.until - t)),
        None => (false, None),
    }
}
