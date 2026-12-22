//! `.page-head`, option A of board `projeto/cabecalho`: the icon (it opens the colour), the name
//! (20 px, wraps) and «⋯» at the end of its row; each linked repository as a chip that opens its
//! menu, or, without one, the bordered «Vincular repositório do GitHub»; one status line with the
//! count, what is open on GitHub, when it was read and the refresh button. «Notas sem projeto»
//! has only the count. While renaming, the name is a field of the same size with a note under it.

use ibid_core::host::RepoRef;
use ibid_core::project_page::ProjectPage;
use ibid_core::usecases::PageOrder;
use rune::{Align, El, Side, Tx, col, icon, row, text, text_input};

use super::host;
use crate::i18n::T;
use crate::icons;
use crate::screens::color;
use crate::screens::project::ProjectScreen;
use crate::screens::project_head::{self as ph, ACTIONS, DELETE_CANCEL, RENAME_FIELD};
use crate::state::{Screen, State};
use crate::theme::{Theme, radius, shadow, size, space, type_};
use crate::view::parts::{
    Button, FieldLook, Kind, Size, field_box, github_chip, icon_button, kbd, key_hints, link,
    repo_chip, scrim, seg_option, segmented, strong,
};

pub(super) fn view(s: &State, p: &ProjectScreen, t: &Theme, tr: &T) -> El {
    let inbox = p.inbox();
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
        Some(row) => crate::view::button::project_color(
            s,
            t,
            tr,
            row.id,
            &name,
            crate::view::color::glyph_of(Some(row), t, tr, size::PAGE_ICON).key(if row.from_host {
                "page-icon-book"
            } else {
                "page-icon-folder"
            }),
        ),
        // Before the sidebar lists it: a folder in the default colour, not a button.
        None if !inbox => crate::view::color::glyph_of(None, t, tr, size::PAGE_ICON)
            .key("page-icon-folder")
            .mt(mid),
        None => icon(&icons::INBOX, size::PAGE_ICON)
            .key("page-icon-inbox")
            .color(t.text_muted)
            .mt(mid),
    };
    let title: El = match &p.head.renaming {
        Some(r) => rename_field(p, r, t, tr),
        None => text(name)
            .key("page-name")
            .role("heading")
            .font(type_::TITLE)
            .color(t.text)
            .wrap_anywhere()
            .max_lines(2)
            .grow(1.0)
            .min_w(0.0),
    };
    let actions = (!inbox && p.id.is_some()).then(|| {
        icon_button(t, ACTIONS, &icons::MORE, tr.project_actions())
            .expanded(p.head.menu)
            .mt((type_::TITLE.line_height - size::CONTROL_SM) / 2.0)
            .on_press(ph::open_menu)
    });
    let mut head = col().key("page-head").pt(space::S32).pb(space::S8).child(
        row()
            .key("page-title")
            .items_start()
            .gap(space::S8)
            .child(glyph)
            .child(title)
            .children(actions),
    );
    let Some(page) = &p.page else {
        return head;
    };
    if !inbox {
        head = head.child(repos(p, page, t, tr));
    }
    head.child(status(s, page, inbox, t, tr))
}

/// The name as a field of the title's size, with the name selected.
fn rename_field(p: &ProjectScreen, r: &ph::Renaming, t: &Theme, tr: &T) -> El {
    let field = text_input(&r.field, type_::TITLE)
        .key(RENAME_FIELD)
        .label(tr.project_name())
        .color(t.text)
        .w_full()
        .disabled(r.asked)
        .on_edit_opt(|s: &mut State| match &mut s.screen {
            Screen::Project(p) => p.head.renaming.as_mut().map(|r| &mut r.field),
            _ => None,
        })
        .on_input_change(|s: &mut State, _: &mut Tx| {
            if let Screen::Project(p) = &mut s.screen {
                ph::edited(p);
            }
        });
    let _ = p;
    field_box(
        t,
        "page-rename-box",
        FieldLook {
            focused: r.field.focused,
            error: r.problem.is_some() || r.failed,
            ..FieldLook::default()
        },
        field,
    )
    .grow(1.0)
    .min_w(0.0)
}

/// The floating note under the field: what renaming changes (or why it cannot), and the keys.
fn rename_note(p: &ProjectScreen, r: &ph::Renaming, t: &Theme, tr: &T) -> El {
    let manual = p.page.as_ref().is_some_and(|page| page.repos.is_empty());
    let (said, color) = match (&r.problem, r.failed) {
        (Some(e), _) => (tr.rename_problem(e, r.field.text.trim()), t.danger_text),
        (None, true) => (tr.create_no_answer().to_owned(), t.danger_text),
        (None, false) if manual => (tr.rename_note_manual().to_owned(), t.text),
        (None, false) => (tr.rename_note().to_owned(), t.text),
    };
    col()
        .key("page-rename-note")
        .role("status")
        .w(size::POPUP + space::S64)
        .max_w_frac(1.0)
        .anchored("page-rename-box", Side::Bottom, Align::Start, space::S4)
        .fill(t.surface)
        .radius(radius::LG)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::Y, shadow::BLUR, t.shadow)
        .child(
            text(said)
                .key("page-rename-says")
                .font(type_::SMALL)
                .color(color)
                .px(space::S16)
                .py(space::S8)
                .wrap(),
        )
        .child(
            row()
                .border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider)
                .px(space::S16)
                .py(space::S8)
                .child(key_hints(
                    t,
                    "page-rename-keys",
                    &[(tr.enter(), tr.hint_save()), (tr.esc(), tr.hint_cancel())],
                )),
        )
}

/// A menu row (`.popup .opt`): the icon, the label and, if it has one, its key.
fn opt(t: &Theme, key: &str, ic: &'static rune::Icon, label: &str, cap: Option<&str>) -> El {
    row()
        .key(key)
        .role("menuitem")
        .label(label.to_owned())
        .h(size::ROW)
        .px(space::S8)
        .radius(radius::MD)
        .gap(space::S8)
        .items_center()
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, 0.0, t.focus)
        .hover_fill(t.tint_hover)
        .press_fill(t.tint_pressed)
        .child(icon(ic, size::ICON).color(t.text_muted))
        .child(
            text(label.to_owned())
                .font(type_::SMALL)
                .color(t.text)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .children(cap.map(|c| kbd(t, c)))
}

fn separator(t: &Theme) -> El {
    col().h(size::STROKE).w_full().my(space::S4).fill(t.divider)
}

/// The menu's foot: information, not an action.
fn foot(t: &Theme, key: &str, said: String) -> El {
    text(said)
        .key(key)
        .font(type_::HINT)
        .color(t.text_muted)
        .px(space::S8)
        .py(space::S4)
        .wrap()
}

fn popup(t: &Theme, key: &str, label: &str, anchor: &str, align: Align, list: El) -> El {
    popup_closing(t, (key, label), anchor, align, ph::close_menus, list)
}

/// `popup`, closed by `close` (Esc or a click outside).
fn popup_closing(
    t: &Theme,
    (key, label): (&str, &str),
    anchor: &str,
    align: Align,
    close: fn(&mut State),
    list: El,
) -> El {
    col()
        .key(key)
        .role("menu")
        .label(label.to_owned())
        .w(size::POPUP - space::S64)
        .anchored(anchor.to_owned(), Side::Bottom, align, space::S4)
        .modal_tx(true, move |s: &mut State, _: &mut Tx| close(s))
        .focus_return(anchor.to_owned())
        .padding(space::S4)
        .fill(t.surface)
        .radius(radius::LG)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::Y, shadow::BLUR, t.shadow)
        .child(list)
}

/// «⋯»: Renomear, Trocar a cor, Vincular repositório, then Excluir projeto…; «Criado em» at the foot.
fn menu(s: &State, p: &ProjectScreen, t: &Theme, tr: &T) -> Option<El> {
    let id = p.id?;
    let name = p.stored_name().to_owned();
    let tz = s.chat.shell.tz;
    let today = s.chat.shell.now.with_timezone(&tz).date_naive();
    let created = p
        .page
        .as_ref()
        .map(|page| tr.created_on(page.created_at.with_timezone(&tz).date_naive(), today));
    let list = col()
        .key("page-menu-list")
        .focus_group()
        .child(
            opt(
                t,
                "page-menu-rename",
                &icons::PENCIL,
                tr.rename(),
                Some(tr.f2()),
            )
            .autofocus()
            .on_press(|s: &mut State, tx: &mut Tx| ph::start_rename(s, tx)),
        )
        .child(
            opt(
                t,
                "page-menu-color",
                &icons::SWATCH,
                tr.change_color(),
                None,
            )
            .on_press(move |s: &mut State| {
                ph::close_menus(s);
                color::open(s, id, color::ColorFrom::Head);
            }),
        )
        .child(
            opt(
                t,
                "page-menu-link",
                &icons::GITHUB,
                tr.link_repository(),
                None,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                ph::close_menus(s);
                link_dialog(s, tx, id, name.clone());
            }),
        )
        .child(separator(t))
        .child(
            opt(
                t,
                "page-menu-delete",
                &icons::BIN,
                tr.delete_project_menu(),
                None,
            )
            .on_press(|s: &mut State, tx: &mut Tx| ph::open_delete(s, tx)),
        )
        .children(created.map(|c| {
            col()
                .child(separator(t))
                .child(foot(t, "page-menu-created", c))
        }));
    Some(popup(
        t,
        "page-menu",
        tr.project_actions(),
        ACTIONS,
        Align::End,
        list,
    ))
}

/// A sidebar row's menu, under the row: the head's Renomear, Trocar a cor and Excluir projeto…,
/// with the same look and words. Rename and delete act on the project's page.
pub(crate) fn row_menu(s: &State, t: &Theme, tr: &T) -> Option<El> {
    let id = ph::row_menu(s)?;
    color::row_of(s, id)?;
    let list = col()
        .key("row-menu-list")
        .focus_group()
        .child(
            opt(
                t,
                ph::ROW_MENU_FIRST,
                &icons::PENCIL,
                tr.rename(),
                Some(tr.f2()),
            )
            .autofocus()
            .on_press(move |s: &mut State, tx: &mut Tx| ph::row_rename(s, tx, id)),
        )
        .child(
            opt(t, "row-menu-color", &icons::SWATCH, tr.change_color(), None).on_press(
                move |s: &mut State| {
                    ph::close_row_menu(s);
                    color::open(s, id, color::ColorFrom::Row);
                },
            ),
        )
        .child(separator(t))
        .child(
            opt(
                t,
                "row-menu-delete",
                &icons::BIN,
                tr.delete_project_menu(),
                None,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| ph::row_delete(s, tx, id)),
        );
    Some(popup_closing(
        t,
        ("row-menu", tr.project_actions()),
        &color::row_key(id),
        Align::Start,
        ph::close_row_menu,
        list,
    ))
}

fn link_dialog(s: &mut State, tx: &mut Tx, project: ibid_core::ids::EntityId, name: String) {
    let purpose = crate::screens::new_project::Purpose::Link { project, name };
    crate::screens::new_project::open(s, tx, purpose);
}

fn repo_key(i: usize) -> String {
    format!("page-repo-{i}")
}

fn repo_url(repo: &RepoRef) -> String {
    // Only the stored owner and name; opening the page writes nothing to GitHub.
    format!("https://github.com/{}/{}", repo.owner(), repo.name())
}

/// The key of the repositories' button when there is more than one.
const ALL_REPOS: &str = "page-repos-all";

/// The linked repository as a chip, or, with more than one, a single «2 repositórios» that lists
/// them, so the head keeps its height; without any, the bordered button that links one.
fn repos(p: &ProjectScreen, page: &ProjectPage, t: &Theme, tr: &T) -> El {
    let Some(project) = p.id else {
        return col();
    };
    if page.repos.is_empty() {
        let name = p.stored_name().to_owned();
        return row().key("page-repos").mt(space::S8).child(
            Button::new("page-link-repo", tr.link_a_repo())
                .icon(&icons::GITHUB)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    link_dialog(s, tx, project, name.clone())
                })
                .el(t),
        );
    }
    let open = p.head.repo_list || p.head.repo_menu.is_some();
    let chip = match page.repos.as_slice() {
        [(repo, _)] => repo_chip(
            t,
            &repo_key(0),
            repo.owner(),
            repo.name(),
            format!("{}: {repo}", tr.repo_actions()),
            open,
        )
        .on_press(|s: &mut State, tx: &mut Tx| ph::open_repo_menu(s, tx, 0)),
        many => {
            let says = tr.repos_n(many.len());
            let words = text(says.clone()).font(type_::SMALL).color(t.text);
            github_chip(t, ALL_REPOS, says, open, vec![words])
                .on_press(|s: &mut State, tx: &mut Tx| ph::open_repo_list(s, tx))
        }
    };
    row().key("page-repos").mt(space::S8).child(chip)
}

/// The list «2 repositórios» opens: each one leads to its own menu, in the same place.
fn repo_list(page: &ProjectPage, t: &Theme, tr: &T) -> El {
    let rows = page.repos.iter().enumerate().map(|(i, (repo, _))| {
        opt(
            t,
            &format!("repo-list-{i}"),
            &icons::GITHUB,
            &repo.to_string(),
            None,
        )
        .on_press(move |s: &mut State, tx: &mut Tx| ph::open_repo_menu(s, tx, i))
    });
    popup(
        t,
        "repo-list",
        &tr.repos_n(page.repos.len()),
        ALL_REPOS,
        Align::Start,
        col().key("repo-list-rows").focus_group().children(rows),
    )
    // Wide enough for `owner/name`, as the chip of a single repository shows it.
    .w(size::REPO_LIST)
}

/// The open menu of the head («⋯» or a repository's), mounted over the window so the rows under
/// it never draw on top of it.
pub(crate) fn menus(s: &State, p: &ProjectScreen, t: &Theme, tr: &T) -> Option<El> {
    if let Some(r) = &p.head.renaming {
        return Some(rename_note(p, r, t, tr));
    }
    if p.head.menu {
        return menu(s, p, t, tr);
    }
    let page = p.page.as_ref()?;
    if p.head.repo_list {
        return Some(repo_list(page, t, tr));
    }
    let i = p.head.repo_menu?;
    let (repo, _) = page.repos.get(i)?;
    let anchor = if page.repos.len() > 1 {
        ALL_REPOS.to_owned()
    } else {
        repo_key(i)
    };
    Some(repo_menu(s, repo, &anchor, t, tr))
}

/// A repository's menu: open it on GitHub, copy its link, unlink it from this project.
fn repo_menu(s: &State, repo: &RepoRef, anchor: &str, t: &Theme, tr: &T) -> El {
    let url = repo_url(repo);
    let copied = s.copied.as_ref().filter(|c| c.key == "repo-menu-copy");
    let shown = match copied.map(|c| c.ok) {
        Some(true) => tr.copied(),
        Some(false) => tr.not_copied(),
        None => tr.issue_menu_copy(),
    };
    let (open_url, copy_url, gone) = (url.clone(), url, repo.clone());
    let list = col()
        .key("repo-menu-list")
        .focus_group()
        .child(
            opt(
                t,
                "repo-menu-open",
                &icons::OUT,
                tr.issue_menu_open(),
                Some(tr.ctrl_enter()),
            )
            .on_press(move |s: &mut State| {
                (s.open_url)(&open_url);
                ph::close_menus(s);
            }),
        )
        .child(
            opt(t, "repo-menu-copy", &icons::COPY, shown, None).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    crate::clip::copy(s, tx, "repo-menu-copy", &copy_url)
                },
            ),
        )
        .child(separator(t))
        .child(
            opt(
                t,
                "repo-menu-unlink",
                &icons::UNLINK,
                tr.unlink_here(),
                None,
            )
            .on_press(move |s: &mut State| ph::unlink(s, gone.clone())),
        )
        .child(separator(t))
        .child(foot(
            t,
            "repo-menu-foot",
            tr.nothing_changes_on_github().to_owned(),
        ));
    popup(
        t,
        "repo-menu",
        tr.repo_actions(),
        anchor,
        Align::Start,
        list,
    )
}

/// The count, what is open on GitHub, when it was read and the refresh button; without a
/// repository, only the count.
fn status(s: &State, page: &ProjectPage, inbox: bool, t: &Theme, tr: &T) -> El {
    let listed = page.listed_n();
    let (issues, prs) = (page.open_issues, page.open_prs);
    let dot = |i: usize| {
        text(tr.meta_sep().trim().to_owned())
            .key(format!("page-standing-dot-{i}"))
            .font(type_::SMALL)
            .color(t.text_muted)
    };
    let mut line = row()
        .key("page-standing")
        .mt(space::S8)
        .flex_wrap()
        .items_center()
        .gap(space::S8)
        .child(
            text(tr.items_n(listed))
                .key("page-items")
                .font(type_::SMALL)
                .color(t.text_muted),
        );
    let order = order_seg(s, t, tr);
    if inbox || page.repos.is_empty() {
        return line.child(order);
    }
    if issues + prs > 0 {
        line = line.child(dot(0)).child(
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
    line.child(dot(1))
        .child(
            text(said)
                .key("page-read")
                .font(type_::SMALL)
                .color(t.text_muted),
        )
        .child(
            Button::new("page-refresh", tr.refresh())
                .kind(Kind::Plain)
                .icon(&icons::REFRESH)
                .disabled(r.busy)
                .on_press(host::read)
                .el(t),
        )
        .child(order)
}

fn order_key(o: PageOrder) -> &'static str {
    match o {
        PageOrder::ByKind => "page-order-kind",
        PageOrder::ByDate => "page-order-date",
    }
}

/// «Por tipo» | «Por data», at the end of the status line: the same `.seg` as Configurações ›
/// Aparência, in the height of a small control.
fn order_seg(s: &State, t: &Theme, tr: &T) -> El {
    let now = match &s.screen {
        Screen::Project(p) => p.order,
        _ => PageOrder::ByKind,
    };
    let opts = [PageOrder::ByKind, PageOrder::ByDate].map(|o| {
        let label = match o {
            PageOrder::ByKind => tr.by_kind(),
            PageOrder::ByDate => tr.by_date(),
        };
        seg_option(t, order_key(o), label, o == now)
            .on_press(move |s: &mut State| crate::screens::project::choose_order(s, o))
    });
    row().grow(1.0).justify_end().child(
        segmented(
            t,
            "page-order",
            tr.page_order(),
            order_key(now),
            size::CONTROL,
            opts.into(),
        )
        .w(size::ORDER_SEG),
    )
}

/// «Excluir projeto»: the dialog over the window, with the focus on «Cancelar»; only its red button
/// excludes.
pub(crate) fn dialog(p: &ProjectScreen, d: &ph::Deleting, t: &Theme, tr: &T) -> El {
    let page = p.page.as_ref();
    // An item that also belongs to another project stays there: it does not go with this one.
    let items: usize = page.map_or(0, |page| page.only_here);
    let github = page.is_some_and(|page| !page.repos.is_empty());
    let title = tr.delete_project_title(p.stored_name());
    let mut panel = col()
        .key("delete-dialog")
        .role("alertdialog")
        .label(title.clone())
        .labelled_by("delete-dialog-title")
        .modal_tx(false, |s: &mut State, _: &mut Tx| ph::close_delete(s))
        .focus_return(ACTIONS)
        .w(size::PANEL)
        .max_w_frac(1.0)
        .padding(space::S24)
        .fill(t.surface)
        .radius(radius::LG)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::STRONG_Y, shadow::STRONG_BLUR, t.shadow_strong)
        .child(
            text(title)
                .key("delete-dialog-title")
                .font(strong(type_::BODY))
                .color(t.text)
                .wrap_anywhere()
                .mb(space::S8),
        );
    // Opened from the sidebar on another screen, the page (and so the count) may still be on its
    // way: no sentence and no confirm until it is here.
    if page.is_some() {
        panel = panel.described_by("delete-dialog-body").child(
            text(tr.delete_project_body(items, github))
                .key("delete-dialog-body")
                .font(type_::SMALL)
                .color(t.text_muted)
                .wrap(),
        );
    }
    let shared = page.map_or(0, |page| page.shared_elsewhere);
    if shared > 0 {
        panel = panel.child(
            text(tr.delete_project_shared(shared))
                .key("delete-dialog-shared")
                .font(type_::SMALL)
                .color(t.text_muted)
                .mt(space::S8)
                .wrap(),
        );
    }
    if d.failed {
        panel = panel.child(
            text(format!("{}: {}", tr.not_done(), tr.create_no_answer()))
                .key("delete-dialog-error")
                .font(type_::SMALL)
                .color(t.danger_text)
                .mt(space::S8)
                .wrap(),
        );
    }
    panel = panel.child(
        row()
            .mt(space::S24)
            .justify_end()
            .gap(space::S8)
            .child(
                Button::new(DELETE_CANCEL, tr.cancel())
                    .size(Size::Md)
                    .disabled(d.asked)
                    .on_press(ph::close_delete)
                    .el(t)
                    .autofocus(),
            )
            .child(
                Button::new("delete-dialog-confirm", tr.delete_project())
                    .kind(Kind::Danger)
                    .size(Size::Md)
                    .loading(d.asked || page.is_none())
                    .on_press(ph::confirm_delete)
                    .el(t),
            ),
    );
    scrim(t, "delete-scrim", None, panel)
}

/// The 8 s after excluding a project, over the field (in the chat, where the window went): what
/// happened, «Desfazer» (`Ctrl Z`) and that it goes away. It starts where the field starts.
pub(crate) fn strip(s: &State, t: &Theme, tr: &T) -> Option<El> {
    let g = crate::screens::project_acts::strip(s)?;
    Some(crate::view::complete::undo_strip(
        t,
        tr,
        "project-strip",
        tr.project_deleted(&g.name),
        Button::new(crate::screens::project_acts::STRIP_UNDO, tr.undo())
            .loading(g.undoing)
            .on_press(crate::screens::project_acts::undo_strip),
    ))
}
