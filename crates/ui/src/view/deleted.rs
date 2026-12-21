//! «Excluídos» (board `excluidos/01`): the title, then one row per deleted note or item, newest
//! first: the kind as a tag, the text, where it was and when it was deleted, «Restaurar» and, for a
//! whole note, «Apagar definitivamente…». Loading, failed and empty with the existing pieces.

use ibid_core::deleted::{Deleted, DeletedProject};
use ibid_core::model::{ClaimKind, INBOX_NAME};
use rune::{El, ScrollSpec, Tx, col, row, text};

use super::actions::{busy, card_error};
use super::parts::{
    Button, FieldLook, Tag, error_row, field_box, kind_tag, link, skeleton_row, tag,
};
use super::project::row::start_of;
use crate::i18n::{T, kind_name};
use crate::screens::deleted::{self, DeletedScreen, LIST, row_key};
use crate::screens::project_acts;
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};

pub(crate) fn view(s: &State, p: &DeletedScreen, t: &Theme, tr: &T) -> El {
    let mut column = col()
        .key("deleted-col")
        .w_full()
        .max_w(size::CONTENT)
        .child(
            text(tr.deleted_place())
                .key("deleted-title")
                .role("heading")
                .font(type_::TITLE)
                .color(t.text)
                .pt(space::S24)
                .pb(space::S16),
        );
    column = match &p.rows {
        _ if p.failed => column.child(
            error_row(
                t,
                "deleted-error",
                tr.error_tag(),
                text(tr.create_no_answer())
                    .key("deleted-error-why")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                Some(
                    Button::new("deleted-retry", tr.try_again())
                        .on_press(deleted::ask)
                        .el(t),
                ),
            )
            .key("deleted-error-row"),
        ),
        None => column.children(
            [(320.0, 96.0), (240.0, 96.0), (280.0, 96.0)]
                .iter()
                .enumerate()
                .map(|(i, bars)| skeleton_row(t, &format!("deleted-skeleton-{i}"), *bars)),
        ),
        Some(rows) if rows.is_empty() => column.child(
            col()
                .key("deleted-empty")
                .child(
                    text(tr.nothing_deleted())
                        .key("deleted-empty-title")
                        .font(type_::BODY)
                        .color(t.text)
                        .mb(space::S8),
                )
                .child(
                    text(tr.nothing_deleted_body())
                        .key("deleted-empty-body")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .wrap(),
                ),
        ),
        Some(rows) => {
            let keys: Vec<String> = rows.iter().map(row_key).collect();
            let active = p
                .selected
                .clone()
                .filter(|k| keys.contains(k))
                .or(keys.first().cloned());
            let mut list = col()
                .key(LIST)
                .role("list")
                .label(tr.deleted_rows())
                .focus_group();
            if let Some(a) = &active {
                list = list.focus_group_active(a.clone());
            }
            column.child(
                list.children(
                    rows.iter()
                        .map(|d| one(s, d, p.selected.as_deref() == Some(&row_key(d)), t, tr)),
                ),
            )
        }
    };
    let page = col()
        .key("page")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(space::S32)
        .child(
            col()
                .w_full()
                .px(space::S24)
                .pb(space::S24)
                .items_center()
                .child(column),
        );
    crate::view::parts::scroll_bar(t, page)
}

/// One row: the kind's tag, the text (two lines at most), the meta line and the actions.
fn one(s: &State, d: &Deleted, selected: bool, t: &Theme, tr: &T) -> El {
    let key = row_key(d);
    let part = |p: &str| format!("{key}-{p}");
    let tz = s.chat.shell.tz;
    let today = s.chat.shell.now.with_timezone(&tz).date_naive();
    let day = d.at().with_timezone(&tz).date_naive();
    let shown = |n: &String| {
        if n == INBOX_NAME {
            tr.inbox().to_owned()
        } else {
            n.clone()
        }
    };
    let claim_kind = match d {
        Deleted::Item(i) => Some(i.line.claim.kind),
        _ => None,
    };
    let (kind, words, projects, when, message) = match d {
        Deleted::Project(dp) => return project_row(s, dp, &key, selected, t, tr),
        Deleted::Note(n) => (
            tr.note_kind().to_owned(),
            n.message.text.clone(),
            n.projects.iter().map(shown).collect::<Vec<_>>(),
            tr.note_deleted_on(day, today),
            n.message.id,
        ),
        Deleted::Item(i) => (
            kind_name(tr.0, i.line.claim.kind).to_owned(),
            i.line.claim.text.clone(),
            i.line.projects.iter().map(shown).collect(),
            tr.undone_on(i.line.claim.kind, day, today),
            i.line.claim.message,
        ),
    };
    let mut meta = projects.join(tr.list_sep());
    if !meta.is_empty() {
        meta.push_str(tr.meta_sep());
    }
    meta.push_str(&when);
    let busy = busy(&s.chat, message);
    let restore_d = d.clone();
    let mut actions = row()
        .key(part("actions"))
        .flex_wrap()
        .items_center()
        .gap(space::S8)
        .mt(space::S8)
        .child(
            Button::new(&part("restore"), tr.restore())
                .loading(busy)
                .on_press(move |s: &mut State| deleted::restore(s, &restore_d))
                .el(t),
        );
    match d {
        Deleted::Note(_) => {
            actions = actions.child(
                Button::new(&part("purge"), tr.purge_menu())
                    .disabled(busy)
                    .on_press(move |s: &mut State| crate::view::dialog::open(s, message))
                    .el(t),
            );
        }
        Deleted::Project(_) => {}
        Deleted::Item(_) => {
            actions = actions
                .child(
                    text(tr.only_whole_note())
                        .key(part("only-note"))
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(
                    link(t, &part("see"), tr.see_in_chat().into(), false).on_press(
                        move |s: &mut State, tx: &mut Tx| {
                            crate::nav::go(s, tx, crate::nav::Dest::ChatAt(message))
                        },
                    ),
                );
        }
    }
    // The error of the last request of its note (a restore that did not work), as on the card.
    let error = s.chat.stream.card_errors.get(&message).and_then(|e| {
        let card = s
            .chat
            .stream
            .cards
            .iter()
            .find(|c| c.message.id == message)?;
        Some(card_error(&s.chat, card, e, t, tr).row(t).mt(space::S8))
    });
    let mut line = col()
        .key(key.clone())
        .py(space::S8)
        .px(space::S8)
        .mx(-space::S8)
        .radius(radius::MD)
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider)
        .child(
            row()
                .items_center()
                .gap(space::S8)
                .child(kind_tag(t, &part("kind"), claim_kind, kind.clone()))
                .child(
                    text(meta)
                        .key(part("meta"))
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                ),
        )
        .child(
            text(start_of(&words, 240))
                .key(part("text"))
                .font(type_::BODY)
                .color(t.text)
                .mt(space::S4)
                .max_lines(2)
                .wrap_anywhere(),
        )
        .child(actions)
        .children(error);
    line = if selected {
        line.fill(t.tint_selected)
    } else {
        line.hover_fill(t.tint_hover)
    };
    let (focus_key, open_d) = (key.clone(), d.clone());
    line.role("listitem")
        .label(format!("{kind}: {}", start_of(&words, 60)))
        .focusable(true)
        .no_focus_ring()
        .on_press(move |s: &mut State, tx: &mut Tx| deleted::enter(s, tx, &open_d))
        .on_focus_change(move |s: &mut State, on: bool, _: &mut Tx| {
            if on && let crate::state::Screen::Deleted(p) = &mut s.screen {
                p.selected = Some(focus_key.clone());
            }
        })
}

/// An excluded project: the tag, its name, how many items went with it and when, and «Restaurar».
/// If another project took its name meanwhile, the refusal says so, with a field for a new name and
/// «Renomear e restaurar».
fn project_row(s: &State, dp: &DeletedProject, key: &str, selected: bool, t: &Theme, tr: &T) -> El {
    let part = |p: &str| format!("{key}-{p}");
    let tz = s.chat.shell.tz;
    let today = s.chat.shell.now.with_timezone(&tz).date_naive();
    let day = dp.at.with_timezone(&tz).date_naive();
    let when = tr.undone_on(ClaimKind::Fact, day, today);
    let id = dp.project.id;
    let busy = project_acts::busy(s, id);
    let taken = project_acts::name_taken(s, id);
    let mut line = col()
        .key(key.to_owned())
        .py(space::S8)
        .px(space::S8)
        .mx(-space::S8)
        .radius(radius::MD)
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider)
        .child(
            row()
                .items_center()
                .gap(space::S8)
                .child(tag(
                    t,
                    Tag::Neutral,
                    &part("kind"),
                    tr.deleted_project_kind().into(),
                ))
                .child(
                    text(tr.deleted_project_meta(dp.items, &when))
                        .key(part("meta"))
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                ),
        )
        .child(
            text(dp.project.name.clone())
                .key(part("text"))
                .font(type_::BODY)
                .color(t.text)
                .mt(space::S4)
                .max_lines(2)
                .wrap_anywhere(),
        );
    if taken {
        let field = match &s.screen {
            crate::state::Screen::Deleted(p) => p.new_names.get(&id),
            _ => None,
        };
        let empty = rune::TextEdit::new("");
        let edit = field.unwrap_or(&empty);
        let input = rune::text_input(edit, type_::BODY)
            .key(part("new-name"))
            .label(tr.project_name())
            .color(t.text)
            .w_full()
            .on_edit_opt(move |s: &mut State| match &mut s.screen {
                crate::state::Screen::Deleted(p) => Some(p.new_names.entry(id).or_default()),
                _ => None,
            });
        let why = match project_acts::new_name_refused(s, id) {
            Some(e) => tr.rename_problem(e, edit.text.trim()),
            None => tr.restore_taken(&dp.project.name),
        };
        line = line
            .child(
                text(why)
                    .key(part("taken"))
                    .font(type_::SMALL)
                    .color(t.danger_text)
                    .mt(space::S8)
                    .wrap(),
            )
            .child(
                row()
                    .mt(space::S8)
                    .gap(space::S8)
                    .items_center()
                    .child(
                        field_box(
                            t,
                            &part("new-name-box"),
                            FieldLook {
                                focused: edit.focused,
                                ..FieldLook::default()
                            },
                            input,
                        )
                        .grow(1.0)
                        .min_w(0.0),
                    )
                    .child(
                        Button::new(&part("rename-restore"), tr.rename_and_restore())
                            .loading(busy)
                            .disabled(edit.text.trim().is_empty())
                            .on_press(move |s: &mut State| deleted::rename_and_restore(s, id))
                            .el(t),
                    ),
            );
    } else {
        let error = s.projects.refused.contains_key(&id).then(|| {
            let said = match project_acts::absorbed_name_taken(s, id) {
                Some(name) => tr.restore_taken_absorbed(name),
                None => tr.create_no_answer().to_owned(),
            };
            text(said)
                .key(part("error"))
                .font(type_::SMALL)
                .color(t.danger_text)
                .mt(space::S8)
                .wrap()
        });
        line = line
            .child(
                row().key(part("actions")).mt(space::S8).child(
                    Button::new(&part("restore"), tr.restore())
                        .loading(busy)
                        .on_press(move |s: &mut State| project_acts::restore(s, id))
                        .el(t),
                ),
            )
            .children(error);
    }
    line = if selected {
        line.fill(t.tint_selected)
    } else {
        line.hover_fill(t.tint_hover)
    };
    let focus_key = key.to_owned();
    line.role("listitem")
        .label(format!(
            "{}: {}",
            tr.deleted_project_kind(),
            dp.project.name
        ))
        .focusable(true)
        .no_focus_ring()
        .on_focus_change(move |s: &mut State, on: bool, _: &mut Tx| {
            if on && let crate::state::Screen::Deleted(p) = &mut s.screen {
                p.selected = Some(focus_key.clone());
            }
        })
}

#[cfg(test)]
mod tests {
    use ibid_core::ids::MessageId;
    use pollster::block_on;
    use rune::{Key, Mods};

    use crate::sample::{Notes, item, reply};
    use crate::state::Screen;
    use crate::testing::{chat_of, click, el, press, settle, text_of, with_model};

    /// A note with two items in «notas» and one with a single item in «api».
    fn notes() -> (Notes, MessageId, MessageId) {
        let notes = Notes::new();
        notes.project("notas");
        notes.project("api");
        notes.at("2026-12-18T14:00:00Z");
        let two = notes.note(
            "duas coisas do #notas: a migração e a ação",
            Some(Ok(reply(
                &[
                    item("task", "Revisar a migração", &["notas"]),
                    item("idea", "Ação em lote não é só", &["notas"]),
                ],
                &[],
                None,
            ))),
        );
        notes.at("2026-12-18T14:05:00Z");
        let one = notes.note(
            "no #api a água viva",
            Some(Ok(reply(
                &[item("fact", "Água viva no relatório", &["api"])],
                &[],
                None,
            ))),
        );
        (notes, two, one)
    }

    fn open_page(rt: &mut rune::Runtime<crate::state::State>) {
        click(rt, "nav-deleted");
        settle(rt, "a lista", |rt| match &rt.state.screen {
            Screen::Deleted(p) => p.rows.is_some(),
            _ => false,
        });
    }

    #[test]
    fn the_sidebar_row_is_always_there_and_counts_only_when_something_is_deleted() {
        let (notes, _, _) = notes();
        let (mut rt, _model) = with_model(&notes);
        settle(&mut rt, "a contagem lida", |rt| {
            rt.find("nav-deleted").is_some()
        });
        assert_eq!(text_of(&rt, "nav-deleted-label"), "Excluídos");
        assert_eq!(text_of(&rt, "nav-deleted-count"), "");
        open_page(&mut rt);
        assert_eq!(text_of(&rt, "deleted-empty-title"), "Nada excluído.");
    }

    #[test]
    fn a_deleted_note_is_listed_restored_and_offers_the_permanent_delete() {
        let (notes, _, one) = notes();
        notes.undo(one);
        let (mut rt, _model) = with_model(&notes);
        // The app reads the count on start (`Event::Loaded`); here the page's read gives it.
        open_page(&mut rt);
        assert_eq!(chat_of(&rt).shell.deleted, 1);
        assert_eq!(text_of(&rt, "nav-deleted-count"), "1");
        let row = format!("deleted-note-{}", one.0);
        assert_eq!(text_of(&rt, &format!("{row}-kind")), "Nota");
        assert_eq!(text_of(&rt, &format!("{row}-text")), "no #api a água viva");
        assert!(text_of(&rt, &format!("{row}-meta")).starts_with("api · Excluída em"));
        click(&mut rt, &format!("{row}-purge"));
        assert!(chat_of(&rt).stream.purge.is_some(), "the existing dialog");
        press(&mut rt, Key::Escape, Mods::default());
        click(&mut rt, &format!("{row}-restore"));
        settle(&mut rt, "restaurada", |rt| chat_of(rt).shell.deleted == 0);
        settle(&mut rt, "a lista vazia", |rt| {
            rt.find("deleted-empty").is_some()
        });
        assert_eq!(text_of(&rt, "nav-deleted-count"), "");
    }

    #[test]
    fn a_single_item_offers_only_restore_and_says_the_whole_note_is_what_deletes_for_good() {
        let (notes, two, _) = notes();
        let claims = block_on(ibid_core::ports::Store::claims_of_message(
            notes.store(),
            two,
        ))
        .unwrap();
        block_on(ibid_core::usecases::delete_item(
            notes.store(),
            notes.clock(),
            claims[0].id,
        ))
        .unwrap();
        let (mut rt, _model) = with_model(&notes);
        open_page(&mut rt);
        let row = format!("deleted-item-{}", claims[0].id.0);
        assert_eq!(text_of(&rt, &format!("{row}-kind")), "Tarefa");
        assert!(rt.find(&format!("{row}-purge")).is_none());
        assert_eq!(
            text_of(&rt, &format!("{row}-only-note")),
            "Só a nota inteira pode ser apagada definitivamente."
        );
        // ↑ ↓ and Enter: the item opens.
        rt.update(move |_, tx| tx.focus(format!("deleted-item-{}", claims[0].id.0), true));
        rt.frame(0.016);
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.state.panel.is_some(), "the item opens");
        assert!(el(&rt, "item-panel").rect[2] > 0.0);
    }

    #[test]
    fn an_excluded_project_is_one_row_restored_with_its_items() {
        let (notes, _, _) = notes();
        let api = crate::sample::project_id(&notes, "api");
        notes.at("2026-12-18T15:00:00Z");
        block_on(ibid_core::usecases::delete_project(
            notes.store(),
            notes.clock(),
            api,
        ))
        .unwrap();
        let (mut rt, _model) = with_model(&notes);
        open_page(&mut rt);
        let row = format!("deleted-project-{}", api.0);
        assert_eq!(text_of(&rt, &format!("{row}-kind")), "Projeto");
        assert_eq!(text_of(&rt, &format!("{row}-text")), "api");
        assert_eq!(
            text_of(&rt, &format!("{row}-meta")),
            "1 item · Excluído em 18/12"
        );
        // Its item is not listed apart from it.
        assert_eq!(chat_of(&rt).shell.deleted, 1);
        click(&mut rt, &format!("{row}-restore"));
        settle(&mut rt, "restaurado", |rt| chat_of(rt).shell.deleted == 0);
        assert!(
            chat_of(&rt).shell.projects.iter().any(|p| p.name == "api"),
            "back in the sidebar"
        );
    }

    #[test]
    fn restoring_a_project_whose_name_was_taken_offers_a_new_name() {
        let (notes, _, _) = notes();
        let api = crate::sample::project_id(&notes, "api");
        notes.at("2026-12-18T15:00:00Z");
        block_on(ibid_core::usecases::delete_project(
            notes.store(),
            notes.clock(),
            api,
        ))
        .unwrap();
        notes.project("API");
        let (mut rt, _model) = with_model(&notes);
        open_page(&mut rt);
        let row = format!("deleted-project-{}", api.0);
        click(&mut rt, &format!("{row}-restore"));
        settle(&mut rt, "a recusa", |rt| {
            rt.find(&format!("{row}-taken")).is_some()
        });
        assert_eq!(
            text_of(&rt, &format!("{row}-taken")),
            "O nome «api» agora é de outro projeto. Escolha outro nome para este e restaure."
        );
        click(&mut rt, &format!("{row}-new-name"));
        crate::testing::typ(&mut rt, "api antiga");
        click(&mut rt, &format!("{row}-rename-restore"));
        settle(&mut rt, "restaurado", |rt| chat_of(rt).shell.deleted == 0);
        assert!(
            chat_of(&rt)
                .shell
                .projects
                .iter()
                .any(|p| p.name == "api antiga")
        );
    }

    #[test]
    fn restoring_a_project_whose_absorbed_name_was_taken_offers_no_rename() {
        let (notes, _, _) = notes();
        let api = crate::sample::project_id(&notes, "api");
        notes.project("ibid");
        let ibid = crate::sample::project_id(&notes, "ibid");
        notes.at("2026-12-18T16:00:00Z");
        block_on(ibid_core::usecases::merge(
            notes.store(),
            notes.clock(),
            ibid,
            api,
        ))
        .unwrap();
        notes.at("2026-12-18T17:00:00Z");
        block_on(ibid_core::usecases::delete_project(
            notes.store(),
            notes.clock(),
            api,
        ))
        .unwrap();
        notes.project("ibid");
        let (mut rt, _model) = with_model(&notes);
        open_page(&mut rt);
        let row = format!("deleted-project-{}", api.0);
        click(&mut rt, &format!("{row}-restore"));
        settle(&mut rt, "a recusa", |rt| {
            rt.find(&format!("{row}-error")).is_some()
        });
        assert_eq!(
            text_of(&rt, &format!("{row}-error")),
            "O nome «ibid» agora é de outro projeto. Renomeie ou exclua o outro projeto e tente restaurar de novo."
        );
        assert!(
            rt.find(&format!("{row}-rename-restore")).is_none(),
            "renaming this project cannot fix an absorbed name"
        );
        assert!(rt.find(&format!("{row}-new-name")).is_none());
    }
}
