//! «Criar à mão»: the name, the help that says how to tag the project in a note and, checked while
//! the person types, what prevents creating it.

use ibid_core::fold::fold;
use ibid_core::usecases::NameError;
use rune::{El, Tx, col, row, text, text_input};

use super::super::parts::{FieldLook, error_row, field_box, link};
use crate::i18n::T;
use crate::nav::{Dest, go};
use crate::screens::new_project::{NAME, NewProject, name_edited};
use crate::state::State;
use crate::theme::{Theme, space, type_};

pub(super) fn view(s: &State, n: &NewProject, t: &Theme, tr: &T) -> El {
    let busy = n.creating.is_some();
    let shown_error = matches!(
        n.name_error,
        Some(NameError::Invalid | NameError::Taken | NameError::Reserved)
    );
    let field = text_input(&n.name, type_::BODY)
        .key(NAME)
        .label(tr.name_label())
        .placeholder(tr.name_example(), t.text_placeholder)
        .color(if busy { t.text_muted } else { t.text })
        .w_full()
        .disabled(busy)
        .on_edit_opt(|s: &mut State| s.new_project.as_mut().map(|n| &mut n.name))
        .on_input_change(|s: &mut State, _: &mut Tx| name_edited(s));
    let field = row().w_full().child(field_box(
        t,
        "np-name-box",
        FieldLook {
            focused: n.name.focused && !busy,
            error: shown_error,
            disabled: busy,
            area: false,
        },
        field,
    ));
    let help = |line: String, error: bool| {
        text(line)
            .key("np-help")
            .font(type_::SMALL)
            .color(if error { t.danger_text } else { t.text_muted })
            .min_w(0.0)
            .shrink()
            .wrap()
    };
    let mut under = row()
        .key("np-help-row")
        .w_full()
        .min_h(type_::SMALL.line_height)
        .mt(space::S4)
        .gap(space::S8)
        .items_center()
        .flex_wrap();
    under = match &n.name_error {
        Some(NameError::Invalid) if n.typed().starts_with(['#', '@']) => {
            under.child(help(tr.name_no_marks().into(), true))
        }
        Some(NameError::Invalid) => under.child(help(tr.name_invalid().into(), true)),
        Some(NameError::Reserved) => under.child(help(tr.name_reserved().into(), true)),
        Some(NameError::Taken) => {
            // The project as it is stored, if the sidebar has it: the link leads to it.
            let typed = fold(n.typed());
            let found = s
                .chat
                .shell
                .projects
                .iter()
                .find(|p| fold(&p.name) == typed);
            let name = found.map_or(n.typed(), |p| p.name.as_str());
            under = under.child(help(tr.project_exists(name), true));
            match found {
                Some(p) => {
                    let id = p.id;
                    under.child(link(t, "np-go-to", tr.go_to(&p.name), false).on_press(
                        move |s: &mut State, tx: &mut Tx| {
                            s.new_project = None;
                            go(s, tx, Dest::Project(id));
                        },
                    ))
                }
                None => under,
            }
        }
        _ => under.child(help(
            n.tag()
                .map_or_else(|| tr.name_help().into(), |tag| tr.name_help_tag(&tag)),
            false,
        )),
    };
    let mut body = col()
        .key("np-by-hand")
        .w_full()
        .child(
            text(tr.name_label())
                .key("np-name-label")
                .font(type_::SMALL)
                .color(t.text)
                .mb(space::S4),
        )
        .child(field)
        .child(under);
    let why = match &n.name_error {
        Some(NameError::Store(_)) => Some(tr.create_no_answer()),
        _ if n.broke => Some(tr.internal_error()),
        _ => None,
    };
    if let Some(why) = why {
        body = body.child(
            error_row(
                t,
                "np-error",
                tr.not_created(),
                text(why)
                    .key("np-error-why")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                None,
            )
            .mt(space::S8),
        );
    }
    body
}
