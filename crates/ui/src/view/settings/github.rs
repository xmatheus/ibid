//! Settings › GitHub: ibid only reads. Without `gh` or without an account, what to do; otherwise,
//! each linked repository and when it was read. Linking and unlinking live in the project.

use ibid_core::ports::HostError;
use rune::{El, col, icon, row, text};

use super::super::parts::{
    Button, Prompt, Tag, command, command_copies, command_copy, spinner, tag, with_commands,
};
use super::{line, section};
use crate::health::HostHealth;
use crate::i18n::T;
use crate::icons;
use crate::state::State;
use crate::theme::{Theme, size, space, type_};

/// `gh` is installed but has no account: every repository came back "sem login".
pub(crate) fn no_account(h: &HostHealth) -> bool {
    matches!(h, HostHealth::Failed { failed, .. }
        if !failed.is_empty() && failed.iter().all(|(_, e)| *e == HostError::Unavailable))
}

/// «Verificar de novo» and the refresh: one read, if none is in progress.
fn read(s: &mut State) {
    if let (true, Some(w)) = (s.screen.live(), &s.worker) {
        crate::events::read_host(&mut s.chat, w);
    }
}

pub(super) fn view(s: &State, t: &Theme, tr: &T) -> El {
    let shell = &s.chat.shell;
    let sec = section(t, "settings-github", tr.github_intro());
    let reading = shell.host_asked || shell.host == HostHealth::Reading;
    // `.saved`: the tag, the sentence and, at the end, «Verificar de novo».
    let problem = |kind: Tag, label: &str, sentence: &str| {
        row()
            .key("github-state")
            .w_full()
            .gap(space::S8)
            .items_start()
            .child(tag(t, kind, "github-state-tag", label.into()))
            .child(
                with_commands(sentence)
                    .key("github-state-text")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .grow(1.0)
                    .min_w(0.0)
                    .shrink()
                    .wrap(),
            )
            .child(
                Button::new("github-look-again", tr.look_again())
                    .loading(reading)
                    .on_press(read)
                    .el(t),
            )
    };
    if shell.host == HostHealth::NoGh {
        return sec.child(problem(Tag::Neutral, tr.no_gh_tag(), tr.no_gh_settings()));
    }
    // Without an account the cache still says when each repository was last read: the list stays,
    // under a «Atualizar» that cannot read.
    let account = !no_account(&shell.host);
    let mut sec = sec;
    if !account {
        sec = sec
            .child(problem(
                Tag::Warn,
                tr.no_account_tag(),
                tr.no_account_settings(),
            ))
            .child(col().mt(space::S8).mb(space::S8).child(command_copy(
                t,
                tr,
                s.copied.as_ref(),
                "gh-login",
                "gh auth login",
                Prompt::Shell,
            )));
    } else {
        sec = sec.child(
            line(t, "github-through", Some(tr.read_through())).child(command(
                t,
                "github-through-gh",
                "gh",
            )),
        );
    }
    let head = line(t, "github-repos", Some(tr.repositories()))
        .child(rune::el().grow(1.0))
        .child(
            Button::new("github-read", tr.refresh())
                .icon(&icons::REFRESH)
                .loading(reading && account)
                .disabled(!account)
                .on_press(read)
                .el(t)
                // Disabled, it says why to whoever reaches it by name.
                .label(if account {
                    tr.refresh()
                } else {
                    tr.refresh_no_account()
                }),
        );
    let repos = s.settings.data.as_ref().map_or(&[][..], |d| &d.repos[..]);
    sec = sec.child(head);
    if repos.is_empty() && s.settings.data.is_some() {
        return sec.child(
            text(tr.no_repos_linked())
                .key("github-none")
                .font(type_::SMALL)
                .color(t.text_muted)
                .wrap(),
        );
    }
    let tz = shell.tz;
    let today = shell.wall.with_timezone(&tz).date_naive();
    let at =
        |d: chrono::DateTime<chrono::Utc>| tr.read_at(d.with_timezone(&tz).naive_local(), today);
    for (i, (repo, last)) in repos.iter().enumerate() {
        let failed = match &shell.host {
            HostHealth::Failed { failed, .. } if account => {
                failed.iter().find(|(r, _)| r == repo).map(|(_, e)| e)
            }
            _ => None,
        };
        let (meta, ink) = if shell.host == HostHealth::Reading {
            (tr.repo_reading().to_owned(), t.text_muted)
        } else if let Some(e) = failed {
            let when = shell.host_failed_at.map(at).unwrap_or_default();
            let last = last.map(at);
            (tr.repo_failed(&when, last.as_deref(), e), t.danger_text)
        } else {
            match last {
                Some(l) => {
                    let on = tr.date(l.with_timezone(&tz).date_naive(), today);
                    (
                        tr.repo_read((shell.wall - *l).num_minutes().max(0), &on),
                        t.text_muted,
                    )
                }
                None => (tr.repo_never().to_owned(), t.text_muted),
            }
        };
        // One that failed: the warning in place of the book and its whole line under the name,
        // never cut in the right column.
        let bad = failed.is_some() && shell.host != HostHealth::Reading;
        let glyph = if bad {
            icon(&icons::WARN, size::ICON).color(t.danger_text)
        } else {
            icon(&icons::BOOK, size::ICON).color(t.text_muted)
        };
        let name = text(repo.to_string())
            .key(format!("repo-{i}-name"))
            .font(type_::MONO)
            .color(t.text)
            .wrap_anywhere();
        let meta = text(meta)
            .key(format!("repo-{i}-meta"))
            .font(type_::SMALL)
            .color(ink);
        let mut r = row()
            .key(format!("repo-{i}"))
            .w_full()
            .min_h(size::ROW)
            .py(space::S4)
            .gap(space::S8)
            .items_start()
            .child(
                row()
                    .h(type_::MONO.line_height)
                    .items_center()
                    .child(glyph.key(format!("repo-{i}-icon"))),
            );
        r = if bad {
            // The whole sentence of what to do, under the status, and its commands to copy: the
            // sidebar's foot only leads here.
            let why = failed.map(|e| {
                let one = [(repo.clone(), e.clone())];
                let says = tr.host_sentences_in(&one, &s.chat.composer.source.linked);
                let copies =
                    command_copies(t, tr, s.copied.as_ref(), &format!("repo-{i}-cmd"), &says);
                col()
                    .child(
                        with_commands(&says)
                            .key(format!("repo-{i}-why"))
                            .font(type_::SMALL)
                            .color(t.text_muted)
                            .wrap(),
                    )
                    .children(
                        copies
                            .into_iter()
                            .map(|c| col().w_full().mt(space::S4).child(c)),
                    )
            });
            r.child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(name)
                    .child(meta.wrap())
                    .children(why),
            )
        } else {
            let reading_now = shell.host == HostHealth::Reading;
            r.child(name.grow(1.0).min_w(0.0)).child(
                row()
                    .gap(space::S8)
                    .items_center()
                    .min_h(type_::MONO.line_height)
                    .max_w(size::SETTINGS_BODY * size::ITEM_META)
                    .children(reading_now.then(|| spinner(t, &format!("repo-{i}-spin"))))
                    .child(meta.min_w(0.0).shrink().wrap()),
            )
        };
        sec = sec.child(r);
    }
    sec
}
