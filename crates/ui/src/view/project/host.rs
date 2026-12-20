//! «Issues e PRs abertos»: the last section, only with a repository linked. The list read last
//! stays on screen while it reads again or when the read did not work; what the page says about the
//! read comes from the last read of each repository and from the wall clock.

use chrono::{DateTime, Utc};
use ibid_core::host::{HostItem, HostItemKind, HostState, RepoRef};
use ibid_core::ports::HostError;
use ibid_core::project_page::{PageGroup, ProjectPage};
use rune::{El, Tx, col, icon, row, text};

use super::sections::{aside, focusable, head, with_page};
use crate::health::{HostHealth, retry_helps};
use crate::i18n::{T, kind_name};
use crate::icons;
use crate::screens::project::{ProjectScreen, RowKey};
use crate::state::State;
use crate::theme::{Theme, size, space, type_};
use crate::view::parts::{
    Button, command_copies, icon_button_with, link, outside_tab, spinner, with_commands,
};

/// What the page knows about the read of its repositories.
pub(super) struct Reading<'a> {
    /// A read requested or in progress.
    pub busy: bool,
    /// The oldest read among the repositories already read.
    pub oldest: Option<DateTime<Utc>>,
    /// The repositories never read.
    pub never: Vec<&'a RepoRef>,
    /// The page's repositories that did not work on the last read, with the reason.
    pub failed: Vec<(RepoRef, HostError)>,
}

impl<'a> Reading<'a> {
    pub fn of(s: &State, page: &'a ProjectPage) -> Self {
        let sh = &s.chat.shell;
        let failed = match &sh.host {
            HostHealth::Failed { failed, .. } => failed
                .iter()
                .filter(|(r, _)| page.repos.iter().any(|(mine, _)| mine == r))
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        Self {
            busy: sh.host_asked || sh.host == HostHealth::Reading,
            oldest: page.repos.iter().filter_map(|(_, at)| *at).min(),
            never: page
                .repos
                .iter()
                .filter(|(_, at)| at.is_none())
                .map(|(r, _)| r)
                .collect(),
            failed,
        }
    }

    /// «lidos há 12 min», from the wall clock; never read, «ainda não lidos».
    pub fn said(&self, s: &State, tr: &T) -> String {
        let sh = &s.chat.shell;
        match self.oldest {
            Some(at) => {
                let today = sh.wall.with_timezone(&sh.tz).date_naive();
                let on = tr.date(at.with_timezone(&sh.tz).date_naive(), today);
                tr.items_read((sh.wall - at).num_minutes().max(0), &on)
            }
            None => tr.not_read_yet().into(),
        }
    }
}

/// The refresh and «Tentar de novo»: one read, if none is in progress.
pub(super) fn read(s: &mut State) {
    if let (true, Some(w)) = (s.screen.live(), &s.worker) {
        crate::events::read_host(&mut s.chat, w);
    }
}

/// A row with the warning icon and what to say.
fn warn(t: &Theme, key: &str, says: El) -> El {
    row()
        .key(key)
        .items_start()
        .gap(space::S8)
        .py(space::S4)
        .child(
            icon(&icons::WARN, size::ICON)
                .color(t.warn_text)
                .mt(space::S4)
                .key(format!("{key}-icon")),
        )
        .child(says.grow(1.0).min_w(0.0))
}

/// The whole section; none without a linked repository.
pub(super) fn section(
    s: &State,
    p: &ProjectScreen,
    page: &ProjectPage,
    t: &Theme,
    tr: &T,
    active: Option<&RowKey>,
) -> Option<El> {
    if page.repos.is_empty() {
        return None;
    }
    let r = Reading::of(s, page);
    let sh = &s.chat.shell;
    let copied = s.copied.as_ref();
    let no_gh = sh.host == HostHealth::NoGh;
    let no_account = crate::view::settings::github::no_account(&sh.host) && !r.failed.is_empty();
    let read_once = r.oldest.is_some();
    // The end of the title: what the read says and the read button.
    let mut end: Vec<El> = Vec::new();
    if r.busy {
        end.push(
            text(tr.reading_host())
                .key("host-said")
                .font(type_::SMALL)
                .color(t.text_muted),
        );
    } else if r.failed.is_empty() {
        end.push(
            text(r.said(s, tr))
                .key("host-said")
                .font(type_::SMALL)
                .color(t.text_muted),
        );
    }
    let retry = !r.failed.is_empty() && r.failed.iter().any(|(_, e)| retry_helps(e))
        || sh.host == HostHealth::NotRead;
    // Without gh or without an account, reading again changes nothing: the way is through
    // settings.
    if !no_gh && !no_account {
        // «Tentar de novo» after a failure that retrying can cure; otherwise the refresh icon,
        // which turns into the ring while it reads.
        let button = if retry && !r.busy {
            Button::new("host-read", tr.try_again())
                .on_press(read)
                .el(t)
        } else {
            let glyph = if r.busy {
                spinner(t, "host-read-spin")
            } else {
                icon(&icons::REFRESH, size::ICON).color(t.text_muted)
            };
            icon_button_with(t, "host-read", glyph, tr.refresh())
                .help(tr.refresh())
                .busy(r.busy)
                .on_press(read)
        };
        end.push(aside(button));
    }
    // Before any read, no number: «0» would say there is none open.
    let count = read_once.then_some(page.open_n());
    let mut group = col().key("section-host").mt(space::S24).child(head(
        t,
        p,
        PageGroup::Host,
        (tr.host_title(), count, count.map(|n| n.to_string())),
        end,
    ));
    // Closed: only the head, with «Atualizar» at its end.
    if p.collapsed.contains(&PageGroup::Host) {
        return Some(group);
    }
    let body = |key: &str, says: String| {
        text(says)
            .key(key.to_owned())
            .font(type_::SMALL)
            .color(t.text_muted)
            .py(space::S4)
            .wrap()
    };
    let to_settings = |says: &str, to: &'static str| {
        aside(link(t, "host-settings", says.to_owned(), false).on_press(
            move |s: &mut State, tx: &mut Tx| {
                crate::nav::settings_at(s, tx, crate::screens::settings::Section::GitHub, to)
            },
        ))
    };
    if no_gh {
        group = group.child(warn(
            t,
            "host-warn",
            to_settings(tr.host_no_gh_link(), "github-look-again"),
        ));
    } else if no_account {
        group = group.child(warn(
            t,
            "host-warn",
            to_settings(tr.host_no_account_link(), "gh-login-copy"),
        ));
    } else if !r.failed.is_empty() {
        let mut says = tr.host_sentences(&r.failed);
        if let Some(at) = r.oldest {
            let today = sh.wall.with_timezone(&sh.tz).date_naive();
            let when = tr.read_when(at.with_timezone(&sh.tz).naive_local(), today);
            says = format!("{says} {}", tr.list_is_from(&when));
        }
        let copies = command_copies(t, tr, copied, "host-cmd", &says);
        group = group.child(warn(
            t,
            "host-warn",
            col()
                .gap(space::S4)
                .child(
                    with_commands(&says)
                        .key("host-why")
                        .font(type_::SMALL)
                        .color(t.text)
                        .wrap(),
                )
                .children(copies.into_iter().map(aside)),
        ));
    } else if sh.host == HostHealth::NotRead {
        group = group.child(warn(
            t,
            "host-warn",
            text(tr.host_broke())
                .key("host-why")
                .font(type_::SMALL)
                .color(t.text)
                .wrap(),
        ));
    }
    if !read_once {
        if r.busy {
            group = group.child(body("host-body", tr.reading_host_body().into()));
        } else if r.failed.is_empty() && !no_gh && !no_account {
            let names: Vec<String> = r.never.iter().map(|r| r.to_string()).collect();
            group = group.child(body(
                "host-body",
                tr.not_read_yet_of(&names.join(tr.list_sep())),
            ));
        }
        return Some(group);
    }
    // Read once and a new repository not yet: the list is from the others, and the page says
    // so.
    if !r.never.is_empty() && !r.busy && r.failed.is_empty() {
        let names: Vec<String> = r.never.iter().map(|r| r.to_string()).collect();
        group = group.child(body(
            "host-body",
            tr.not_read_yet_of(&names.join(tr.list_sep())),
        ));
    }
    let many = page.repos.len() > 1;
    let shown = p.visible_host().min(page.open_n());
    for h in page.host_items.iter().take(shown) {
        let at = RowKey::Host(h.item.at.clone());
        let off = active != Some(&at);
        group = group.child(outside_tab(off, || {
            let line = host_row(t, tr, p, &h.item, h.citing.len(), many, false);
            let open = p.host_open.as_ref() == Some(&h.item.at);
            let line = if open {
                line.children(h.citing.iter().enumerate().map(|(i, c)| {
                    row()
                        .key(format!("{}-cites-{i}", at.key()))
                        .items_start()
                        .gap(space::S8)
                        .pl(size::ICON + space::S8)
                        .child(
                            text(kind_name(tr.0, c.kind))
                                .font(type_::ITEM_META)
                                .color(t.text_muted)
                                .w(size::KIND_COL),
                        )
                        .child(
                            text(c.text.clone())
                                .font(type_::ITEM_META)
                                .color(t.text)
                                .grow(1.0)
                                .min_w(0.0)
                                .wrap_anywhere(),
                        )
                }))
            } else {
                line
            };
            focusable(line, at.clone(), tr.host_row_name(&h.item))
        }));
    }
    // As the sections: 50 more at a time, each read from the cache.
    if page.open_n() > shown {
        let add = crate::screens::project::more_step(page.open_n() - shown);
        group = group.child(row().min_h(size::ROW).items_center().child(aside(
            link(t, "host-more", tr.show_more_host(add), false).on_press(move |s: &mut State| {
                with_page(s, |p| p.host_shown += add);
                crate::screens::project::refresh(s);
            }),
        )));
    }
    // The first read stopped at its cap: the list is the most recent, and the page says so.
    for (i, c) in page.cut.iter().enumerate() {
        let repo = many.then(|| c.repo.to_string());
        group = group.child(body(
            &format!("host-cut-{i}"),
            tr.showing_recent(c.shown, c.open, repo.as_deref()),
        ));
    }
    if page.closed_n > 0 {
        let label = tr.closed_this_week(page.closed_n);
        group = group.child(row().min_h(size::ROW).items_center().child(aside(
            link(t, "host-closed", label, false).on_press(|s: &mut State| {
                with_page(s, |p| p.closed_open = !p.closed_open);
                crate::screens::project::refresh(s);
            }),
        )));
        if p.closed_open {
            let shown = p.visible_closed().min(page.closed_n);
            for item in page.recently_closed.iter().take(shown) {
                let at = RowKey::Host(item.at.clone());
                let off = active != Some(&at);
                group = group.child(outside_tab(off, || {
                    let row = host_row(t, tr, p, item, 0, many, true);
                    focusable(row, at.clone(), tr.host_row_name(item))
                }));
            }
            if page.closed_n > shown {
                let add = crate::screens::project::more_step(page.closed_n - shown);
                group = group.child(row().min_h(size::ROW).items_center().child(aside(
                    link(t, "host-closed-more", tr.show_more_host(add), false).on_press(
                        move |s: &mut State| {
                            with_page(s, |p| p.closed_shown += add);
                            crate::screens::project::refresh(s);
                        },
                    ),
                )));
            }
        }
    }
    // The row's menu, anchored to it.
    if let Some((item, page)) = p
        .host_menu
        .as_ref()
        .zip(p.page.as_ref())
        .and_then(|(at, page)| Some((super::issue_menu::find(page, at)?, page)))
    {
        let citing = page
            .host_items
            .iter()
            .find(|h| h.item.at == item.at)
            .map_or(0, |h| h.citing.len());
        let cites_open = p.host_open.as_ref() == Some(&item.at);
        group = group.child(super::issue_menu::menu(s, item, cites_open, citing, t, tr));
    }
    Some(group)
}

/// `.item` of an issue or PR: the icon, the title, how many items cite it, the repository (with
/// more than one) and the number in mono. Closed (`closed`): struck through, with what happened in
/// place of the count.
fn host_row(
    t: &Theme,
    tr: &T,
    p: &ProjectScreen,
    item: &HostItem,
    citing: usize,
    many: bool,
    closed: bool,
) -> El {
    let at = RowKey::Host(item.at.clone());
    let key = at.key();
    let ic = match item.kind {
        HostItemKind::Issue => &icons::ISSUE,
        HostItemKind::PullRequest => &icons::PULL,
    };
    let open = item.state == HostState::Open;
    let mut line = row()
        .items_start()
        .gap(space::S8)
        .child(
            icon(ic, size::ICON)
                .key(format!("{key}-icon"))
                .color(if open { t.success } else { t.text_muted })
                .mt(space::S4),
        )
        .child(
            text(item.title.clone())
                .key(format!("{key}-title"))
                .font(type_::BODY)
                .color(if closed { t.text_muted } else { t.text })
                .wrap_anywhere()
                .grow(1.0)
                .min_w(0.0),
        );
    let meta = |k: &str, s: String| {
        text(s)
            .key(format!("{key}-{k}"))
            .font(type_::ITEM_META)
            .color(t.text_muted)
            .max_w_frac(size::ITEM_META)
            .truncate()
    };
    if closed {
        line = line.child(meta("state", tr.closed_what(item, many)));
    } else if citing > 0 {
        line = line.child(meta("cited", tr.items_n(citing)));
    }
    if many {
        line = line.child(meta("repo", item.at.repo.name().to_owned()));
    }
    line = line.child(
        text(format!("#{}", item.at.number))
            .key(format!("{key}-num"))
            .font(type_::ITEM_NUM)
            .color(t.text_muted),
    );
    let mut row_ = col()
        .key(key)
        .min_h(size::ROW)
        .py(space::S4)
        .px(space::S8)
        .mx(-space::S8)
        .radius(crate::theme::radius::MD)
        .gap(space::S4)
        .child(line);
    row_ = if p.selected.as_ref() == Some(&at) {
        row_.fill(t.tint_selected)
    } else {
        row_.hover_fill(t.tint_hover)
    };
    row_
}
