//! A project's page (boards `projeto/01` and `projeto/02`, option A): the header with the name,
//! when it was created, the repositories and what is valid; the note left unorganized; the sections
//! by kind and, last, the open issues and PRs.

mod host;
pub(crate) mod row;
mod sections;
pub(crate) mod sent;
#[cfg(test)]
mod tests_page;

use ibid_core::ids::EntityId;
use ibid_core::project_page::ProjectPage;
use rune::{El, ScrollSpec, Tx, col, icon, row, text};

use super::parts::{Button, Tag, chip, error_row, key_hints, link, outside_tab, tag};
use crate::i18n::T;
use crate::icons;
use crate::screens::color;
use crate::screens::project::{ProjectScreen, RowKey, refresh, rows};
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};

pub(crate) fn view(s: &State, p: &ProjectScreen, t: &Theme, tr: &T, narrow: bool) -> El {
    let mut column = col()
        .key("page-col")
        .w_full()
        .max_w(size::CONTENT)
        .child(head(s, p, t, tr, narrow));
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
        Some(page) => page.sections.iter().all(|s| {
            s.current.is_empty()
                && s.pending.is_empty()
                && s.replaced.is_empty()
                && s.concluded.is_empty()
                && s.undone.is_empty()
        }),
        None => p.inbox() && p.answered && p.asked.is_none() && !p.failed,
    };
    if let Some(page) = &p.page {
        column = column.child(list(s, p, page, t, tr, no_items && !p.failed));
    } else if no_items && !p.failed {
        column = column.child(empty(p, t, tr));
    }
    // `.page`: 24 on the sides, the 640 column in the middle; scrolls and fades at the scroll edge.
    col()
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
        )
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
    for sec in &page.sections {
        list = list.children(sections::section(s, p, page, sec, t, tr, active.as_ref()));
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
        _ => &[(tr.up_down(), tr.hint_walk()), (tr.enter(), tr.hint_open())],
    };
    Some(key_hints(t, "page-hint", pairs))
}

/// `.pic-btn`: the project's icon as a 32 button, the 20 icon in the middle; the −6 margins keep
/// the icon where it was. Opens the colour popover; pressed while it is open.
fn color_button(s: &State, t: &Theme, tr: &T, id: EntityId, name: &str, glyph: El) -> El {
    let open = s
        .colors
        .open
        .as_ref()
        .is_some_and(|o| o.project == id && o.from == color::ColorFrom::Head);
    let b = row()
        .key(color::HEAD_BUTTON)
        .role("button")
        .label(tr.change_icon_color_of(name))
        .help(tr.change_color())
        .help_delay(TIP_DELAY)
        .expanded(open)
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, 0.0, t.focus)
        .size(size::CONTROL, size::CONTROL)
        .mx(-(size::CONTROL - size::PAGE_ICON) / 2.0)
        .radius(radius::MD)
        .center()
        .hover_fill(t.tint_hover)
        .press_fill(t.tint_pressed)
        .child(glyph)
        .on_press(move |s: &mut State| color::open(s, id, color::ColorFrom::Head));
    if open { b.fill(t.tint_pressed) } else { b }
}

/// `.tip`: the button's hint shows after 500 ms of hover.
const TIP_DELAY: f64 = 0.5;

/// `.page-head`: the icon (book with a linked repository, folder without) and the name, in up to
/// two lines; below, when it was created and each repository, which opens its page in the browser.
/// A project's icon is a button that opens its colour; «Notas sem projeto» keeps the inbox icon,
/// with no colour.
fn head(s: &State, p: &ProjectScreen, t: &Theme, tr: &T, narrow: bool) -> El {
    let inbox = p.inbox();
    let repos = p.page.as_ref().map_or(&[][..], |page| &page.repos[..]);
    let name = if inbox {
        tr.inbox().to_owned()
    } else {
        p.stored_name().to_owned()
    };
    // In the middle of the first 32 line.
    let mid = (type_::TITLE.line_height - size::PAGE_ICON) / 2.0;
    // Kind and colour come from the sidebar row, like the sidebar's own icon: no stale kind while
    // the page loads or after an unlink.
    let glyph = match p.id.filter(|_| !inbox).and_then(|id| color::row_of(s, id)) {
        Some(row) => color_button(
            s,
            t,
            tr,
            row.id,
            &name,
            super::color::glyph_of(Some(row), t, tr, size::PAGE_ICON).key(if row.from_host {
                "page-icon-book"
            } else {
                "page-icon-folder"
            }),
        ),
        // Before the sidebar lists it: a folder in the default colour, not a button.
        None if !inbox => super::color::glyph_of(None, t, tr, size::PAGE_ICON)
            .key("page-icon-folder")
            .mt(mid),
        None => icon(&icons::INBOX, size::PAGE_ICON)
            .key("page-icon-inbox")
            .color(t.text_muted)
            .mt(mid),
    };
    let title = row()
        .key("page-title")
        .items_start()
        .gap(space::S8)
        .child(glyph)
        .child(
            text(name)
                .key("page-name")
                .role("heading")
                .font(type_::TITLE)
                .color(t.text)
                .wrap_anywhere()
                .max_lines(2)
                .grow(1.0)
                .min_w(0.0),
        );
    let mut head = col()
        .key("page-head")
        .pt(space::S32)
        .pb(space::S16)
        .child(title);
    // "Notas sem projeto" has no date or repository.
    if let (Some(page), false) = (&p.page, inbox) {
        let tz = s.chat.shell.tz;
        let today = s.chat.shell.now.with_timezone(&tz).date_naive();
        let created = page.created_at.with_timezone(&tz).date_naive();
        let meta = row()
            .key("page-meta")
            .mt(space::S4)
            .flex_wrap()
            .items_center()
            .gap(space::S16)
            .child(
                text(tr.created_on(created, today))
                    .key("page-created")
                    .font(type_::SMALL)
                    .color(t.text_muted),
            )
            .children(repos.iter().enumerate().map(|(i, (repo, _))| {
                // Only the stored owner and name; opening the page writes nothing to GitHub.
                let url = format!("https://github.com/{}/{}", repo.owner(), repo.name());
                link(t, &format!("page-repo-{i}"), repo.to_string(), false).on_press(
                    move |s: &mut State| {
                        (s.open_url)(&url);
                    },
                )
            }));
        // Link: without a repository, «Ligar a um repositório do GitHub»; with one, «Ligar outro».
        let to_link = p.id.map(|project| {
            let name = p.stored_name().to_owned();
            let (key, label) = if repos.is_empty() {
                ("page-link-repo", tr.link_a_repo())
            } else {
                ("page-link-another", tr.link_another())
            };
            link(t, key, label.into(), false).on_press(move |s: &mut State, tx: &mut Tx| {
                let purpose = crate::screens::new_project::Purpose::Link {
                    project,
                    name: name.clone(),
                };
                crate::screens::new_project::open(s, tx, purpose);
            })
        });
        // In the narrow window, only the second line (and the link to link).
        if !narrow {
            head = head.child(meta.children(to_link));
        } else if let Some(l) = to_link {
            head = head.child(row().mt(space::S4).child(l));
        }
        head = head.child(standing(s, page, t, tr));
    }
    head
}

/// The header's second line: how many items the sections list, the open issues and PRs (leads to
/// the section) and when they were read.
fn standing(s: &State, page: &ProjectPage, t: &Theme, tr: &T) -> El {
    // What the sections list (what is valid and what waits): the sum of their numbers.
    let listed: usize = page.sections.iter().map(|s| s.listed().len()).sum();
    let issues = page
        .host_items
        .iter()
        .filter(|h| h.item.kind == ibid_core::host::HostItemKind::Issue)
        .count();
    let prs = page.host_items.len() - issues;
    let mut line = row()
        .key("page-standing")
        .mt(space::S4)
        .flex_wrap()
        .items_center()
        .gap(space::S16)
        .child(
            text(tr.items_n(listed))
                .key("page-items")
                .font(type_::SMALL)
                .color(t.text_muted),
        );
    if !page.repos.is_empty() {
        if issues + prs > 0 {
            line = line.child(
                link(t, "page-open-on-host", tr.open_on_host(issues, prs), false)
                    .on_press(|_: &mut State, tx: &mut Tx| tx.scroll_into_view("section-host")),
            );
        }
        let r = host::Reading::of(s, page);
        let said = if r.busy {
            tr.reading_host().to_owned()
        } else {
            r.said(s, tr)
        };
        line = line.child(
            text(said)
                .key("page-read")
                .font(type_::SMALL)
                .color(t.text_muted),
        );
    }
    line
}

/// `.empty`: the project with no item, and where to write for it to have one.
fn empty(p: &ProjectScreen, t: &Theme, tr: &T) -> El {
    let body = if p.inbox() {
        text(tr.no_items_inbox())
    } else {
        // The tag as in the flow: `#água viva`, without the quotes.
        let tag = format!("#{}", p.stored_name());
        let sentence = tr.no_items_body(&tag);
        let at = sentence.find(&tag).unwrap_or(0);
        text(sentence).pills(vec![(at..at + tag.len(), chip(t))])
    };
    col()
        .key("page-empty")
        .mt(space::S24)
        .child(
            text(tr.no_items_title())
                .key("page-empty-title")
                .font(type_::TITLE)
                .color(t.text)
                .mb(space::S8)
                .wrap(),
        )
        .child(
            body.key("page-empty-body")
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
    fn the_header_says_when_it_was_created_and_links_each_repository() {
        let (notes, id) = portal();
        let mut rt = at(&notes, id, crate::app::SIZE);
        assert_eq!(text_of(&rt, "page-name"), PORTAL);
        assert!(
            rt.find("page-icon-book").is_some(),
            "book: has a repository"
        );
        assert_eq!(text_of(&rt, "page-created"), "Criado em 18/12");
        let repo = el(&rt, "page-repo-0");
        assert_eq!(repo.role, "link");
        assert_eq!(
            text_of(&rt, "page-repo-0"),
            format!("cooperativa-sul/{PORTAL}")
        );
        assert_eq!(text_of(&rt, "page-empty-title"), "Nenhum item ainda");
        assert_eq!(
            text_of(&rt, "page-empty-body"),
            format!(
                "Escreva uma nota aqui embaixo, ou no chat com #{PORTAL}. O ibid organiza o que ela diz e guarda aqui."
            )
        );
        assert_eq!(
            el(&rt, "field").label.as_deref(),
            Some(format!("Escreva uma nota em {PORTAL}").as_str())
        );
        click(&mut rt, "page-repo-0");
        assert_eq!(
            opened(),
            [format!("https://github.com/cooperativa-sul/{PORTAL}")],
            "opens its page in the browser, through `open_url` (here, only recorded)"
        );
    }

    #[test]
    fn a_project_made_by_hand_has_a_folder_and_no_repository() {
        let (notes, id) = by_hand();
        let rt = at(&notes, id, crate::app::SIZE);
        assert!(rt.find("page-icon-folder").is_some());
        assert_eq!(text_of(&rt, "page-created"), "Criado em 02/12");
        assert!(rt.find("page-repo-0").is_none());
        let en = {
            let mut rt = at(&notes, id, crate::app::SIZE);
            rt.update(|s, _| s.lang = crate::i18n::Lang::En);
            rt.frame(0.016);
            text_of(&rt, "page-created")
        };
        assert_eq!(en, "Created on Dec 2");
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
                    crate::worker::Job::Project(_) | crate::worker::Job::Inbox
                )
            })
            .collect();
        assert_eq!(asked, [crate::worker::Job::Project(id)]);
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
            "As notas que o ibid não soube em que projeto guardar aparecem aqui."
        );
    }
}
