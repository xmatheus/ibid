//! What every screen other than the error one shows: the sidebar (or the top strip, in the
//! narrow window), the model strip, the screen and the compose field, one for the window. Settings
//! and «Pendências» do not have the field: the page goes to the end of the window.

use rune::{Cx, El, col, row};

use super::{banner, composer, sidebar};
use crate::i18n::T;
use crate::state::{Screen, State};
use crate::theme::{Theme, size, space};

/// How many characters of the project name the field's hint shows: with the sentence, it fits on
/// one line of the field in the narrowest window (720).
const NAME_IN_HINT: usize = 40;

pub(crate) fn frame(s: &State, t: &Theme, tr: &T, cx: &mut Cx<State>, main: El) -> El {
    let chat = &s.chat;
    let narrow = s.narrow(cx.window_width());
    // The strip stands in for the sidebar's column: below 960, or with the sidebar the person hid
    // (then its button brings the column back in place and the content stays wide).
    let strip = s.sidebar_out(cx.window_width());
    let by_choice = strip && !narrow;
    // On a project page, the note goes tagged with it, and the field says so.
    // The screen reader hears the whole name; the hint cuts a long name to fit on one line.
    let (label, placeholder) = match &s.screen {
        Screen::Project(p) if !p.inbox() => {
            let name = p.stored_name();
            // shortcut: cuts by characters, not by measured width; change it if the
            // hint wraps.
            let short = if name.chars().count() > NAME_IN_HINT {
                format!(
                    "{}…",
                    name.chars().take(NAME_IN_HINT - 1).collect::<String>()
                )
            } else {
                name.to_owned()
            };
            (tr.write_in(name), tr.write_in(&short))
        }
        _ => (tr.placeholder().to_owned(), tr.placeholder().to_owned()),
    };
    // On a project page: the result of the note written on it and, with focus outside the
    // field, the line keys in place of the tagging ones.
    let (sent, hints) = match &s.screen {
        Screen::Project(p) => (
            super::project::sent::line(s, p, t, tr),
            super::project::hints(s, p, t, tr),
        ),
        _ => (None, None),
    };
    let settings = matches!(s.screen, Screen::Settings(_));
    let todo = matches!(s.screen, Screen::Todo(_));
    let no_field = settings || todo;
    let item_page = crate::screens::item::as_page(s);
    let width = crate::screens::width::content(&chat.shell);
    let room = crate::screens::width::room(s, cx.window_width());
    // Under the item as a page, the field takes the page's edges, not the reading column's.
    let page_fit = item_page.then(|| {
        let side = if strip { 0.0 } else { size::SIDEBAR };
        super::item::composer_fit(cx.window_width() - side)
    });
    let column = col()
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .children(strip.then(|| sidebar::topbar(t, tr, chat, by_choice)))
        // In settings, or with the first-run card in the chat, the setup strip
        // would repeat what is already on screen; over Modelo, which says it all with its own
        // «Tentar agora», no strip at all.
        .children(
            (!(settings && s.settings.section == crate::screens::settings::Section::Model))
                .then(|| {
                    banner::view(
                        chat,
                        t,
                        tr,
                        settings
                            || (matches!(s.screen, Screen::Chat) && s.settings.first_run.is_some()),
                        settings,
                    )
                })
                .flatten(),
        );
    // Below the strips: the content area, with the edges of its column over it.
    let body = col()
        .key("content-body")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        // The item as a page takes the content's place; the screen it came from stays mounted
        // but hidden, so it comes back as it was (scroll, rows read).
        .children(s.panel.as_ref().filter(|p| p.as_page).map(|p| {
            // Part 3 of the trash brief: the item as a page takes the whole content area, not
            // the adjustable reading column.
            let side = if strip { 0.0 } else { size::SIDEBAR };
            super::item::page(s, p, t, tr, cx.window_width() - side)
        }))
        .child(main.hidden(item_page))
        // Settings and «Pendências» have no field to carry a refusal (a project colour chosen from the sidebar):
        // the same failure piece, at the foot of the page.
        .children(
            chat.composer
                .send_error
                .as_ref()
                // Only the colour refusal (`Store`); a failed note send stays with its field.
                .filter(|e| no_field && **e == crate::state::SendError::Store)
                .map(|e| {
                    col()
                        .key("settings-send-error")
                        .px(space::S24)
                        .py(space::S8)
                        .child(composer::error(t, tr, e))
                }),
        )
        // «Pendências»: only the strip, at the foot of the page.
        .children(
            todo.then(|| {
                super::project::head::strip(s, t, tr).or_else(|| super::complete::strip(s, t, tr))
            })
            .flatten()
            .map(|l| {
                col()
                    .key("todo-foot")
                    .items_center()
                    .px(space::S24)
                    .py(space::S8)
                    .child(col().w_full().max_w(width).child(l))
            }),
        )
        .children((!no_field).then(|| {
            col()
                .items_center()
                .px(space::S24)
                .pt(space::S8)
                .pb(space::S16)
                .children(sent.map(|l| col().w_full().max_w(width).child(l)))
                .children(
                    super::project::head::strip(s, t, tr)
                        .or_else(|| super::complete::strip(s, t, tr))
                        .map(|l| col().w_full().max_w(width).child(l)),
                )
                .child({
                    let field = composer::view(
                        chat,
                        t,
                        tr,
                        cx,
                        (&label, &placeholder, hints),
                        super::model_menu::button(s, t, tr),
                        crate::screens::item::editing(s),
                    );
                    match page_fit {
                        Some((max, start)) => field.max_w(max).ml(start),
                        None => field,
                    }
                })
        }))
        .children(super::width::handles(s, t, tr, room, narrow));
    let column = column.child(body);
    // Files dropped anywhere in the window go to the field, where there is one.
    let mut frame = row().w_full().h_full();
    if !no_field {
        frame = frame
            .on_drop_files(crate::attach::dropped)
            .on_drop_hover(crate::attach::hover);
    }
    frame
        .children((!strip).then(|| sidebar::view(t, tr, s, false)))
        .child(column)
        // `.split`: the item panel, in the wide window, in a 384 column on the right.
        .children(
            s.panel
                .as_ref()
                .filter(|p| !narrow && !p.as_page)
                .map(|p| super::item::view(s, p, t, tr, false)),
        )
}
