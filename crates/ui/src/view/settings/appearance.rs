//! Settings › Appearance: where an item opens, «Ao lado» or «Em página», in the same `.seg` toggle
//! as the model (one Tab stop; ← → choose and apply at once). The help line under it becomes the
//! failure when the choice was not saved, in the same height. Below, the content column's width:
//! how to change it and «Restaurar o padrão», disabled at the default.

use ibid_core::usecases::{ItemOpening, ThemeChoice};
use rune::{El, Tx, col, row, text};

use super::super::parts::{Button, error_row, seg_option, segmented};
use super::section;
use crate::i18n::T;
use crate::screens::settings::{choose_item_opening, choose_theme};
use crate::state::State;
use crate::theme::{Theme, size, space, type_};
use crate::worker::Setting;

/// The key of a choice in the toggle.
pub(crate) fn opening_key(how: ItemOpening) -> &'static str {
    match how {
        ItemOpening::Beside => "opening-seg-beside",
        ItemOpening::Page => "opening-seg-page",
    }
}

pub(super) fn view(s: &State, t: &Theme, tr: &T) -> El {
    let now = s.chat.shell.item_opening;
    let opts = [ItemOpening::Beside, ItemOpening::Page].map(|how| {
        let label = match how {
            ItemOpening::Beside => tr.opening_beside(),
            ItemOpening::Page => tr.opening_page(),
        };
        seg_option(t, opening_key(how), label, how == now)
            .on_press(move |s: &mut State, tx: &mut Tx| choose_item_opening(s, tx, how))
    });
    let seg = segmented(
        t,
        "settings-opening-seg",
        tr.item_opening_label(),
        opening_key(now),
        size::SEG,
        opts.into(),
    )
    .w(size::TOGGLE);
    let under = if s.settings.failed == Some(Setting::ItemOpening) {
        error_row(
            t,
            "settings-opening-error",
            tr.setting_not_saved(),
            text(tr.create_no_answer())
                .font(type_::SMALL)
                .color(t.text_muted)
                .wrap(),
            None,
        )
        .key("settings-opening-applies")
    } else {
        text(tr.item_opening_applies())
            .key("settings-opening-applies")
            .font(type_::SMALL)
            .color(t.text_muted)
            .min_h(size::STATUS)
            .wrap()
    };
    section(t, "settings-appearance", tr.appearance_intro())
        .child(theme_field(s, t, tr))
        .child(
            col()
                .key("settings-opening-field")
                .mt(space::S24)
                .child(
                    text(tr.item_opening_label())
                        .key("settings-opening-label")
                        .font(type_::SMALL)
                        .color(t.text)
                        .mb(space::S4),
                )
                .child(seg)
                .child(under.mt(space::S4)),
        )
        .child(width_field(s, t, tr))
}

/// The key of a theme in its toggle.
pub(crate) fn theme_key(choice: ThemeChoice) -> &'static str {
    match choice {
        ThemeChoice::System => "theme-seg-system",
        ThemeChoice::Light => "theme-seg-light",
        ThemeChoice::Dark => "theme-seg-dark",
    }
}

/// «Tema»: «Sistema», «Claro» or «Escuro», in the same toggle as where items open; it applies at
/// once.
fn theme_field(s: &State, t: &Theme, tr: &T) -> El {
    let now = s.chat.shell.theme;
    let opts = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark].map(|choice| {
        let label = match choice {
            ThemeChoice::System => tr.theme_system(),
            ThemeChoice::Light => tr.theme_light(),
            ThemeChoice::Dark => tr.theme_dark(),
        };
        seg_option(t, theme_key(choice), label, choice == now)
            .on_press(move |s: &mut State, tx: &mut Tx| choose_theme(s, tx, choice))
    });
    col()
        .key("settings-theme-field")
        .child(
            text(tr.theme_label())
                .key("settings-theme-label")
                .font(type_::SMALL)
                .color(t.text)
                .mb(space::S4),
        )
        .child(
            segmented(
                t,
                "settings-theme-seg",
                tr.theme_label(),
                theme_key(now),
                size::SEG,
                opts.into(),
            )
            .w(size::TOGGLE),
        )
}

fn width_field(s: &State, t: &Theme, tr: &T) -> El {
    col()
        .key("settings-width-field")
        .mt(space::S24)
        .child(
            text(tr.content_width())
                .key("settings-width-label")
                .font(type_::SMALL)
                .color(t.text)
                .mb(space::S4),
        )
        .child(
            row()
                .items_center()
                .gap(space::S8)
                .child(
                    text(tr.content_width_how())
                        .key("settings-width-how")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(
                    Button::new("settings-width-restore", tr.restore_default())
                        .disabled(s.chat.shell.content_width.is_none())
                        .on_press(crate::screens::width::reset)
                        .el(t),
                ),
        )
}

#[cfg(test)]
mod tests {
    use ibid_core::testing::FixedClock;
    use ibid_core::usecases::ThemeChoice;

    use crate::testing::{TestBackend, click, el, settle, worker_rt};
    use crate::theme::theme;

    /// On a light system, «Escuro» darkens the window at once, is stored, and comes back after a
    /// restart; «Sistema» follows the system again.
    #[test]
    fn the_theme_applies_at_once_and_is_read_again_on_the_next_start() {
        use ibid_core::ports::Clock;
        let notes = crate::sample::board_09();
        let start = || {
            let clock = FixedClock::at(&notes.clock().now().to_rfc3339());
            crate::testing::started(worker_rt(
                notes.chat(),
                TestBackend::new(notes.shared(), clock, None),
            ))
        };
        let open = |rt: &mut rune::Runtime<crate::state::State>| {
            rt.update(|s, tx| {
                crate::nav::go(s, tx, crate::nav::Dest::Settings);
                crate::screens::settings::choose_section(
                    s,
                    crate::screens::settings::Section::Appearance,
                );
            });
            rt.frame(0.016);
        };
        let fill =
            |rt: &rune::Runtime<crate::state::State>| el(rt, "settings-theme-seg").fill.hex();
        let mut rt = start();
        open(&mut rt);
        assert_eq!(fill(&rt), theme(false).fill_1.hex(), "the light system's");
        click(&mut rt, "theme-seg-dark");
        // The colours ease from one theme to the other.
        rt.frame(1.0);
        rt.frame(0.016);
        assert_eq!(fill(&rt), theme(true).fill_1.hex(), "dark at once");
        assert!(
            rt.take_announcements()
                .iter()
                .any(|(a, _)| a == "Tema escuro")
        );
        settle(&mut rt, "guardado", |_| {
            pollster::block_on(ibid_core::usecases::theme_choice(&*notes.shared()))
                == Ok(ThemeChoice::Dark)
        });
        drop(rt);
        let mut rt = start();
        assert_eq!(
            rt.state.chat.shell.theme,
            ThemeChoice::Dark,
            "after a restart"
        );
        open(&mut rt);
        assert_eq!(fill(&rt), theme(true).fill_1.hex());
        click(&mut rt, "theme-seg-system");
        rt.frame(1.0);
        rt.frame(0.016);
        assert_eq!(fill(&rt), theme(false).fill_1.hex(), "the system's again");
    }
}
