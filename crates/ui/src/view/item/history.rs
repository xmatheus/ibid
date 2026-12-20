//! `.steps`: the item's history, from the newest step to the oldest — when, what
//! happened and, below, who did it (you, the model or the GitHub read).

use ibid_core::item_page::{ItemPage, Step, Who};
use ibid_core::model::{ClaimKind, INBOX_NAME, Message};
use rune::{El, col, row, text};

use super::{Days, heading};
use crate::i18n::{Reopened, T};
use crate::state::State;
use crate::theme::{Theme, size, space, type_};
use crate::view::parts::strong;

/// With more steps than this, the title says how many.
const COUNT_OVER: usize = 5;

/// The names of a project change (`"api, notas"`), with the reserved project replaced by the name
/// the person sees.
pub(super) fn names(tr: &T, joined: &str) -> String {
    joined
        .split(", ")
        .map(|n| if n == INBOX_NAME { tr.inbox() } else { n })
        .collect::<Vec<_>>()
        .join(tr.list_sep())
}

/// What each step says, in the order of `steps` (newest to oldest). An «undone» of a relation says
/// what it removed: the conclusion, the replacement or the move from before it. A conclusion by
/// another note quotes the words of the note (from `notes`), never those of the item it recorded.
pub(super) fn whats(tr: &T, kind: ClaimKind, steps: &[Step], notes: &[Message]) -> Vec<String> {
    let mut last = Reopened::Completion;
    let mut out: Vec<String> = steps
        .iter()
        .rev()
        .map(|w| match w {
            Step::Written => tr.step_written().into(),
            Step::Stored => tr.saved_as(kind),
            Step::Asked(q) => tr.step_asked(q),
            Step::Answered(a) => tr.step_answered(a),
            Step::Replaced(c) => tr.step_replaced(&c.text),
            Step::ReplacedBy(c) => {
                last = Reopened::Replacement;
                tr.step_replaced_by(kind, &c.text)
            }
            Step::Completed { by } => {
                last = Reopened::Completion;
                let note = by
                    .as_ref()
                    .and_then(|c| notes.iter().find(|m| m.id == c.message))
                    .map(|m| super::super::project::row::start_of(&m.text, 60));
                match (by, note) {
                    (None, _) => tr.step_completed(None),
                    (Some(_), Some(n)) => tr.step_completed(Some(&n)),
                    // The note did not come: without quoting words that are not
                    // its own.
                    (Some(_), None) => tr.completed_by_the_note().into(),
                }
            }
            Step::Reopened if last == crate::i18n::Reopened::Replacement => {
                tr.step_reactivated(kind)
            }
            Step::Reopened => tr.step_reopened(last).into(),
            Step::Undone => tr.step_undone(kind),
            Step::Redone => tr.step_redone(kind),
            Step::Moved { from, to } => {
                last = Reopened::Move;
                tr.step_moved(&names(tr, from), &names(tr, to))
            }
            Step::Edited { before } => {
                last = Reopened::Edit;
                tr.step_edited(kind, before)
            }
            Step::HostClosed(i) => tr.closed_what(i, false),
        })
        .collect();
    out.reverse();
    out
}

fn who(tr: &T, w: &Who, days: &Days) -> String {
    match w {
        Who::Person => tr.who_you().into(),
        Who::Model { provider, model } => tr.via(provider, model),
        Who::HostRead { read_at: None } => tr.who_host().into(),
        Who::HostRead { read_at: Some(at) } => {
            tr.who_host_at(at.with_timezone(&days.tz).naive_local(), days.today)
        }
    }
}

/// The title «Histórico» (with « · 8 passos» past five) and one step per line.
pub(super) fn view(s: &State, page: &ItemPage, t: &Theme, tr: &T) -> El {
    let days = Days::of(s);
    let n = page.steps.len();
    let what: Vec<Step> = page.steps.iter().map(|st| st.what.clone()).collect();
    let said = whats(tr, page.line.claim.kind, &what, &page.notes);
    let whens: Vec<String> = page
        .steps
        .iter()
        .map(|st| {
            let local = st.at.with_timezone(&days.tz);
            if local.date_naive() == days.today {
                tr.time(local.time())
            } else {
                tr.date(local.date_naive(), days.today)
            }
        })
        .collect();
    // The dates column is as wide as the widest («18/12/2026» in another year), the same in
    // all steps; never less than that of a time.
    let col_w = whens
        .iter()
        .map(|w| rune::text::measure(w, &[], type_::NUM, None).0.ceil())
        .fold(size::TIME, f32::max);
    let steps =
        page.steps
            .iter()
            .zip(said)
            .zip(whens)
            .enumerate()
            .map(|(i, ((st, said), when))| {
                let k = |p: &str| format!("item-step-{i}-{p}");
                // The newest, in strong: what holds now.
                let style = if i == 0 {
                    strong(type_::SMALL)
                } else {
                    type_::SMALL
                };
                row()
                    .key(format!("item-step-{i}"))
                    .role("listitem")
                    .py(space::S4)
                    .gap(space::S8)
                    .items_start()
                    .child(
                        text(when)
                            .key(k("when"))
                            .font(type_::NUM)
                            .color(t.text_muted)
                            .w(col_w)
                            .min_w(col_w),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(
                                text(said)
                                    .key(k("what"))
                                    .font(style)
                                    .color(t.text)
                                    .wrap_anywhere(),
                            )
                            .child(
                                text(who(tr, &st.who, &days))
                                    .key(k("who"))
                                    .font(type_::SMALL)
                                    .color(t.text_muted)
                                    .wrap_anywhere(),
                            ),
                    )
            });
    col()
        .key("item-history")
        .child(
            row()
                .items_baseline()
                .child(heading(t, "item-history-title", tr.history().to_owned()))
                // « · 8 passos», in gray and without weight, past five.
                .children((n > COUNT_OVER).then(|| {
                    text(tr.steps_n(n))
                        .key("item-history-count")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                })),
        )
        .child(
            col()
                .key("item-steps")
                .role("list")
                .label(tr.history())
                .children(steps),
        )
}
