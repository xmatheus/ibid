//! Settings (boards `ajustes/01-02`, direction B): inside the page, the list of the four sections
//! (192) beside a body (560) that shows only the chosen one; below 960 the list becomes a row of
//! tabs on top (`narrow`, one function so the narrow variant can be swapped on its own).

mod appearance;
mod data;
pub(crate) mod github;
mod guidance;
pub(super) mod model;

use rune::{El, FocusGroupAxis, ScrollSpec, Tx, col, el, icon, row, text};

use super::parts::{Button, error_row, key_hints, strong};
use crate::health::{HostHealth, ProviderHealth};
pub(crate) use model::MODEL_BUTTON;

use crate::i18n::T;
use crate::icons;
use crate::screens::settings::{Section, SettingsScreen, choose_section, refresh};
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};

/// The width of a line's label (`.settings .line .k`).
const LABEL_W: f32 = 128.0;

/// The key of the first program that can be chosen, if the search already found one.
pub(crate) fn first_program(s: &State) -> Option<String> {
    let list = s.settings.installed.as_ref()?;
    let i = list.iter().find(|i| i.found)?;
    Some(format!("program-{}", i.kind.name()))
}

pub(crate) fn view(s: &State, p: &SettingsScreen, t: &Theme, tr: &T, narrow: bool) -> El {
    let body = body(s, p, t, tr, narrow);
    let inner = if narrow {
        narrow_layout(s, t, tr, body)
    } else {
        wide_layout(s, t, tr, body)
    };
    // `.page`: 24 on the sides, the content in the middle; scrolls and fades at the scroll edge.
    let page = col()
        .key("page")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(space::S32)
        .child(col().w_full().px(space::S24).items_center().child(inner));
    crate::view::parts::scroll_bar(t, page)
}

/// `.settings-split`: the list with its title and key hint, 48, the body.
fn wide_layout(s: &State, t: &Theme, tr: &T, body: El) -> El {
    let hints = key_hints(
        t,
        "settings-keys",
        &[(tr.up_down(), tr.sections_word()), (tr.tab(), tr.enters())],
    )
    .mt(space::S16)
    .px(space::S8);
    row()
        .key("settings")
        .w_full()
        .max_w(size::SECTIONS + space::S48 + size::SETTINGS_BODY)
        .py(space::S32)
        .gap(space::S48)
        .items_start()
        .child(
            col()
                .key("settings-sections")
                .w(size::SECTIONS)
                .min_w(size::SECTIONS)
                .child(page_title(t, tr))
                .child(sections(s, t, tr, false))
                .child(hints),
        )
        .child(body)
}

/// `.settings-narrow`: the title, the tabs and the body in the 640 column.
fn narrow_layout(s: &State, t: &Theme, tr: &T, body: El) -> El {
    col()
        .key("settings")
        .w_full()
        .max_w(size::CONTENT)
        .py(space::S24)
        .child(page_title(t, tr))
        .child(sections(s, t, tr, true).mb(space::S16))
        .child(body)
}

fn page_title(t: &Theme, tr: &T) -> El {
    text(tr.settings())
        .key("settings-title")
        .role("heading")
        .font(type_::TITLE)
        .color(t.text)
        .mb(space::S16)
}

fn name(tr: &T, sec: Section) -> &'static str {
    match sec {
        Section::Model => tr.section_model(),
        Section::Guidance => tr.section_guidance(),
        Section::GitHub => tr.section_github(),
        Section::Appearance => tr.section_appearance(),
        Section::Data => tr.section_data(),
    }
}

fn glyph(sec: Section) -> &'static rune::Icon {
    match sec {
        Section::Model => &icons::CPU,
        Section::Guidance => &icons::LINES,
        Section::GitHub => &icons::GITHUB,
        Section::Appearance => &icons::PANEL,
        Section::Data => &icons::DATABASE,
    }
}

/// The warning at the right of a section's row, with its name for the screen reader: GitHub while a
/// repository did not respond or `gh` cannot be used; Modelo with no program to use.
fn attention(s: &State, sec: Section, tr: &T) -> Option<String> {
    match sec {
        Section::GitHub => match &s.chat.shell.host {
            HostHealth::NoGh => Some(tr.no_gh_tag().into()),
            h if github::no_account(h) => Some(tr.no_account_tag().into()),
            HostHealth::Failed { failed, .. } if !failed.is_empty() => {
                Some(tr.repos_not_read(failed.len()))
            }
            _ => None,
        },
        Section::Guidance => (s.settings.guidance.status == crate::state::GuidanceStatus::NotSaved)
            .then(|| tr.guidance_not_saved().into()),
        Section::Model => {
            if matches!(s.chat.shell.health, ProviderHealth::LoggedOut { .. }) {
                return Some(tr.logged_out_tag().into());
            }
            let list = s.settings.installed.as_ref()?;
            (!list.iter().any(|i| i.found)).then(|| tr.none_installed().into())
        }
        Section::Appearance | Section::Data => None,
    }
}

/// The list of sections (`tabs`: the `.seg` row below 960): one Tab stop on the chosen one; the
/// arrows move the focus and the section follows it.
fn sections(s: &State, t: &Theme, tr: &T, tabs: bool) -> El {
    let chosen = s.settings.section;
    let items = Section::ALL.map(|sec| {
        let on = sec == chosen;
        let label = name(tr, sec);
        let attn = attention(s, sec, tr).map(|l| {
            icon(&icons::WARN, size::ICON)
                .color(t.danger_text)
                .key(format!("{}-attn", sec.key()))
                .label(l)
        });
        // An edit not saved yet, while another section is in view: a quiet dot, not an alarm.
        let unsaved = (!on
            && sec == Section::Guidance
            && s.settings.guidance.status == crate::state::GuidanceStatus::Changed)
            .then(|| {
                el().w(space::S8)
                    .h(space::S8)
                    .radius(radius::FULL)
                    .fill(t.text_muted)
                    .key(format!("{}-unsaved", sec.key()))
                    .label(tr.guidance_changed())
            });
        let r = row()
            .key(sec.key())
            .role("tab")
            .label(label)
            .a11y_selected(on)
            .focusable(true)
            .gap(space::S8)
            .items_center()
            // Five tabs share 720: in a tab, the warning takes the section icon's place.
            .children(
                (!(tabs && attn.is_some()))
                    .then(|| icon(glyph(sec), size::ICON).color(t.text_muted)),
            )
            .child(
                text(label)
                    .font(type_::SMALL)
                    .color(if on { t.text } else { t.text_muted })
                    .min_w(0.0)
                    .shrink()
                    .truncate(),
            );
        let r = if tabs {
            let r = r
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .px(space::S8)
                .center()
                .radius(radius::SM)
                .focus_ring(size::FOCUS_RING, 0.0, t.focus);
            if on {
                r.fill(t.surface).border(size::STROKE, t.border)
            } else {
                r.hover_fill(t.tint_hover)
            }
        } else {
            let r = r
                .h(size::ROW)
                .px(space::S8)
                .radius(radius::MD)
                .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
                .child(el().grow(1.0));
            if on {
                r.fill(t.tint_selected)
            } else {
                r.hover_fill(t.tint_hover).press_fill(t.tint_pressed)
            }
        };
        r.children(unsaved)
            .children(attn)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                choose_section(s, sec);
                tx.focus(sec.key(), false);
            })
    });
    let list = if tabs {
        row()
            .key("settings-tabs")
            .h(size::SEG)
            .padding(space::S4)
            .gap(space::S4)
            .fill(t.fill_1)
            .radius(radius::MD)
    } else {
        col().key("settings-list").gap(space::S4)
    };
    list.role("tablist")
        .label(tr.settings())
        .focus_group()
        .focus_group_axis(if tabs {
            FocusGroupAxis::Horizontal
        } else {
            FocusGroupAxis::Vertical
        })
        .focus_group_wrap(false)
        // Rune presses a tab when the arrows move onto it: no move handler needed.
        .focus_group_active(chosen.key())
        .children(items)
}

/// `.body`: the section's title (wide only: the tabs already name it), the failed read with
/// «Tentar de novo», and the chosen section.
fn body(s: &State, p: &SettingsScreen, t: &Theme, tr: &T, narrow: bool) -> El {
    let sec = s.settings.section;
    let mut c = col().key("settings-body").role("tabpanel");
    c = if narrow {
        c.w_full()
    } else {
        c.grow(1.0).min_w(0.0).max_w(size::SETTINGS_BODY).child(
            text(name(tr, sec))
                .key("settings-body-title")
                .role("heading")
                .font(type_::TITLE)
                .color(t.text)
                .mb(space::S16),
        )
    };
    if p.failed {
        c = c.child(
            error_row(
                t,
                "settings-error",
                tr.not_done(),
                text(tr.create_no_answer())
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                Some(
                    Button::new("settings-retry", tr.try_again())
                        .on_press(refresh)
                        .el(t),
                ),
            )
            .key("settings-error-row")
            .mb(space::S16),
        );
    }
    c.child(match sec {
        Section::Model => model::view(s, p.failed, t, tr),
        Section::Guidance => guidance::view(s, p.failed, t, tr, narrow),
        Section::GitHub => github::view(s, t, tr),
        Section::Appearance => appearance::view(s, t, tr),
        Section::Data => data::view(s, t, tr),
    })
}

/// A section's content: the explanation (`.lead`, 16 below) and what follows.
fn section(t: &Theme, key: &str, lead: &str) -> El {
    col().key(key).w_full().child(
        text(lead.to_owned())
            .key(format!("{key}-lead"))
            .font(type_::SMALL)
            .color(t.text_muted)
            .mb(space::S16)
            .wrap(),
    )
}

/// `.group-head`: the title in 13 strong over the rule and, at the end, `end`.
fn group_head(t: &Theme, key: &str, title: &str, end: Vec<El>) -> El {
    row()
        .key(key)
        .w_full()
        .min_h(size::CONTROL_SM)
        .items_center()
        .gap(space::S8)
        .pb(space::S8)
        .mb(space::S8)
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider)
        .child(
            text(title.to_owned())
                .key(format!("{key}-title"))
                .font(strong(type_::SMALL))
                .color(t.text),
        )
        .child(el().grow(1.0))
        .children(end)
}

/// `.settings .line`: 32 minimum height, wrapping; with `label`, the 128 label in gray.
fn line(t: &Theme, key: &str, label: Option<&str>) -> El {
    let l = row()
        .key(key)
        .w_full()
        .min_h(size::CONTROL)
        .items_center()
        .flex_wrap()
        // `gap: 8 16`: between the wrapped lines, 8; between the pieces, 16.
        .gaps(space::S8, space::S16);
    match label {
        Some(k) => l.child(
            text(k.to_owned())
                .key(format!("{key}-k"))
                .w(LABEL_W)
                .font(type_::SMALL)
                .color(t.text_muted),
        ),
        None => l,
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fixes;
#[cfg(test)]
mod tests_frame;
#[cfg(test)]
mod tests_loading;
#[cfg(test)]
mod tests_sections;
