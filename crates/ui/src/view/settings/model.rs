//! Settings › Model: the program that organizes (one per line, found or not, each with its mark),
//! the model as a toggle and, when the organizer is not ready, why and what to do.

use ibid_providers::{Installed, ProviderKind, kind_named, known_models};
use rune::{El, FocusGroupAxis, col, el, icon, row, text};

use super::super::parts::{
    Button, Prompt, Tag, command_copy, error_row, icon_button_with, spinner, tag, with_commands,
};
use super::{group_head, section};
use crate::health::ProviderHealth;
use crate::i18n::T;
use crate::icons;
use crate::screens::settings::{MenuFrom, choose_model, choose_provider, look_again, toggle_menu};
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};

/// What the model menu hangs from in the settings.
pub(crate) const MODEL_BUTTON: &str = "settings-model-button";

/// Each program's own mark; one with no mark gets the neutral terminal (a new kind must choose).
pub(super) fn mark(kind: ProviderKind) -> &'static rune::Icon {
    match kind {
        ProviderKind::Claude => &icons::CLAUDE,
        ProviderKind::OpenCode => &icons::OPENCODE,
        ProviderKind::Cursor => &icons::CURSOR,
        ProviderKind::Antigravity => &icons::ANTIGRAVITY,
    }
}

/// `failed`: reading the settings did not work (the body says so at the top, with «Tentar de
/// novo»).
pub(super) fn view(s: &State, failed: bool, t: &Theme, tr: &T) -> El {
    let set = &s.settings;
    let saved = set.data.as_ref().and_then(|d| d.provider.as_deref());
    let mut sec = section(t, "settings-model", tr.model_intro());
    // Without the settings read, the list would not say which one is saved: it waits for them
    // (unless the read did not work, and then the body says so at the top).
    let reading = set.data.is_none() && !failed;
    match (&set.installed, reading) {
        (None, _) | (Some(_), true) => {
            // The stored program and model, as they are stored, while searching.
            let chosen = set.data.as_ref().and_then(|d| {
                let p = d.provider.as_deref()?;
                Some(format!(
                    "{}{}{}",
                    tr.program_name(p),
                    tr.meta_sep(),
                    tr.model_name(d.model_now())
                ))
            });
            let says = if set.installed.is_none() {
                tr.looking_programs()
            } else {
                tr.reading_saved()
            };
            sec = sec
                .child(group_head(t, "programs-head", tr.program_head(), vec![]))
                .child(
                    row()
                        .key("programs-wait")
                        .min_h(size::ROW)
                        .gaps(space::S4, space::S16)
                        .items_center()
                        .flex_wrap()
                        .children(chosen.map(|c| {
                            text(c)
                                .key("programs-saved")
                                .font(type_::BODY)
                                .color(t.text)
                        }))
                        .child(
                            row()
                                .key("programs-looking")
                                .gap(space::S8)
                                .items_center()
                                .child(spinner(t, "programs-spin"))
                                .child(text(says).font(type_::SMALL).color(t.text_muted)),
                        ),
                );
        }
        (Some(list), false) => {
            // «Verificar de novo» at the end of the head; while searching, its own icon turns, in
            // the same box. Stays focusable while searching: a second press is ignored.
            // Owner's call: the icon alone; the name is in the label and in the tooltip.
            let turning = crate::screens::settings::turning(set);
            let glyph = if turning {
                spinner(t, "look-again-ring")
            } else {
                icon(&icons::REFRESH, size::ICON)
                    .key("look-again-icon")
                    .color(t.text_muted)
            };
            let again = icon_button_with(t, "look-again", glyph, tr.look_again())
                .busy(turning)
                .help(tr.look_again())
                .on_press(look_again);
            let rows = list.iter().map(|i| program(t, tr, i, saved));
            sec = sec
                .child(group_head(
                    t,
                    "programs-head",
                    tr.program_head(),
                    vec![again],
                ))
                .child(
                    col()
                        .key("programs")
                        .role("radiogroup")
                        .label(tr.section_model())
                        .focus_group()
                        .children(rows),
                );
            if !list.iter().any(|i| i.found) {
                sec = sec.child(
                    row()
                        .key("programs-none")
                        .mt(space::S8)
                        .gap(space::S8)
                        .items_center()
                        .flex_wrap()
                        .child(tag(
                            t,
                            Tag::Warn,
                            "programs-none-tag",
                            tr.none_installed().into(),
                        ))
                        .child(
                            text(tr.none_installed_body())
                                .font(type_::SMALL)
                                .color(t.text_muted)
                                .min_w(0.0)
                                .shrink()
                                .wrap(),
                        ),
                );
            }
        }
    }
    if set.failed.is_some() {
        sec = sec.child(
            error_row(
                t,
                "settings-model-failed",
                tr.setting_not_saved(),
                text(tr.create_no_answer())
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                None,
            )
            .key("settings-model-failed-row")
            .mt(space::S8),
        );
    }
    if let Some(h) = health(s, t, tr) {
        sec = sec.child(h);
    }
    // The toggle only with the settings read and the list in view: before that, the waiting row
    // already says what is stored.
    if set.installed.is_some() {
        sec = sec.children(toggle(s, t, tr));
    }
    sec
}

/// `.ffield` with the `.seg` toggle: «Modelo do {programa}», the stored program's models (one Tab
/// stop; ← → choose and apply at once) and the help line. A program whose models depend on the
/// account has too many for a toggle: a button with the model in use opens the menu that filters
/// them.
fn toggle(s: &State, t: &Theme, tr: &T) -> Option<El> {
    let data = s.settings.data.as_ref()?;
    let p = data.provider.as_deref()?;
    // In the provider's order (from the smallest to the largest).
    let Some(names) = known_models(kind_named(p)?) else {
        let open = Button::new(MODEL_BUTTON, tr.model_name(data.model_now()))
            .trailing(&icons::CHEVRON_DOWN)
            .pressed(s.settings.model_menu == Some(MenuFrom::Settings))
            .on_press(|s: &mut State| toggle_menu(s, MenuFrom::Settings))
            .el(t);
        return Some(model_field(t, tr, p, row().child(open)));
    };
    let now = data.model_now().to_owned();
    let opts = names.into_iter().map(|m| {
        let on = m == now;
        let label = tr.model_name(&m).to_owned();
        let o = row()
            .key(format!("model-seg-{m}"))
            .role("radio")
            .label(label.clone())
            .checked(on)
            .focusable(true)
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .px(space::S8)
            .center()
            .radius(radius::SM)
            .focus_ring(size::FOCUS_RING, 0.0, t.focus)
            .child(
                text(label.clone())
                    .key(format!("model-label-{m}"))
                    .font(type_::SMALL)
                    .color(if on { t.text } else { t.text_muted })
                    .truncate()
                    .help_when_truncated(label),
            );
        let o = if on {
            o.fill(t.surface).border(size::STROKE, t.border)
        } else {
            o.hover_fill(t.tint_hover)
        };
        o.on_press(move |s: &mut State| choose_model(s, &m))
    });
    let seg = row()
        .key("settings-model-seg")
        .role("radiogroup")
        .label(tr.model_of(p))
        .w(size::TOGGLE)
        .min_w(0.0)
        .shrink()
        .h(size::SEG)
        .padding(space::S4)
        .gap(space::S4)
        .fill(t.fill_1)
        .radius(radius::MD)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Horizontal)
        .focus_group_wrap(false)
        // Rune presses a radio when the arrows move onto it: no move handler needed.
        .focus_group_active(format!("model-seg-{now}"))
        .children(opts);
    Some(model_field(t, tr, p, seg))
}

/// The label, `choice` and when a change applies.
fn model_field(t: &Theme, tr: &T, p: &str, choice: El) -> El {
    col()
        .key("settings-model-field")
        .mt(space::S24)
        .child(
            text(tr.model_of(p))
                .key("settings-model-label")
                .font(type_::SMALL)
                .color(t.text)
                .mb(space::S4),
        )
        .child(choice)
        .child(
            text(tr.model_applies())
                .key("settings-model-applies")
                .font(type_::SMALL)
                .color(t.text_muted)
                .mt(space::S4)
                .wrap(),
        )
}

/// One row per program (`.item.prog`): the option button, the mark in a fixed slot, the name and, in
/// gray, whether it is installed. Only what was found may be chosen.
fn program(t: &Theme, tr: &T, i: &Installed, saved: Option<&str>) -> El {
    let name = i.kind.name();
    let on = saved == Some(name);
    let usable = i.found;
    let key = format!("program-{name}");
    let product = tr.program_name(name).to_owned();
    // `.check.radio`: 16, round; on, the dot in the middle.
    let mut dot = row()
        .key(format!("{key}-radio"))
        .w(size::ICON)
        .h(size::ICON)
        .mt(space::S4)
        .radius(radius::FULL)
        .center();
    dot = match (on, usable) {
        (true, _) => dot
            .fill(t.primary)
            .child(el().w(6.0).h(6.0).radius(radius::FULL).fill(t.on_primary)),
        (false, true) => dot.fill(t.surface).border(size::STROKE, t.border_hover),
        (false, false) => dot.fill(t.fill_2).border(size::STROKE, t.divider),
    };
    let ink = if usable { t.text } else { t.text_muted };
    let glyph = icon(mark(i.kind), size::ICON)
        .key(format!("{key}-mark"))
        .color(ink)
        .mt(space::S4)
        .a11y_hidden();
    let tx = col().grow(1.0).min_w(0.0).child(
        text(product.clone())
            .key(format!("{key}-name"))
            .font(type_::BODY)
            .color(ink),
    );
    let meta = if i.found {
        tr.installed_v(i.version.as_deref())
    } else {
        tr.not_installed().to_owned()
    };
    let item = row()
        .key(key.clone())
        .role("radio")
        .label(product)
        .checked(on)
        // `.item { margin: 0 -8px }`: the option button aligned with the title.
        .mx(-space::S8)
        .min_h(size::ROW)
        .px(space::S8)
        .py(space::S4)
        .radius(radius::MD)
        .gap(space::S8)
        .items_start()
        .child(dot)
        .child(glyph)
        .child(tx)
        .child(
            text(meta)
                .key(format!("{key}-meta"))
                .font(type_::META)
                .color(t.text_muted)
                .max_w(size::CONTENT * size::ITEM_META)
                .truncate(),
        );
    if !usable {
        return item.disabled(true);
    }
    let kind_name = name;
    item.focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, 0.0, t.focus)
        .hover_fill(t.tint_hover)
        .on_press(move |s: &mut State| choose_provider(s, kind_name))
}

/// The organizer is not ready: the strip's sentence and, when known, what to do. Commands
/// that run outside ibid (Claude Code's login) go in a block to copy.
/// The list is read and none of its programs can be used: «Nenhum instalado» is on show.
fn no_program_to_use(s: &State) -> bool {
    s.settings
        .installed
        .as_ref()
        .is_some_and(|l| !l.iter().any(|i| i.found))
}

/// The command that logs in, for the programs that have one.
fn login_command(provider: &str) -> Option<&'static str> {
    match kind_named(provider)? {
        ProviderKind::Claude => None,
        ProviderKind::OpenCode => Some("opencode auth login"),
        ProviderKind::Cursor => Some("cursor-agent login"),
        ProviderKind::Antigravity => Some("agy login"),
    }
}

fn health(s: &State, t: &Theme, tr: &T) -> Option<El> {
    let h = &s.chat.shell.health;
    let provider = s.chat.shell.provider.as_deref().or(s
        .settings
        .data
        .as_ref()
        .and_then(|d| d.provider.as_deref()));
    let small = |key: &str, sentence: String| {
        text(sentence)
            .key(key)
            .font(type_::SMALL)
            .color(t.text_muted)
            .wrap()
    };
    let copied = s.copied.as_ref();
    let body = match h {
        ProviderHealth::Ready => return None,
        // The program list above settles it: with none to use, its own line says it already.
        ProviderHealth::NotConfigured if no_program_to_use(s) => return None,
        ProviderHealth::NotConfigured => col().child(small(
            "model-health-text",
            tr.banner_not_configured().into(),
        )),
        ProviderHealth::Missing { provider } => col()
            .gap(space::S4)
            .child(small("model-health-text", tr.banner_missing(provider)))
            .child(small("model-health-hint", tr.missing_hint(provider))),
        ProviderHealth::LoggedOut { .. } => {
            let mut c = col()
                .gap(space::S8)
                .child(small("model-health-text", tr.banner_logged_out(provider)));
            // As the CLI says: `claude` and, inside it, `/login`; the others have a command.
            if provider == Some(ProviderKind::Claude.name()) {
                c = c
                    .child(
                        with_commands(tr.login_steps())
                            .key("model-health-hint")
                            .font(type_::SMALL)
                            .color(t.text_muted)
                            .wrap(),
                    )
                    .child(command_copy(
                        t,
                        tr,
                        copied,
                        "login-program",
                        "claude",
                        Prompt::Shell,
                    ))
                    .child(command_copy(
                        t,
                        tr,
                        copied,
                        "login-inside",
                        "/login",
                        Prompt::Program,
                    ));
            } else if let Some(cmd) = provider.and_then(login_command) {
                c = c
                    .child(small("model-health-hint", tr.login_command().into()))
                    .child(command_copy(
                        t,
                        tr,
                        copied,
                        "login-program",
                        cmd,
                        Prompt::Shell,
                    ));
            }
            c
        }
        ProviderHealth::Offline { .. } => {
            col().child(small("model-health-text", tr.banner_offline().into()))
        }
        ProviderHealth::NoAnswer { .. } => {
            col().child(small("model-health-text", tr.banner_no_answer().into()))
        }
    };
    // The strip is not drawn over this section: its «Tentar agora» comes here.
    let body = if h.down_since().is_some() {
        let shell = &s.chat.shell;
        // What the last «Tentar agora» found, as the strip says it.
        let retried = shell.retried_at.map(|at| {
            small(
                "model-health-retried",
                tr.retried(at.with_timezone(&shell.tz).time(), h),
            )
        });
        body.children(retried).child(
            row().child(
                Button::new("model-health-retry", tr.try_now())
                    .disabled(shell.retrying.is_some())
                    .on_press(crate::view::banner::try_now)
                    .el(t),
            ),
        )
    } else {
        body
    };
    let (ic, ink) = match h {
        ProviderHealth::Offline { .. } | ProviderHealth::NoAnswer { .. } => {
            (&icons::OFFLINE, t.text_muted)
        }
        _ => (&icons::WARN, t.warn_text),
    };
    Some(
        row()
            .key("model-health")
            .mt(space::S8)
            .gap(space::S8)
            .items_start()
            // The icon in the middle of the sentence's first line (20).
            .child(
                row()
                    .h(type_::SMALL.line_height)
                    .items_center()
                    .child(icon(ic, size::ICON).color(ink)),
            )
            .child(body.grow(1.0).min_w(0.0)),
    )
}
