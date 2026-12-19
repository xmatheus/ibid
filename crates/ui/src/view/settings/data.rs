//! Ajustes › Dados: o arquivo de notas, o tamanho dele e «Abrir a pasta».

use std::path::Path;

use rune::{El, row, text};

use super::super::parts::Button;
use super::{line, section};
use crate::i18n::T;
use crate::state::State;
use crate::theme::{Theme, space, type_};

pub(super) fn view(s: &State, t: &Theme, tr: &T) -> El {
    let mut sec = section(
        t,
        "settings-data",
        tr.section_data(),
        tr.data_intro(),
        false,
    );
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
    if let Some(bytes) = s.settings.data.as_ref().and_then(|d| d.db_bytes) {
        sec = sec.child(
            line(t, "data-size", Some(tr.size_label())).child(
                text(tr.db_size(bytes))
                    .key("data-size-value")
                    .font(type_::SMALL)
                    .color(t.text),
            ),
        );
    }
    let folder =
        s.db.as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
    if let Some(dir) = folder {
        let opener = s.open_folder;
        let shown = dir.display().to_string();
        sec = sec.child(
            row().mt(space::S8).child(
                Button::new("data-folder", tr.open_folder())
                    .on_press(move |s: &mut State| s.folder_failed = !opener(&dir))
                    .el(t),
            ),
        );
        if s.folder_failed {
            sec = sec.child(
                text(tr.folder_not_opened(&shown))
                    .key("data-folder-error")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap_anywhere()
                    .selectable(true)
                    .mt(space::S8),
            );
        }
    }
    sec
}
