//! Settings › Data: the notes file, its size and «Abrir a pasta».

use std::path::Path;

use rune::{El, el, text};

use super::super::parts::Button;
use super::{line, section};
use crate::i18n::T;
use crate::state::State;
use crate::theme::{Theme, space, type_};

pub(super) fn view(s: &State, t: &Theme, tr: &T) -> El {
    let mut sec = section(t, "settings-data", tr.data_intro());
    if let Some(db) = &s.db {
        sec = sec.child(
            line(t, "data-file", Some(tr.file_label())).child(
                text(db.display().to_string())
                    .key("data-file-path")
                    .font(type_::MONO)
                    .color(t.text)
                    .selectable(true)
                    .min_w(0.0)
                    .shrink()
                    .wrap_anywhere(),
            ),
        );
    }
    let folder =
        s.db.as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
    let shown = folder.as_ref().map(|d| d.display().to_string());
    let opener = s.open_folder;
    let button = folder.map(|dir| {
        Button::new("data-folder", tr.open_folder())
            .on_press(move |s: &mut State| s.folder_failed = !opener(&dir))
            .el(t)
    });
    // The size and, at the end of its line, «Abrir a pasta» (alone on its line without a size).
    let size = s.settings.data.as_ref().and_then(|d| d.db_bytes);
    let mut l = line(t, "data-size", size.map(|_| tr.size_label()));
    if let Some(bytes) = size {
        l = l.child(
            text(tr.db_size(bytes))
                .key("data-size-value")
                .font(type_::SMALL)
                .color(t.text),
        );
    }
    if size.is_some() || button.is_some() {
        sec = sec.child(l.child(el().grow(1.0)).children(button));
    }
    if let (true, Some(shown)) = (s.folder_failed, shown) {
        sec = sec.child(
            text(tr.folder_not_opened(&shown))
                .key("data-folder-error")
                .font(type_::SMALL)
                .color(t.danger_text)
                .wrap_anywhere()
                .selectable(true)
                .mt(space::S4),
        );
    }
    sec
}
