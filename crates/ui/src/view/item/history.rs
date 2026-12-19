//! `.steps`: o histórico do item, do passo mais novo para o mais antigo — quando, o que
//! aconteceu e, embaixo, quem fez (você, o modelo ou a leitura do GitHub).

use ibid_core::item_page::{ItemPage, Step, Who};
use ibid_core::model::{ClaimKind, INBOX_NAME};
use rune::{El, col, row, text};

use super::{Days, heading};
use crate::i18n::{Reopened, T};
use crate::state::State;
use crate::theme::{Theme, size, space, type_};
use crate::view::parts::strong;

/// Com mais passos que isto, o título diz quantos.
const COUNT_OVER: usize = 5;

/// Os nomes de uma mudança de projeto (`"api, notas"`), com o projeto reservado pelo nome que a
/// pessoa vê.
fn names(tr: &T, joined: &str) -> String {
    joined
        .split(", ")
        .map(|n| if n == INBOX_NAME { tr.inbox() } else { n })
        .collect::<Vec<_>>()
        .join(tr.list_sep())
}

/// O que cada passo diz, na ordem de `steps` (do mais novo para o mais antigo). Um «desfeito» de
/// relação diz o que tirou: a conclusão, a troca ou a mudança de antes dele.
pub(super) fn whats(tr: &T, kind: ClaimKind, steps: &[Step]) -> Vec<String> {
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
                tr.step_completed(by.as_ref().map(|c| c.text.as_str()))
            }
            Step::Reopened => tr.step_reopened(last).into(),
            Step::Undone => tr.step_undone(kind),
            Step::Redone => tr.step_redone(kind),
            Step::Moved { from, to } => {
                last = Reopened::Move;
                tr.step_moved(&names(tr, from), &names(tr, to))
            }
            Step::HostClosed(i) => tr.closed_what(i, false),
        })
        .collect();
    out.reverse();
    out
}

fn who(tr: &T, w: &Who) -> String {
    match w {
        Who::Person => tr.who_you().into(),
        Who::Model { provider, model } => tr.via(provider, model),
        Who::HostRead => tr.who_host().into(),
    }
}

/// O título «Histórico» (com « · 8 passos» passando de cinco) e um passo por linha.
pub(super) fn view(s: &State, page: &ItemPage, t: &Theme, tr: &T) -> El {
    let days = Days::of(s);
    let n = page.steps.len();
    let what: Vec<Step> = page.steps.iter().map(|st| st.what.clone()).collect();
    let said = whats(tr, page.line.claim.kind, &what);
    let steps = page
        .steps
        .iter()
        .zip(said)
        .enumerate()
        .map(|(i, (st, said))| {
            let k = |p: &str| format!("item-step-{i}-{p}");
            let local = st.at.with_timezone(&days.tz);
            let when = if local.date_naive() == days.today {
                tr.time(local.time())
            } else {
                tr.date(local.date_naive(), days.today)
            };
            // O mais novo, em forte: o que vale agora.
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
                        .w(size::TIME),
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
                            text(who(tr, &st.who))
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
                // « · 8 passos», em cinza e sem peso, passando de cinco.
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
