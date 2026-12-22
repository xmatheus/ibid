//! A project's page (boards `projeto/01` and `projeto/02`, option A): the header with the name,
//! when it was created, the repositories and what is valid; the note left unorganized; the sections
//! by kind and, last, the open issues and PRs.

pub(crate) mod head;
mod host;
pub(crate) mod issue_menu;
pub(crate) mod row;
pub(crate) mod sections;
pub(crate) mod sent;
#[cfg(test)]
mod tests_big;
#[cfg(test)]
mod tests_collapse;
#[cfg(test)]
mod tests_page;

use ibid_core::project_page::ProjectPage;
use rune::{El, ScrollSpec, Tx, col, icon, row, text};

use super::parts::{Button, Tag, chip, error_row, key_hints, link, outside_tab, tag};
use crate::i18n::T;
use crate::icons;
use crate::screens::project::{ProjectScreen, RowKey, refresh, rows};
use crate::state::State;
use crate::theme::{Theme, size, space, type_};

pub(crate) fn view(s: &State, p: &ProjectScreen, t: &Theme, tr: &T) -> El {
    let mut column = col()
        .key("page-col")
        .w_full()
        .max_w(crate::screens::width::content(&s.chat.shell))
        .child(head::view(s, p, t, tr));
    if p.failed {
        column = column.child(
            error_row(
                t,
                "page-error",
                tr.error_tag(),
                text(tr.create_no_answer())
                    .key("page-error-why")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                Some(
                    Button::new("page-retry", tr.try_again())
                        .on_press(refresh)
                        .el(t),
                ),
            )
            .key("page-error-row"),
        );
    } else if p.gone() {
        column = column.child(
            text(tr.project_gone())
                .key("page-gone")
                .font(type_::BODY)
                .color(t.text_muted)
                .wrap(),
        );
    }
    // No item at all; "Notas sem projeto" that does not exist in the database yet too.
    let no_items = match &p.page {
        Some(page) => page.listed_n() + page.inactive_n() == 0,
        None => p.inbox() && p.answered && p.asked.is_none() && !p.failed,
    };
    if let Some(page) = &p.page {
        column = column.child(list(s, p, page, t, tr, no_items && !p.failed));
    } else if no_items && !p.failed {
        column = column.child(empty(p, t, tr));
    } else if p.loading() {
        // Read on the worker: rows in the shape of the page's until it lands.
        column = column.child(
            col()
                .key("page-skeleton")
                .mt(space::S24)
                .gap(space::S4)
                .children(
                    [
                        (320.0, 96.0),
                        (240.0, 0.0),
                        (280.0, 96.0),
                        (200.0, 0.0),
                        (260.0, 96.0),
                    ]
                    .iter()
                    .enumerate()
                    .map(|(i, bars)| {
                        super::parts::skeleton_row(t, &format!("page-skeleton-{i}"), *bars)
                    }),
                ),
        );
    }
    // `.page`: 24 on the sides, the 640 column in the middle; scrolls and fades at the scroll edge.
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

/// The page list: the row of unorganized notes, the sections and the issues and PRs. It is a single
/// Tab stop, on the chosen row (or the first); the arrows move through the rows (`on_key`), and
/// Tab leaves through the chosen row's controls and the links outside the rows.
fn list(
    s: &State,
    p: &ProjectScreen,
    page: &ProjectPage,
    t: &Theme,
    tr: &T,
    empty_too: bool,
) -> El {
    let all = rows(p);
    let active = p
        .selected
        .as_ref()
        .filter(|r| all.contains(r))
        .or(all.first())
        .cloned();
    let mut list = col()
        .key("page-rows")
        .role("list")
        .label(tr.page_rows())
        .focus_group();
    if let Some(a) = &active {
        list = list.focus_group_active(a.key());
    }
    if empty_too {
        list = list.child(empty(p, t, tr));
    }
    if !page.unorganized.is_empty() {
        let off = active.as_ref() != Some(&RowKey::Unorganized);
        list = list.child(outside_tab(off, || unorganized(p, page, t, tr)));
    }
    if p.order == ibid_core::usecases::PageOrder::ByDate {
        list = list.child(sections::by_date(s, p, page, t, tr, active.as_ref()));
    } else {
        for sec in &page.sections {
            list = list.children(sections::section(s, p, page, sec, t, tr, active.as_ref()));
        }
    }
    list.children(host::section(s, p, page, t, tr, active.as_ref()))
}

/// The note (or notes) tagged with the project that was not organized: the label, its start
/// and «ver no chat», on the newest.
fn unorganized(p: &ProjectScreen, page: &ProjectPage, t: &Theme, tr: &T) -> El {
    let at = RowKey::Unorganized;
    let says = match page.unorganized.as_slice() {
        [one] => tr.left_unorganized(&row::start_of(
            row::without_trailing_projects(&one.text),
            60,
        )),
        many => tr.left_unorganized_n(many.len()),
    };
    let newest = page.unorganized.first().map(|m| m.id);
    let mut line = row()
        .key(at.key())
        .mt(space::S16)
        .min_h(size::ROW)
        .py(space::S4)
        .px(space::S8)
        .mx(-space::S8)
        .radius(crate::theme::radius::MD)
        .items_center()
        .gap(space::S8)
        .child(tag(
            t,
            Tag::Danger,
            "unorganized-tag",
            tr.not_organized().into(),
        ))
        .child(
            text(says)
                .key("unorganized-says")
                .font(type_::SMALL)
                .color(t.text_muted)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        );
    if let Some(m) = newest {
        line = line.child(
            link(t, "unorganized-see", tr.see_in_chat_lc().into(), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    crate::nav::go(s, tx, crate::nav::Dest::ChatAt(m))
                },
            ),
        );
    }
    line = if p.selected.as_ref() == Some(&at) {
        line.fill(t.tint_selected)
    } else {
        line.hover_fill(t.tint_hover)
    };
    let label = tr.not_organized().to_owned();
    sections::focusable(line, at, label)
}

/// The field's key hint when the page has rows and its keys act (focus on a row,
/// or nowhere): move and open, or, on an issue or PR, the items that cite it and open in the
/// browser.
pub(crate) fn hints(s: &State, p: &ProjectScreen, t: &Theme, tr: &T) -> Option<El> {
    // The colour popover is checked itself: the hint goes in its first frame, before the focus
    // reaches a swatch and `keys_act` follows.
    if s.chat.composer.field.focused
        || !p.keys_act
        || rows(p).is_empty()
        || crate::screens::color::is_open(s)
    {
        return None;
    }
    let pairs: &[(&str, &str)] = match p.selected {
        // With the panel open, the arrows switch its item.
        Some(RowKey::Item(_)) if s.panel.is_some() => &[
            (tr.up_down(), tr.hint_panel_follows()),
            (tr.esc(), tr.hint_closes()),
        ],
        Some(RowKey::Host(_)) => &[
            (tr.enter(), tr.hint_citing()),
            (tr.ctrl_enter(), tr.hint_browser()),
        ],
        Some(RowKey::Item(id)) if crate::screens::project::open_task(p, id) => &[
            (tr.enter(), tr.hint_open()),
            (tr.space_key(), tr.hint_complete()),
        ],
        _ => &[(tr.up_down(), tr.hint_walk()), (tr.enter(), tr.hint_open())],
    };
    Some(key_hints(t, "page-hint", pairs))
}

/// `.empty`: the project with no item, and where to write for it to have one. «Notas sem
/// projeto» empty is good news, so it says so and how a note comes to land there.
fn empty(p: &ProjectScreen, t: &Theme, tr: &T) -> El {
    let title = |s: &str| {
        text(s.to_owned())
            .key("page-empty-title")
            .font(type_::TITLE)
            .color(t.text)
            .wrap()
    };
    let pilled = |sentence: String, tag: &str| {
        let at = sentence.find(tag).unwrap_or(0);
        text(sentence).pills(vec![(at..at + tag.len(), chip(t))])
    };
    let page = col().key("page-empty").mt(space::S24);
    if p.inbox() {
        return page
            .child(
                row()
                    .items_center()
                    .gap(space::S8)
                    .mb(space::S8)
                    .child(icon(&icons::CHECK, size::ICON).color(t.success))
                    .child(title(tr.inbox_clear_title()).grow(1.0).min_w(0.0)),
            )
            .child(
                text(tr.no_items_inbox())
                    .key("page-empty-body")
                    .font(type_::BODY)
                    .color(t.text_muted)
                    .wrap(),
            )
            .child(
                pilled(tr.inbox_clear_hint().to_owned(), tr.inbox_clear_tag())
                    .key("page-empty-hint")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .mt(space::S16)
                    .wrap(),
            );
    }
    // The tag as in the flow: `#água viva`, without the quotes.
    let tag = format!("#{}", p.stored_name());
    page.child(title(tr.no_items_title()).mb(space::S8)).child(
        pilled(tr.no_items_body(&tag), &tag)
            .key("page-empty-body")
            .font(type_::BODY)
            .color(t.text_muted)
            .wrap(),
    )
}

#[cfg(test)]
mod tests {
    use rune::Runtime;

    use crate::sample::{PORTAL, RELATORIOS, by_hand, page, portal};
    use crate::screens::project::ProjectScreen;
    use crate::state::{Screen, State};
    use crate::testing::{chat_state, click, el, opened, rt_sized, text_of};

    fn focused(rt: &Runtime<State>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
    }

    /// The page of `id` already read, in a window of `size`.
    fn at(
        notes: &crate::sample::Notes,
        id: ibid_core::ids::EntityId,
        size: (f32, f32),
    ) -> Runtime<State> {
        let mut p = ProjectScreen::new(Some(id), String::new());
        p.page = Some(page(notes, id));
        let s = State {
            screen: Screen::Project(Box::new(p)),
            ..chat_state(notes.chat())
        };
        rt_sized(s, size, false)
    }

    #[test]
    fn the_header_has_a_chip_per_repository_and_the_date_in_the_menu() {
        let (notes, id) = portal();
        let mut rt = at(&notes, id, crate::app::SIZE);
        assert_eq!(text_of(&rt, "page-name"), PORTAL);
        assert!(
            rt.find("page-icon-book").is_some(),
            "book: has a repository"
        );
        let repo = el(&rt, "page-repo-0");
        assert_eq!(repo.role, "button");
        assert_eq!(text_of(&rt, "page-repo-0-owner"), "cooperativa-sul/");
        assert_eq!(text_of(&rt, "page-repo-0-name"), PORTAL);
        assert_eq!(text_of(&rt, "page-refresh"), "Atualizar");
        assert_eq!(text_of(&rt, "page-empty-title"), "Nenhum item ainda");
        assert_eq!(
            el(&rt, "field").label.as_deref(),
            Some(format!("Escreva uma nota em {PORTAL}").as_str())
        );
        assert_eq!(
            el(&rt, "page-actions").label.as_deref(),
            Some("Ações do projeto")
        );
        click(&mut rt, "page-actions");
        assert_eq!(text_of(&rt, "page-menu-created"), "Criado em 18/12");
        for key in [
            "page-menu-rename",
            "page-menu-color",
            "page-menu-link",
            "page-menu-delete",
        ] {
            assert!(rt.find(key).is_some(), "{key}");
        }
        crate::testing::press(&mut rt, rune::Key::Escape, rune::Mods::default());
        assert!(rt.find("page-menu").is_none());
        click(&mut rt, "page-repo-0");
        assert_eq!(text_of(&rt, "repo-menu-foot"), "Nada muda no GitHub.");
        click(&mut rt, "repo-menu-open");
        assert_eq!(
            opened(),
            [format!("https://github.com/cooperativa-sul/{PORTAL}")],
            "opens its page in the browser, through `open_url` (here, only recorded)"
        );
        assert!(rt.find("repo-menu").is_none(), "the menu closes");
    }

    #[test]
    fn a_project_made_by_hand_offers_to_link_a_repository_and_counts_only() {
        let (notes, id) = by_hand();
        let mut rt = at(&notes, id, crate::app::SIZE);
        assert!(rt.find("page-icon-folder").is_some());
        assert_eq!(
            text_of(&rt, "page-link-repo"),
            "Vincular repositório do GitHub"
        );
        assert_eq!(el(&rt, "page-link-repo").role, "button");
        assert!(rt.find("page-repo-0").is_none());
        assert!(rt.find("page-refresh").is_none(), "nothing to read");
        assert!(rt.find("page-read").is_none());
        click(&mut rt, "page-actions");
        assert_eq!(text_of(&rt, "page-menu-created"), "Criado em 02/12");
        rt.update(|s, _| s.lang = crate::i18n::Lang::En);
        rt.frame(0.016);
        assert_eq!(text_of(&rt, "page-menu-created"), "Created on Dec 2");
    }

    #[test]
    fn the_inbox_page_has_no_actions_and_f2_does_nothing() {
        let notes = crate::sample::Notes::new();
        let mut rt = rt_sized(
            State {
                screen: Screen::Project(Box::new(ProjectScreen {
                    answered: true,
                    ..ProjectScreen::new(None, String::new())
                })),
                ..chat_state(notes.chat())
            },
            crate::app::SIZE,
            false,
        );
        assert!(rt.find("page-actions").is_none());
        crate::testing::press(&mut rt, rune::Key::Function(2), rune::Mods::default());
        assert!(
            rt.find(crate::screens::project_head::RENAME_FIELD)
                .is_none()
        );
    }

    #[test]
    fn f2_renames_with_the_name_selected_enter_checks_and_esc_cancels() {
        let (notes, id) = portal();
        notes.project("api");
        let mut rt = at(&notes, id, crate::app::SIZE);
        let (worker, inbox) = crate::worker::Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        crate::testing::press(&mut rt, rune::Key::Function(2), rune::Mods::default());
        rt.frame(0.016);
        assert_eq!(
            focused(&rt).as_deref(),
            Some(crate::screens::project_head::RENAME_FIELD)
        );
        assert_eq!(
            text_of(&rt, "page-rename-says"),
            "Muda o nome no ibid. Os repositórios continuam com o nome que têm no GitHub."
        );
        // Typing replaces the selected name.
        crate::testing::typ(&mut rt, "api");
        crate::testing::press(&mut rt, rune::Key::Enter, rune::Mods::default());
        assert_eq!(
            text_of(&rt, "page-rename-says"),
            "Já existe um projeto chamado api."
        );
        assert!(
            !inbox
                .try_iter()
                .any(|(_, j)| matches!(j, crate::worker::Job::RenameProject(..))),
            "a refused name asks nothing"
        );
        crate::testing::press(&mut rt, rune::Key::Escape, rune::Mods::default());
        assert!(
            rt.find(crate::screens::project_head::RENAME_FIELD)
                .is_none()
        );
        assert_eq!(text_of(&rt, "page-name"), PORTAL, "the name as it was");
        crate::testing::press(&mut rt, rune::Key::Function(2), rune::Mods::default());
        rt.frame(0.016);
        crate::testing::typ(&mut rt, "site da cooperativa");
        crate::testing::press(&mut rt, rune::Key::Enter, rune::Mods::default());
        let asked: Vec<_> = inbox.try_iter().map(|(_, j)| j).collect();
        assert!(
            asked.contains(&crate::worker::Job::RenameProject(
                id,
                "site da cooperativa".into()
            )),
            "{asked:?}"
        );
    }

    #[test]
    fn the_delete_dialog_starts_on_cancel_and_counts_the_items() {
        let (notes, id) = by_hand();
        let mut rt = at(&notes, id, crate::app::SIZE);
        let (worker, inbox) = crate::worker::Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        click(&mut rt, "page-actions");
        click(&mut rt, "page-menu-delete");
        rt.frame(0.016);
        assert_eq!(
            focused(&rt).as_deref(),
            Some(crate::screens::project_head::DELETE_CANCEL)
        );
        assert_eq!(
            text_of(&rt, "delete-dialog-title"),
            format!("Excluir o projeto {RELATORIOS}?")
        );
        assert!(text_of(&rt, "delete-dialog-body").starts_with("O projeto"));
        assert!(
            !text_of(&rt, "delete-dialog-body").contains("GitHub"),
            "no repository"
        );
        crate::testing::press(&mut rt, rune::Key::Escape, rune::Mods::default());
        assert!(rt.find("delete-dialog").is_none());
        click(&mut rt, "page-actions");
        click(&mut rt, "page-menu-delete");
        click(&mut rt, "delete-dialog-confirm");
        let asked: Vec<_> = inbox.try_iter().map(|(_, j)| j).collect();
        assert!(
            asked.contains(&crate::worker::Job::DeleteProject(id)),
            "{asked:?}"
        );
    }

    #[test]
    fn the_delete_dialog_says_how_many_items_stay_in_another_project() {
        let (notes, id) = by_hand();
        let mut rt = at(&notes, id, crate::app::SIZE);
        click(&mut rt, "page-actions");
        click(&mut rt, "page-menu-delete");
        rt.frame(0.016);
        assert!(
            rt.find("delete-dialog-shared").is_none(),
            "none shared: no sentence"
        );
        crate::testing::press(&mut rt, rune::Key::Escape, rune::Mods::default());
        rt.update(|s, _| {
            if let crate::state::Screen::Project(p) = &mut s.screen {
                p.page.as_mut().unwrap().shared_elsewhere = 3;
            }
        });
        click(&mut rt, "page-actions");
        click(&mut rt, "page-menu-delete");
        rt.frame(0.016);
        assert_eq!(
            text_of(&rt, "delete-dialog-shared"),
            "3 itens também estão em outro projeto e continuam lá."
        );
    }

    #[test]
    fn a_long_project_name_wraps_to_two_lines_and_stays_inside() {
        let notes = crate::sample::Notes::new();
        let long = format!("{RELATORIOS} — {RELATORIOS} — {RELATORIOS} — {RELATORIOS}");
        notes.project(&long);
        let id = crate::sample::project_id(&notes, &long);
        for size in [crate::theme::size::MIN_WINDOW, crate::app::SIZE] {
            let rt = at(&notes, id, size);
            let name = el(&rt, "page-name");
            let column = el(&rt, "page-col").rect;
            let lh = crate::theme::type_::TITLE.line_height;
            assert_eq!(name.rect[3], 2.0 * lh, "{size:?}: two lines");
            assert!(name.text_cut, "{size:?}: the rest cut");
            assert!(
                name.rect[0] >= column[0]
                    && name.rect[0] + name.rect[2] <= column[0] + column[2] + 0.5,
                "{size:?}: inside column {:?} {column:?}",
                name.rect
            );
            assert!(
                name.rect[0] + name.rect[2] <= size.0,
                "{size:?}: inside the window"
            );
        }
    }

    #[test]
    fn a_failed_read_says_so_and_try_again_asks_again() {
        let (notes, id) = by_hand();
        let mut p = ProjectScreen::new(Some(id), RELATORIOS.into());
        p.failed = true;
        let mut rt = rt_sized(
            State {
                screen: Screen::Project(Box::new(p)),
                ..chat_state(notes.chat())
            },
            crate::app::SIZE,
            false,
        );
        let (worker, inbox) = crate::worker::Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        assert_eq!(text_of(&rt, "page-name"), RELATORIOS, "the sidebar's name");
        assert_eq!(text_of(&rt, "page-error"), "Erro");
        assert_eq!(
            text_of(&rt, "page-error-why"),
            "o banco de notas não respondeu"
        );
        assert!(rt.find("page-empty").is_none());
        click(&mut rt, "page-retry");
        let asked: Vec<_> = inbox
            .try_iter()
            .map(|(_, j)| j)
            .filter(|j| {
                matches!(
                    j,
                    crate::worker::Job::Project(..) | crate::worker::Job::Inbox(_)
                )
            })
            .collect();
        assert!(
            matches!(asked[..], [crate::worker::Job::Project(asked_id, _)] if asked_id == id),
            "the page is asked again"
        );
        assert!(rt.find("page-error").is_none(), "asking again");
    }

    #[test]
    fn a_project_that_no_longer_exists_says_so() {
        let (notes, id) = by_hand();
        let mut p = ProjectScreen::new(Some(id), RELATORIOS.into());
        p.answered = true;
        let rt = rt_sized(
            State {
                screen: Screen::Project(Box::new(p)),
                ..chat_state(notes.chat())
            },
            crate::app::SIZE,
            false,
        );
        assert_eq!(text_of(&rt, "page-gone"), "Este projeto não existe mais.");
        assert!(rt.find("page-empty").is_none());
    }

    #[test]
    fn the_inbox_page_with_no_note_says_what_lands_there() {
        let notes = crate::sample::Notes::new();
        let rt = rt_sized(
            State {
                screen: Screen::Project(Box::new(ProjectScreen {
                    answered: true,
                    ..ProjectScreen::new(None, String::new())
                })),
                ..chat_state(notes.chat())
            },
            crate::app::SIZE,
            false,
        );
        assert_eq!(text_of(&rt, "page-name"), "Notas sem projeto");
        assert_eq!(
            text_of(&rt, "page-empty-body"),
            "Quando o ibid não sabe de qual projeto é uma nota, os itens dela ficam aqui até você escolher."
        );
        assert_eq!(
            text_of(&rt, "page-empty-title"),
            "Todas as notas têm projeto"
        );
        assert_eq!(
            text_of(&rt, "page-empty-hint"),
            "Para uma nota ir direto, escreva #projeto nela."
        );
    }

    #[test]
    fn deleting_goes_to_the_chat_with_8_s_to_undo_and_ctrl_z_brings_it_back() {
        use crate::testing::{CTRL, chat_of, press, settle};
        let notes = crate::sample::Notes::new();
        notes.project("api");
        notes.at("2026-12-18T14:00:00Z");
        notes.note(
            "no #api a água viva",
            Some(Ok(crate::sample::reply(
                &[crate::sample::item(
                    "fact",
                    "Água viva no relatório",
                    &["api"],
                )],
                &[],
                None,
            ))),
        );
        let api = crate::sample::project_id(&notes, "api");
        let (mut rt, _model) = crate::testing::with_model(&notes);
        rt.update(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::Project(api)));
        settle(&mut rt, "a página", |rt| rt.find("page-actions").is_some());
        click(&mut rt, "page-actions");
        click(&mut rt, "page-menu-delete");
        assert_eq!(
            text_of(&rt, "delete-dialog-body"),
            "O projeto e o item dele vão juntos para Excluídos. Lá, «Restaurar» traz o projeto e o item de volta."
        );
        click(&mut rt, "delete-dialog-confirm");
        settle(&mut rt, "o chat", |rt| {
            matches!(rt.state.screen, Screen::Chat) && rt.find("project-strip").is_some()
        });
        assert_eq!(text_of(&rt, "project-strip-what"), "Projeto api excluído.");
        assert!(!chat_of(&rt).shell.projects.iter().any(|p| p.name == "api"));
        // The strip starts where the field's column starts.
        let (strip, field) = (el(&rt, "project-strip").rect, el(&rt, "composer").rect);
        assert_eq!(strip[0], field[0], "{strip:?} {field:?}");
        press(&mut rt, rune::Key::Command('z'), CTRL);
        settle(&mut rt, "restaurado", |rt| {
            chat_of(rt).shell.projects.iter().any(|p| p.name == "api")
                && rt.find("project-strip").is_none()
        });
    }

    /// The coloured notes on the chat with an idle worker, and the id of the «api» row.
    fn sidebar_rt() -> (
        Runtime<State>,
        std::sync::mpsc::Receiver<(crate::worker::Seq, crate::worker::Job)>,
        ibid_core::ids::EntityId,
    ) {
        let notes = crate::sample::colored();
        let api = crate::sample::project_id(&notes, "api");
        let mut rt = rt_sized(chat_state(notes.chat()), crate::app::SIZE, false);
        let (worker, inbox) = crate::worker::Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        (rt, inbox, api)
    }

    const SHIFT: rune::Mods = rune::Mods {
        shift: true,
        ..rune::Mods::NONE
    };

    #[test]
    fn a_sidebar_row_opens_its_menu_by_keyboard_and_esc_returns_to_the_row() {
        use crate::screens::color::row_key;
        use rune::{Key, Mods};
        let (mut rt, _, api) = sidebar_rt();
        for (key, mods) in [(Key::Function(10), SHIFT), (Key::ContextMenu, Mods::NONE)] {
            crate::testing::tab_to(&mut rt, &row_key(api));
            crate::testing::press(&mut rt, key, mods);
            rt.frame(0.016);
            assert_eq!(focused(&rt).as_deref(), Some("row-menu-rename"));
            assert!(
                el(&rt, "row-menu-rename").focus_visible,
                "ring from the keyboard"
            );
            assert_eq!(
                el(&rt, &row_key(api)).expanded,
                Some(true),
                "the row says its menu is open"
            );
            crate::testing::press(&mut rt, Key::Down, Mods::NONE);
            assert_eq!(focused(&rt).as_deref(), Some("row-menu-color"));
            crate::testing::press(&mut rt, Key::Down, Mods::NONE);
            assert_eq!(focused(&rt).as_deref(), Some("row-menu-delete"));
            crate::testing::press(&mut rt, Key::Escape, Mods::NONE);
            rt.frame(0.016);
            assert!(rt.find("row-menu").is_none());
            assert_eq!(focused(&rt), Some(row_key(api)), "focus back on the row");
            assert!(
                matches!(rt.state.screen, Screen::Chat),
                "nothing else happened"
            );
        }
        // «Notas sem projeto» has no menu.
        crate::testing::tab_to(&mut rt, "nav-inbox");
        crate::testing::press(&mut rt, Key::Function(10), SHIFT);
        assert!(rt.find("row-menu").is_none());
    }

    #[test]
    fn a_right_click_on_a_sidebar_row_opens_its_menu_and_change_color_opens_the_popover() {
        let (mut rt, _, api) = sidebar_rt();
        let r = el(&rt, &crate::screens::color::row_key(api)).rect;
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        rt.frame(0.016);
        assert_eq!(rt.state.projects.row_menu, Some(api));
        assert!(
            !el(&rt, "row-menu-rename").focus_visible,
            "no ring after a click"
        );
        click(&mut rt, "row-menu-color");
        assert!(rt.find("row-menu").is_none(), "the menu closes");
        let open = rt.state.colors.open.clone().expect("the colour popover");
        assert_eq!(
            (open.project, open.from),
            (api, crate::screens::color::ColorFrom::Row)
        );
    }

    #[test]
    fn the_row_menu_renames_on_the_project_page() {
        use rune::{Key, Mods};
        let (mut rt, inbox, api) = sidebar_rt();
        crate::testing::tab_to(&mut rt, &crate::screens::color::row_key(api));
        crate::testing::press(&mut rt, Key::Function(10), SHIFT);
        crate::testing::press(&mut rt, Key::Enter, Mods::NONE);
        rt.frame(0.016);
        assert!(rt.find("row-menu").is_none());
        assert!(matches!(&rt.state.screen, Screen::Project(p) if p.id == Some(api)));
        assert_eq!(
            focused(&rt).as_deref(),
            Some(crate::screens::project_head::RENAME_FIELD)
        );
        crate::testing::typ(&mut rt, "api nova");
        crate::testing::press(&mut rt, Key::Enter, Mods::NONE);
        let asked: Vec<_> = inbox.try_iter().map(|(_, j)| j).collect();
        assert!(
            asked.contains(&crate::worker::Job::RenameProject(api, "api nova".into())),
            "{asked:?}"
        );
    }

    /// From another screen the row menu opens the dialog before the page has loaded: no count
    /// and no confirm until the page tells how many items leave.
    #[test]
    fn the_row_menu_dialog_waits_for_the_page_before_counting_or_confirming() {
        use rune::{Key, Mods};
        let notes = crate::sample::colored();
        let api = crate::sample::project_id(&notes, "api");
        let mut rt = rt_sized(chat_state(notes.chat()), crate::app::SIZE, false);
        let (worker, inbox) = crate::worker::Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        crate::testing::tab_to(&mut rt, &crate::screens::color::row_key(api));
        crate::testing::press(&mut rt, Key::ContextMenu, Mods::NONE);
        crate::testing::press(&mut rt, Key::Up, Mods::NONE);
        crate::testing::press(&mut rt, Key::Enter, Mods::NONE);
        rt.frame(0.016);
        let has = |rt: &Runtime<State>, key: &str| {
            rt.elements().iter().any(|e| e.key.as_deref() == Some(key))
        };
        assert!(matches!(&rt.state.screen, Screen::Project(p) if p.id == Some(api)));
        assert_eq!(
            focused(&rt).as_deref(),
            Some(crate::screens::project_head::DELETE_CANCEL)
        );
        assert_eq!(
            text_of(&rt, "delete-dialog-title"),
            "Excluir o projeto api?"
        );
        assert!(
            !has(&rt, "delete-dialog-body"),
            "no «0 itens» before the page"
        );
        click(&mut rt, "delete-dialog-confirm");
        crate::testing::press(&mut rt, Key::Enter, Mods::NONE);
        let asked: Vec<_> = inbox.try_iter().map(|(_, j)| j).collect();
        assert!(
            !asked.contains(&crate::worker::Job::DeleteProject(api)),
            "{asked:?}"
        );
        let loaded = page(&notes, api);
        rt.update(move |s, _| {
            if let Screen::Project(p) = &mut s.screen {
                p.page = Some(loaded);
            }
        });
        rt.frame(0.016);
        assert!(text_of(&rt, "delete-dialog-body").starts_with("O projeto"));
        click(&mut rt, "delete-dialog-confirm");
        let asked: Vec<_> = inbox.try_iter().map(|(_, j)| j).collect();
        assert!(
            asked.contains(&crate::worker::Job::DeleteProject(api)),
            "{asked:?}"
        );
    }

    /// The head's menus and dialog take the focus with no ring after a click, and with the ring
    /// after the keyboard (F2 too).
    #[test]
    fn the_head_shows_the_focus_ring_only_after_the_keyboard() {
        let (notes, id) = by_hand();
        let mut rt = at(&notes, id, crate::app::SIZE);
        click(&mut rt, "page-actions");
        rt.frame(0.016);
        assert_eq!(focused(&rt).as_deref(), Some("page-menu-rename"));
        assert!(
            !rt.elements().iter().any(|e| e.focus_visible),
            "no ring after a click"
        );
        click(&mut rt, "page-menu-delete");
        rt.frame(0.016);
        assert!(!rt.elements().iter().any(|e| e.focus_visible));
        crate::testing::press(&mut rt, rune::Key::Escape, rune::Mods::default());
        // The dialog gave the focus back to «⋯»: Tab away and back, as the keyboard does.
        crate::testing::press(&mut rt, rune::Key::Tab, rune::Mods::default());
        crate::testing::tab_to(&mut rt, crate::screens::project_head::ACTIONS);
        crate::testing::press(&mut rt, rune::Key::Enter, rune::Mods::default());
        rt.frame(0.016);
        assert!(
            el(&rt, "page-menu-rename").focus_visible,
            "ring from the keyboard"
        );
        crate::testing::press(&mut rt, rune::Key::Escape, rune::Mods::default());
        rt.frame(0.016);
        let actions = el(&rt, crate::screens::project_head::ACTIONS);
        assert!(
            actions.focused && actions.focus_visible,
            "back on «⋯» with the ring after the keyboard"
        );
    }
}
