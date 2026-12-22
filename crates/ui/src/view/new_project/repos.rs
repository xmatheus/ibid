//! The repository list (`.pick`): the filter with the count, the rows with the checkbox and
//! `owner/name`, and the list's state when it did not arrive. It draws at most `SHOWN` rows: the
//! (local) filter finds the others.

use ibid_core::host::RepoRef;
use ibid_core::ports::HostError;
use ibid_core::usecases::{ImportError, RepoRow, Taken};
use rune::{El, ScrollSpec, Tx, col, icon, row, text, text_input};

use super::super::button::Button;
use super::super::parts::{
    Prompt, command_copies, command_copy, error_row, key_hints, seg_option, segmented,
    skeleton_row, spinner, with_commands,
};
use crate::health::retry_helps;
use crate::i18n::T;
use crate::icons;
use crate::screens::new_project::{
    self, ACCOUNT, FILTER, NewProject, Purpose, Repos, SHOWN, filter_edited, row_key, visible,
};
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};

pub(super) fn view(s: &State, n: &NewProject, t: &Theme, tr: &T) -> El {
    let intro = match n.purpose {
        Purpose::Create => tr.repos_intro(),
        Purpose::Link { .. } => tr.link_intro(),
    };
    let mut body = col().key("np-repos").w_full().min_h(0.0).shrink();
    // With what failed, its box takes the place of the intro: in a short window, the space goes
    // to the failures and to the list.
    match failures(s, n, t, tr) {
        Some(box_) => body = body.child(box_),
        None => {
            body = body.child(
                with_commands(intro)
                    .key("np-intro")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap()
                    .mb(space::S8),
            )
        }
    }
    if n.accounts.len() > 1 {
        body = body.child(accounts(n, t, tr));
    }
    let listed = match &n.repos {
        Some(Repos::Listed(rows)) => Some(rows),
        _ => None,
    };
    let shown = visible(n);
    let busy = n.creating.is_some();
    let placeholder = listed.map_or_else(
        || tr.filter_repos_plain().to_owned(),
        |rows| tr.filter_repos(rows.len()),
    );
    let field = text_input(&n.filter, type_::BODY)
        .key(FILTER)
        .label(&placeholder)
        .placeholder(&placeholder, t.text_placeholder)
        .color(t.text)
        .grow(1.0)
        .min_w(0.0)
        .disabled(busy || listed.is_none())
        .on_edit_opt(|s: &mut State| s.new_project.as_mut().map(|n| &mut n.filter))
        .on_input_change(|s: &mut State, _: &mut Tx| filter_edited(s));
    let count = listed.map(|rows| {
        let filtering = !n.filter.text.trim().is_empty();
        let c = if filtering {
            tr.n_of(shown.len(), rows.len())
        } else {
            tr.repos_n(rows.len())
        };
        text(c).key("np-count").font(type_::TAG).color(t.text_muted)
    });
    let filter = row()
        .key("np-filter-row")
        .h(size::CONTROL)
        .px(space::S8)
        .gap(space::S8)
        .items_center()
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider)
        // With nothing to filter, the filter is dimmed.
        .child(icon(&icons::SEARCH, size::ICON).color(if listed.is_some() {
            t.text_muted
        } else {
            t.text_placeholder
        }))
        .child(field)
        .children(count);
    let list = col()
        .key("np-list")
        .role("listbox")
        .label(tr.repositories())
        .w_full()
        .grow(1.0)
        .min_h(size::ROW * 2.0)
        .shrink()
        .padding(space::S4);
    let list = match listed {
        Some(_) if !shown.is_empty() => {
            let mut list = list
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .scroll_edge_fade(space::S32);
            for (i, r) in shown.iter().take(SHOWN).enumerate() {
                list = list.child(repo_row(n, r, i, busy, t, tr));
            }
            if shown.len() > SHOWN {
                list = list.child(
                    text(tr.more_repos(shown.len() - SHOWN))
                        .key("np-more")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .px(space::S8)
                        .py(space::S4)
                        .wrap(),
                );
            }
            list
        }
        Some(rows) => {
            let q = n.filter.text.trim();
            let line = if q.is_empty() {
                tr.repos_n(rows.len())
            } else {
                tr.no_repo_with(q)
            };
            list.child(state(t).child(state_text(t, &line)))
        }
        None => list.child(not_listed(s, n, t, tr)),
    };
    // Without a list to filter (no `gh`, no account, the read failed) the field is not drawn.
    let nothing_to_filter = !matches!(n.repos, None | Some(Repos::Asking(_) | Repos::Listed(_)));
    let pick = col()
        .key("np-pick")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .shrink()
        .border(size::STROKE, t.border)
        .radius(radius::MD)
        .clip_rounded(radius::MD)
        .children((!nothing_to_filter).then_some(filter))
        .child(list);
    body = body.child(pick);
    // While reading, the hints stay: the dialog does not change height when the rows arrive.
    let waiting = matches!(n.repos, None | Some(Repos::Asking(_)));
    if listed.is_some() || waiting {
        body = body.child(
            key_hints(
                t,
                "np-hints",
                &[
                    (tr.up_down(), tr.hint_choose()),
                    (tr.space_key(), tr.hint_mark()),
                    (
                        tr.ctrl_enter(),
                        match (&n.purpose, n.changes()) {
                            (Purpose::Create, _) => tr.hint_create(),
                            // The button's verb: only unlink, link and unlink, or link.
                            (Purpose::Link { .. }, (l, u)) if l.is_empty() && !u.is_empty() => {
                                tr.hint_unlink()
                            }
                            (Purpose::Link { .. }, (l, u)) if !u.is_empty() && !l.is_empty() => {
                                tr.hint_link_unlink()
                            }
                            (Purpose::Link { .. }, _) => tr.hint_link(),
                        },
                    ),
                    (tr.esc(), tr.hint_closes()),
                ],
            )
            .mt(space::S8),
        );
    }
    body
}

/// On a machine with several `gh` accounts, whose repositories the list shows.
fn accounts(n: &NewProject, t: &Theme, tr: &T) -> El {
    let key = |i: usize| format!("{ACCOUNT}-{i}");
    let on = |login: &str| n.account.as_deref() == Some(login);
    let active = n.accounts.iter().position(|a| on(&a.login)).unwrap_or(0);
    let options = n.accounts.iter().enumerate().map(|(i, a)| {
        let login = a.login.clone();
        seg_option(t, &key(i), &a.login, on(&a.login))
            .on_press(move |s: &mut State| new_project::choose_account(s, &login))
    });
    row()
        .key("np-account-row")
        .w_full()
        .gap(space::S8)
        .mb(space::S8)
        .items_center()
        .child(
            text(tr.gh_account())
                .key("np-account-label")
                .font(type_::SMALL)
                .color(t.text_muted),
        )
        .child(
            segmented(
                t,
                ACCOUNT,
                tr.gh_account(),
                &key(active),
                size::SEG,
                options.collect(),
            )
            .grow(1.0),
        )
}

/// What failed on the last request, in a box that scrolls over the list: one block per reason, with
/// the reason on the first line («Não criados (6)» and why, always in view), the names on one line,
/// the sentence with what to do and the command with «Copiar»; the linked and unread; an ibid
/// error. The box gets focus and scrolls with the arrows; the list keeps its minimum height and the
/// foot stays in view.
fn failures(s: &State, n: &NewProject, t: &Theme, tr: &T) -> Option<El> {
    let copied = s.copied.as_ref();
    // In «Vincular repositórios», what failed to unlink stays linked and unchecked.
    let (_, unlink) = n.changes();
    let mut groups: Vec<((&ImportError, bool), Vec<&RepoRef>)> = Vec::new();
    for (repo, e) in &n.not_made {
        let g = (e, unlink.contains(repo));
        match groups.iter_mut().find(|(k, _)| *k == g) {
            Some((_, repos)) => repos.push(repo),
            None => groups.push((g, vec![repo])),
        }
    }
    let mut unread: Vec<(&HostError, Vec<&RepoRef>)> = Vec::new();
    for (repo, e) in &n.unread {
        match unread.iter_mut().find(|(g, _)| *g == e) {
            Some((_, repos)) => repos.push(repo),
            None => unread.push((e, vec![repo])),
        }
    }
    let names_of = |repos: &[&RepoRef]| {
        repos
            .iter()
            .map(|r| r.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let block = |key: String, tag: String, reason: String, repos: &[&RepoRef], why: String| {
        let first = error_row(
            t,
            &key,
            &tag,
            text(reason)
                .key(format!("{key}-reason"))
                .font(type_::SMALL)
                .color(t.text)
                .truncate(),
            None,
        );
        col()
            .w_full()
            .min_w(0.0)
            .gap(space::S4)
            .child(first)
            .child(
                text(names_of(repos))
                    .key(format!("{key}-names"))
                    .font(type_::MONO)
                    .color(t.text)
                    .min_w(0.0)
                    .truncate(),
            )
            .child(
                with_commands(&why)
                    .key(format!("{key}-why"))
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
            )
            .children(command_copies(t, tr, copied, &format!("{key}-cmd"), &why))
    };
    let mut blocks: Vec<El> = Vec::new();
    if let Some((why, _)) = &n.list_failed {
        blocks.push(
            col()
                .w_full()
                .min_w(0.0)
                .gap(space::S4)
                .child(error_row(
                    t,
                    "np-list-failed",
                    tr.list_not_read(),
                    text(tr.host_reason(why))
                        .key("np-list-failed-reason")
                        .font(type_::SMALL)
                        .color(t.text)
                        .truncate(),
                    retry_helps(why).then(|| {
                        Button::new("np-again", tr.try_again())
                            .on_press(|s: &mut State| new_project::ask(s))
                            .el(t)
                    }),
                ))
                .child(
                    text(tr.only_linked_shown())
                        .key("np-list-failed-why")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .wrap(),
                ),
        );
    }
    for (g, ((e, unlinking), repos)) in groups.iter().enumerate() {
        let tag = match (&n.purpose, unlinking, e) {
            // The link is done; only the read failed.
            (_, _, ImportError::LinkedNotRead(_)) => tr.linked_unread().into(),
            (_, _, ImportError::CreatedNotRead(..)) => tr.created_unread().into(),
            (Purpose::Create, ..) => tr.not_created_n(repos.len()),
            (Purpose::Link { .. }, false, _) => tr.not_linked_n(repos.len()),
            (Purpose::Link { .. }, true, _) => tr.not_unlinked_n(repos.len()),
        };
        blocks.push(block(
            format!("np-fail-{g}"),
            tag,
            tr.fail_reason(e),
            repos,
            tr.fail_why(e, repos.len()),
        ));
    }
    for (g, (e, repos)) in unread.iter().enumerate() {
        let key = if g == 0 {
            "np-unread".to_owned()
        } else {
            format!("np-unread-{g}")
        };
        blocks.push(block(
            key,
            tr.linked_unread().into(),
            tr.host_reason(e),
            repos,
            tr.unread_why(e, &names_of(repos), repos.len()),
        ));
    }
    if n.broke {
        let tag = match n.purpose {
            Purpose::Create => tr.not_created(),
            Purpose::Link { .. } => tr.not_linked(),
        };
        blocks.push(error_row(
            t,
            "np-error",
            tag,
            text(tr.internal_error())
                .key("np-error-why")
                .font(type_::SMALL)
                .color(t.text_muted)
                .wrap(),
            None,
        ));
    }
    if blocks.is_empty() {
        return None;
    }
    Some(
        col()
            .key(new_project::FAILS)
            .role("region")
            .label(tr.what_failed())
            .focusable(true)
            .focus_ring(size::FOCUS_RING, 0.0, t.focus)
            .w_full()
            .max_h(size::FAILS)
            .min_h(0.0)
            .shrink()
            .gap(space::S8)
            .mb(space::S8)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .scroll_edge_fade(space::S16)
            .children(blocks),
    )
}

/// `.pick .state`: in the middle of the list, gray, with what to do.
fn state(_t: &Theme) -> El {
    col()
        .key("np-state")
        .w_full()
        .grow(1.0)
        .justify_center()
        .gap(space::S8)
        .px(space::S32)
}

fn state_text(t: &Theme, line: &str) -> El {
    with_commands(line)
        .key("np-state-text")
        .font(type_::SMALL)
        .color(t.text_muted)
        .wrap()
}

/// The list has not arrived yet, or failed: reading, no `gh`, no account, GitHub did not answer.
/// Each button asks for the list again; creating by hand is still valid.
fn not_listed(s: &State, n: &NewProject, t: &Theme, tr: &T) -> El {
    let copied = s.copied.as_ref();
    let again = |label: &'static str| {
        row().child(
            Button::new("np-again", label)
                .on_press(|s: &mut State| new_project::ask(s))
                .el(t),
        )
    };
    let login = || command_copy(t, tr, copied, "np-login", "gh auth login", Prompt::Shell);
    match &n.repos {
        Some(Repos::NoGh) => state(t)
            .child(state_text(t, tr.no_gh_dialog()))
            .child(login())
            .child(again(tr.look_again())),
        Some(Repos::NoAccount) => state(t)
            .child(state_text(t, tr.gh_no_account()))
            .child(login())
            .child(again(tr.look_again())),
        Some(Repos::Failed { why, at }) => {
            let sentence = tr.host_sentence(tr.repo_list(), why);
            let tz = s.chat.shell.tz;
            let mut st = state(t)
                .child(state_text(t, &sentence))
                .child(
                    text(tr.tried_at(at.with_timezone(&tz).time()))
                        .key("np-state-when")
                        .font(type_::SMALL)
                        .color(t.text_muted),
                )
                .children(command_copies(t, tr, copied, "np-cmd", &sentence));
            if retry_helps(why) {
                st = st.child(again(tr.try_again()));
            }
            st
        }
        Some(Repos::Store) | Some(Repos::Broke) => {
            let why = if n.repos == Some(Repos::Store) {
                tr.create_no_answer()
            } else {
                tr.internal_error()
            };
            state(t).child(error_row(
                t,
                "np-state-tag",
                tr.list_not_read(),
                text(why)
                    .key("np-state-text")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                Some(
                    Button::new("np-again", tr.try_again())
                        .on_press(|s: &mut State| new_project::ask(s))
                        .el(t),
                ),
            ))
        }
        // Requested and still unanswered (or, for a moment, not yet requested).
        _ => waiting(t, tr),
    }
}

/// Reading: the sentence on one line, with the spinner in place of the checkbox, and waiting rows
/// in the shape of the real ones (box, name, reason), without shimmer; the list keeps the same
/// height.
fn waiting(t: &Theme, tr: &T) -> El {
    // The widths of the name and the reason, varied like repository names.
    const BARS: [(f32, f32); 6] = [
        (208.0, 72.0),
        (152.0, 0.0),
        (240.0, 96.0),
        (176.0, 0.0),
        (128.0, 64.0),
        (200.0, 0.0),
    ];
    let line = row()
        .key("np-state")
        .h(size::ROW)
        .px(space::S8)
        .mb(space::S4)
        .gap(space::S8)
        .items_center()
        .child(
            row()
                .w(size::ICON)
                .h(size::ICON)
                .center()
                .child(spinner(t, "np-state-spin")),
        )
        .child(
            text(tr.reading_repos())
                .key("np-state-text")
                .font(type_::SMALL)
                .color(t.text_muted)
                .min_w(0.0)
                .truncate(),
        );
    let rows = BARS
        .iter()
        .enumerate()
        .map(|(i, bars)| skeleton_row(t, &format!("np-skel-{i}"), *bars).mb(space::S4));
    col()
        .key("np-waiting")
        .role("status")
        .label(tr.reading_repos())
        .w_full()
        .min_h(0.0)
        .clip_y()
        .child(line)
        .children(rows)
}

/// `.pick .opt`: the checkbox, `owner/name` in mono and, on one already taken, why. The chosen one
/// has only the background; the taken one is checked and locked and is not a stop of ↑ ↓.
fn repo_row(n: &NewProject, r: &RepoRow, i: usize, busy: bool, t: &Theme, tr: &T) -> El {
    let key = row_key(i);
    let markable = n.markable(r);
    // Checked: chosen now, or already linked. The one with the same name as a project (or the
    // reserved one) is not linked to anything: it stays unchecked.
    let linked = matches!(r.taken, Some(Taken::Here | Taken::Linked { .. }));
    let on = if markable {
        n.marked.contains(&r.repo)
    } else {
        linked
    };
    let name = r.repo.to_string();
    // The box (`.check`): 16, with the tick; locked, in gray.
    let mut check = row()
        .key(format!("{key}-check"))
        .w(size::ICON)
        .h(size::ICON)
        .radius(radius::SM)
        .center();
    check = match (markable && !busy, on) {
        (true, true) => check.fill(t.primary),
        (true, false) => check.fill(t.surface).border(size::STROKE, t.border_hover),
        (false, _) => check.fill(t.fill_2).border(size::STROKE, t.divider),
    };
    if on {
        let ink = if markable && !busy {
            t.on_primary
        } else {
            t.text_muted
        };
        check = check.child(
            icon(&icons::CHECK, size::ICON - space::S4)
                .key(format!("{key}-on"))
                .color(ink),
        );
    }
    let meta = match (&n.purpose, &r.taken) {
        (_, Some(Taken::Here)) if on && r.gone && n.accounts.len() > 1 => {
            Some(tr.not_in_account().to_owned())
        }
        (_, Some(Taken::Here)) if on && r.gone => Some(tr.gone_from_list().to_owned()),
        (_, Some(Taken::Here)) if on => Some(tr.already_linked().to_owned()),
        // Unchecked: on confirming, it leaves this project (one row in ibid; GitHub does not
        // change).
        (_, Some(Taken::Here)) => Some(tr.will_unlink().to_owned()),
        (_, Some(Taken::Linked { name, also, .. })) => Some(tr.already_linked_to(name, also)),
        (Purpose::Create, Some(Taken::Name { name, .. })) => Some(tr.already_named(name)),
        (Purpose::Create, Some(Taken::Reserved)) => Some(tr.name_reserved().to_owned()),
        _ => None,
    };
    let mut line = row()
        .key(key.clone())
        .role("checkbox")
        .label(name.clone())
        .checked(on)
        .h(size::ROW)
        .px(space::S8)
        .mb(space::S4)
        .gap(space::S8)
        .items_center()
        .radius(radius::MD)
        .child(check)
        .child(
            text(name)
                .key(format!("{key}-name"))
                .font(type_::MONO)
                .color(if markable { t.text } else { t.text_muted })
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .children(meta.map(|m| {
            text(m)
                .key(format!("{key}-meta"))
                .font(type_::TAG)
                .color(t.text_muted)
                .min_w(0.0)
                .truncate()
        }));
    // The one with the same name as a project: the link ties the repository to that project.
    if let (Purpose::Create, Some(Taken::Name { project, name })) = (&n.purpose, &r.taken) {
        let (project, name, repo) = (*project, name.clone(), r.repo.clone());
        line = line.child(
            Button::new(&format!("{key}-link"), &tr.link_to(&name))
                .disabled(busy)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    new_project::link_to(s, tx, project, name.clone(), repo.clone())
                })
                .el(t),
        );
        return line;
    }
    if !markable || busy {
        return line.disabled(true);
    }
    let line = if i == n.selected {
        line.fill(t.tint_selected)
    } else {
        line.hover_fill(t.tint_hover)
    };
    let repo = r.repo.clone();
    line.on_press(move |s: &mut State| {
        if let Some(n) = &mut s.new_project {
            new_project::press_row(n, i, &repo);
        }
    })
}
