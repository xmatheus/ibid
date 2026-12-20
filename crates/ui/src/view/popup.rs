//! The `#` and `@` list (board 07): floats above the cursor, the arrows choose, Enter or Tab
//! tag, Escape closes it until the query changes.

use ibid_core::fold::fold;
use ibid_core::host::{HostItemKind, RepoRef};
use ibid_core::mentions::{Offer, Offers};
use ibid_core::ports::StoreError;
use ibid_core::usecases::NameError;
use rune::{Align, El, Key, KeyEvent, ScrollSpec, Side, TextCase, Tx, col, icon, row, text};

use super::composer::{note_of, tagged_projects, with_field};
use crate::compose_text::trigger;
use crate::health::HostHealth;
use crate::i18n::T;
use crate::icons;
use crate::state::{Chat, PopupState, SendError, State};
use crate::theme::{Theme, radius, shadow, size, space, type_};
use crate::worker::{Job, Worker};

/// The options in the order they appear: projects, issues, PRs, people and, at the end, create.
pub(crate) fn rows(o: &Offers) -> Vec<&Offer> {
    o.projects
        .iter()
        .chain(&o.issues)
        .chain(&o.pulls)
        .chain(&o.people)
        .chain(&o.create)
        .collect()
}

/// The list on show: open for the `#` or `@` where the cursor is now, without Escape on this
/// query and with something to offer.
pub(crate) fn shown(chat: &Chat) -> Option<&PopupState> {
    let p = chat.composer.popup.as_ref()?;
    let f = &chat.composer.field;
    let ranges: Vec<_> = f.pills().map(|(r, _)| r).collect();
    let now = (f.focused && f.anchor == f.focus)
        .then(|| trigger(&f.text, f.focus, &ranges))
        .flatten()?;
    (now == p.at && p.closed_at.as_ref() != Some(&p.at.query) && !rows(&p.offers).is_empty())
        .then_some(p)
}

/// The GitHub note's box below the `#` list.
const NOTE: &str = "popup-host-notes";

/// The GitHub read has a note for the `#` list.
/// The ceiling of the GitHub note in the list: five lines of the list, so the first sentence
/// (the longest one is a rename, with both names) is never cut.
const NOTE_MAX: f32 = 5.0 * size::ROW;

/// The GitHub note is in the list and goes past the ceiling: Page Up and Page Down scroll it.
pub(crate) fn note_scrolls(c: &Chat) -> bool {
    host_note(&c.shell.host) && c.composer.popup_note_h > NOTE_MAX + 0.5
}

fn host_note(h: &HostHealth) -> bool {
    !matches!(
        h,
        HostHealth::NotYet | HostHealth::Reading | HostHealth::Read { .. }
    )
}

/// The field's keys with the list on show; without it, they go on to the field.
pub(crate) fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    with_field(s, |c, w| {
        let Some(p) = shown(c) else {
            return false;
        };
        let n = rows(&p.offers).len();
        let selected = p.selected.min(n - 1);
        let next = match &ev.key {
            Key::Down => (selected + 1) % n,
            Key::Up => (selected + n - 1) % n,
            Key::Escape => {
                if let Some(p) = &mut c.composer.popup {
                    p.closed_at = Some(p.at.query.clone());
                }
                return true;
            }
            Key::Enter | Key::Tab if !ev.mods.shift => {
                pick(c, w, selected);
                return true;
            }
            Key::PageDown | Key::PageUp if p.at.sigil == '#' && note_scrolls(c) => {
                tx.scroll_page(NOTE, if ev.key == Key::PageDown { 1 } else { -1 });
                return true;
            }
            _ => return false,
        };
        if let Some(p) = &mut c.composer.popup {
            p.selected = next;
        }
        tx.scroll_into_view(format!("opt-{next}"));
        true
    })
    .unwrap_or(false)
}

/// Tags option `i`: swaps the `#query` for the tag, followed by a space. "Criar" asks the worker
/// and tags when it reports it created it (`created`); if it did not work, nothing changes in the
/// field and the error appears in place of the hint.
pub(crate) fn pick(c: &mut Chat, w: Option<&Worker>, i: usize) {
    let Some(p) = c.composer.popup.clone() else {
        return;
    };
    let Some(offer) = rows(&p.offers).get(i).map(|o| (*o).clone()) else {
        return;
    };
    let label = match offer {
        Offer::Project { name, .. } => format!("#{name}"),
        Offer::Person { name } => format!("@{name}"),
        Offer::Item(item) => item_token(&item.at),
        Offer::CreateProject(_) | Offer::CreatePerson(_) => {
            let (project, name) = match offer {
                Offer::CreateProject(n) => (true, n),
                Offer::CreatePerson(n) => (false, n),
                _ => return,
            };
            let job = if project {
                Job::CreateProject(name)
            } else {
                Job::CreatePerson(name)
            };
            match w.map(|w| w.send(job)) {
                Some(Ok(_)) => {}
                _ => {
                    let gone = NameError::Store(StoreError::Backend("sem arquivo".into()));
                    c.composer.send_error = Some(if project {
                        SendError::Project(gone)
                    } else {
                        SendError::Person(gone)
                    });
                }
            }
            return;
        }
    };
    mark(c, &p, &label);
}

/// What the field writes for an issue or PR: the same from the `#` list and from the page's row.
pub(crate) fn item_token(at: &ibid_core::host::ItemRef) -> String {
    at.to_string()
}

/// Puts the tag for `at` at the caret of the field, with a space before (unless the text already
/// ends there in one) and one after; the caret stays after it.
pub(crate) fn cite(c: &mut Chat, at: &ibid_core::host::ItemRef) {
    let f = &mut c.composer.field;
    let caret = f.focus.min(f.text.len());
    let label = item_token(at);
    let lead = !f.text[..caret].is_empty() && !f.text[..caret].ends_with(char::is_whitespace);
    f.undo_group(|e| {
        e.focus = caret;
        e.anchor = caret;
        if lead {
            e.insert(" ");
        }
        let at = e.focus;
        e.replace_with_pill(at..at, label.clone(), &label);
        e.insert(" ");
    });
}

/// Swaps `p`'s `#query` for the tag `label` and a space; the list closes.
fn mark(c: &mut Chat, p: &PopupState, label: &str) {
    let caret = c.composer.field.focus;
    c.composer.field.undo_group(|e| {
        e.replace_with_pill(p.at.start..caret, label.to_owned(), label);
        e.insert(" ");
    });
    c.composer.popup = None;
}

/// The worker created the project or the person of "Criar": tags in the field, if the list is still
/// on that query. If the person already wrote something else, the name waits for the next list.
pub(crate) fn created(c: &mut Chat, offer: &Offer) {
    c.composer.send_error = None;
    let Some(p) = shown(c).cloned() else {
        return;
    };
    if p.offers.create.as_ref() != Some(offer) {
        return;
    }
    let label = match offer {
        Offer::CreateProject(name) => format!("#{name}"),
        Offer::CreatePerson(name) => format!("@{name}"),
        _ => return,
    };
    mark(c, &p, &label);
}

/// `.popup.is-floating`: 320 wide, above the cursor, the list scrolling after 272.
/// `at`: where the list rests, at the cursor's x and the top edge of the field.
pub(crate) fn view(chat: &Chat, p: &PopupState, (t, tr): (&Theme, &T), at: [f32; 4]) -> El {
    let all = rows(&p.offers);
    let selected = p.selected.min(all.len().saturating_sub(1));
    let o = &p.offers;
    let mut list = col()
        .key("popup-list")
        .role("listbox")
        .label(tr.popup_list())
        .w_full()
        // Always three lines; the list shrinks before the GitHub note does.
        .min_h((3.0 * size::ROW).min(size::ROW * all.len() as f32))
        .shrink()
        .max_h(size::POPUP_LIST)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(space::S32);
    let mut i = 0;
    let mut add = |list: El, el: El| {
        let el = el
            .key(format!("opt-{i}"))
            .role("option")
            .a11y_selected(i == selected);
        let el = if i == selected {
            el.fill(t.tint_selected)
        } else {
            el.hover_fill(t.tint_hover)
        };
        let at = i;
        i += 1;
        list.child(el.on_press(move |s: &mut State| {
            with_field(s, |c, w| pick(c, w, at));
        }))
    };
    if !o.projects.is_empty() {
        list = list.child(section(t, "popup-projects", tr.projects(), None));
        for offer in &o.projects {
            if let Offer::Project { name, open, .. } = offer {
                let meta = (*open > 0).then(|| tr.open_items(*open));
                // Kind and colour from its sidebar row (names are unique), as everywhere else.
                let row = chat.shell.projects.iter().find(|r| r.name == *name);
                let glyph = super::color::glyph_of(row, t, tr, size::ICON)
                    .key(format!("popup-project-{name}-icon"));
                list = add(list, option_with(t, glyph, name, meta, false));
            }
        }
    }
    let tagged = tagged_here(chat);
    for (items, kind) in [
        (&o.issues, HostItemKind::Issue),
        (&o.pulls, HostItemKind::PullRequest),
    ] {
        if items.is_empty() {
            continue;
        }
        let (key, title, ic) = match kind {
            HostItemKind::Issue => ("popup-issues", tr.issues_in(), &icons::ISSUE),
            HostItemKind::PullRequest => ("popup-pulls", tr.pulls_in(), &icons::PULL),
        };
        list = list.child(section(
            t,
            key,
            title,
            Some(place(&tagged, &chat.composer.source.linked, items, tr)),
        ));
        let one_repo = items.windows(2).all(|w| repo_of(&w[0]) == repo_of(&w[1]));
        for offer in items {
            if let Offer::Item(item) = offer {
                let num = if one_repo {
                    format!("#{}", item.at.number)
                } else {
                    item.at.to_string()
                };
                list = add(list, option(t, ic, t.success, &item.title, Some(num), true));
            }
        }
    }
    for offer in &o.people {
        if let Offer::Person { name } = offer {
            list = add(
                list,
                option(t, &icons::PERSON, t.text_muted, name, None, false),
            );
        }
    }
    let mut body = col();
    let create = match &o.create {
        Some(Offer::CreatePerson(q)) => Some((tr.create_person(q), tr.no_match_at(q))),
        Some(Offer::CreateProject(q)) => Some((tr.create_project(q), tr.no_match_hash(q))),
        _ => None,
    };
    if let Some((label, none)) = create {
        // Nothing else matches: the sentence says so above "Criar".
        if all.len() == 1 {
            body = body.child(
                text(none)
                    .key("popup-note")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap()
                    .padding(space::S8),
            );
        }
        let meta = Some(tr.enter().to_owned());
        list = add(
            list,
            option(t, &icons::PLUS, t.text_muted, &label, meta, false),
        );
    }
    let mut list_and_note = body.min_h(0.0).shrink().child(list);
    // Board 07, "# with GitHub down": the cached issues and PRs are from before.
    // Without `gh` or without a linked repository, the issues section says why it is empty.
    let note = match &chat.shell.host {
        _ if p.at.sigil != '#' => None,
        HostHealth::Failed { failed, last, .. } => {
            let today = chat
                .shell
                .wall
                .max(chat.shell.now)
                .with_timezone(&chat.shell.tz)
                .date_naive();
            let when =
                last.map(|l| tr.read_at(l.with_timezone(&chat.shell.tz).naive_local(), today));
            Some(tr.host_note(failed, &chat.composer.source.linked, when))
        }
        HostHealth::NoGh => Some(tr.no_gh_items().to_owned()),
        HostHealth::NoRepos => Some(tr.no_repos_items().to_owned()),
        HostHealth::NotRead => Some(tr.host_broke().to_owned()),
        HostHealth::NotYet | HostHealth::Reading | HostHealth::Read { .. } => None,
    };
    if let Some(mut note) = note {
        // A command to run outside ibid does not fit in the list: the note says what
        // happened, without the command's sentence, and where it is.
        if !super::parts::commands_in(&note).is_empty() {
            note = format!(
                "{} {}",
                super::parts::without_commands(&note),
                tr.see_settings_github()
            );
        }
        // The first sentence whole, up to five lines of the list; what goes past that scrolls,
        // with the wheel or with Page Up and Page Down in the field, which keeps focus.
        list_and_note = list_and_note.child(
            col()
                .key(NOTE)
                .max_h(NOTE_MAX)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(space::S16)
                .child(
                    super::parts::with_commands(&note)
                        .key("popup-host-note")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .wrap()
                        .padding(space::S8)
                        .on_layout(|s: &mut State, r: [f32; 4]| {
                            if let (true, c) = (s.screen.live(), &mut s.chat) {
                                c.composer.popup_note_h = r[3];
                            }
                        }),
                ),
        );
    }
    col()
        .key("popup")
        // Clicking an option does not take focus from the field: the tag goes in and the
        // writing continues.
        .preserve_focus_on_press(true)
        // A press on a section title or on the edge does not pass through to the flow
        // behind the list.
        .on_press(|_: &mut State| {})
        .w(size::POPUP)
        .padding(space::S4)
        .radius(radius::LG)
        .fill(t.surface)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::STRONG_Y, shadow::STRONG_BLUR, t.shadow_strong)
        // With no room above, the list shrinks and scrolls; it never flips below, over the
        // field.
        .anchored_rect_fit(at, Side::Top, Align::Start, space::S4)
        .anchored_flip(false)
        .child(list_and_note)
}

fn repo_of(o: &Offer) -> Option<&RepoRef> {
    match o {
        Offer::Item(i) => Some(&i.at.repo),
        _ => None,
    }
}

/// The projects tagged in the field that exist, with the name as it is stored.
fn tagged_here(chat: &Chat) -> Vec<String> {
    tagged_projects(&note_of(chat))
        .into_iter()
        .filter_map(|n| {
            chat.composer
                .source
                .projects
                .iter()
                .find(|(p, ..)| fold(p) == fold(&n))
                .map(|(p, ..)| p.clone())
        })
        .collect()
}

/// Where the issues and PRs come from: the tagged projects that exist; with none, for each
/// repository of the listed items, its project when there is only one, otherwise the repository
/// itself.
fn place(tagged: &[String], linked: &[(RepoRef, String)], items: &[Offer], tr: &T) -> String {
    let mut names: Vec<String> = tagged.to_vec();
    if names.is_empty() {
        for r in items.iter().filter_map(repo_of) {
            let owners: Vec<&String> = linked
                .iter()
                .filter(|(l, _)| l == r)
                .map(|(_, p)| p)
                .collect();
            let name = match owners.as_slice() {
                [one] => (*one).clone(),
                _ => r.to_string(),
            };
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names.join(tr.list_sep())
}

/// `.popup .sec`: 11/16, uppercase, gray; the name that comes after (`place`) stays as it is
/// stored (`acme/site`, not `ACME/SITE`).
fn section(t: &Theme, key: &str, label: &'static str, place: Option<String>) -> El {
    let head = row()
        .key(key)
        .px(space::S8)
        .pt(space::S8)
        .pb(space::S4)
        .gap(space::S4)
        .child(
            text(label)
                .key(format!("{key}-label"))
                .text_case(TextCase::Uppercase)
                .font(type_::GROUP_UPPER)
                .color(t.text_muted),
        );
    match place {
        Some(place) => head.child(
            text(place)
                .key(format!("{key}-place"))
                .font(type_::GROUP)
                .color(t.text_muted)
                .min_w(0.0)
                .truncate(),
        ),
        None => head,
    }
}

/// `.popup .opt`: the icon, the name cut with "…" and, on the right, the number or the count.
pub(crate) fn option(
    t: &Theme,
    ic: &'static rune::Icon,
    ink: rune::Color,
    label: &str,
    meta: Option<String>,
    mono: bool,
) -> El {
    option_with(t, icon(ic, size::ICON).color(ink), label, meta, mono)
}

/// `option` with an icon already drawn: a project's, in its colour.
pub(crate) fn option_with(
    t: &Theme,
    glyph: El,
    label: &str,
    meta: Option<String>,
    mono: bool,
) -> El {
    let mut r = row()
        .h(size::ROW)
        .px(space::S8)
        .mb(size::NAV_GAP)
        .radius(radius::MD)
        .items_center()
        .gap(space::S8)
        .child(glyph)
        .child(
            text(label.to_owned())
                .font(type_::SMALL)
                .color(t.text)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    if let Some(meta) = meta {
        r = r.child(
            text(meta)
                .font(if mono { type_::NUM } else { type_::TAG })
                .color(t.text_muted),
        );
    }
    r
}
