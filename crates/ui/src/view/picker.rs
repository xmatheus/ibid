//! The project list that moves an item (board `chat/09`, first half): a 320 `.popup.is-floating`,
//! under the row's link (above, with no room below), the filter at the top, the rows and the keys
//! in the foot. And, on the item's row, the link, the 8 s «Desfazer» and the «Não movido» line.

use ibid_core::card::{Card, CardLine};
use ibid_core::fold::fold;
use ibid_core::model::INBOX_NAME;
use ibid_core::state::Standing;
use rune::{Align, El, ScrollSpec, Side, Tx, col, icon, row, text, text_input};

use super::actions::{busy, store_why};
use super::parts::{Button, error_row, key_hints, link};
use super::popup::{option, option_with};
use crate::i18n::T;
use crate::icons;
use crate::screens::picker::{self, Moved, Picker, Row, Step, Took, link_key, undo_key};
use crate::state::{Chat, SendError, State};
use crate::theme::{Theme, radius, shadow, size, space, type_};
use crate::worker::{Job, JobError, MoveTo};
use ibid_core::usecases::{ItemError, MoveError, NameError};

/// The name of a project as the person sees it: the reserved one is "Notas sem projeto".
fn shown<'a>(tr: &T, name: &'a str) -> &'a str {
    if name == INBOX_NAME { tr.inbox() } else { name }
}

/// The open list.
pub(crate) fn view(s: &State, p: &Picker, t: &Theme, tr: &T) -> El {
    let all = picker::rows(p, &s.chat.shell, tr);
    let selected = p.selected.min(all.len().saturating_sub(1));
    let mut list = col()
        .key("picker-list")
        .role("listbox")
        .label(tr.picker_list())
        .w_full()
        .min_h(0.0)
        .shrink()
        .max_h(size::POPUP_LIST)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(space::S32);
    for (i, r) in all.iter().enumerate() {
        list = list.child(opt(s, r, i, i == selected, t, tr));
    }
    let mut body = col().padding(space::S4).min_h(0.0).shrink();
    let (enter, esc) = match &p.step {
        Step::From { choices } => {
            let names: Vec<&str> = choices.iter().map(|(_, n)| shown(tr, n)).collect();
            body = body.child(
                text(tr.leaves_which(&names))
                    .key("picker-question")
                    .font(type_::SMALL)
                    .color(t.text)
                    .wrap()
                    .padding(space::S8),
            );
            (tr.hint_continue(), tr.hint_closes())
        }
        Step::To { from } => {
            if p.places.len() > 1 {
                // `.popup .sec`, with the project name as it is stored (no uppercase).
                body = body.child(
                    text(tr.leaves_and_goes(shown(tr, &from.1)))
                        .key("picker-section")
                        .font(type_::GROUP)
                        .color(t.text_muted)
                        .wrap()
                        .px(space::S8)
                        .pt(space::S8)
                        .pb(space::S4),
                );
            }
            let q = p.filter.text.trim();
            let note = match all.as_slice() {
                [Row::Create(q)] => Some(tr.no_project_with(q)),
                // Only the project it leaves has that name: it is left out of the list.
                [] if !q.is_empty() && fold(&from.1) == fold(q) => {
                    Some(tr.already_leaves(shown(tr, &from.1)))
                }
                _ => None,
            };
            if let Some(note) = note {
                body = body.child(
                    text(note)
                        .key("picker-note")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .wrap()
                        .padding(space::S8),
                );
            }
            let back = if p.places.len() > 1 {
                tr.hint_back()
            } else {
                tr.hint_closes()
            };
            (tr.hint_move(), back)
        }
    };
    let hints = key_hints(
        t,
        "picker-hint",
        &[
            (tr.up_down(), tr.hint_choose()),
            (tr.enter(), enter),
            (tr.esc(), esc),
        ],
    );
    let anchor = anchor(&s.chat, p);
    let mut popup = col()
        .key("picker")
        .label(tr.picker_list())
        .w(size::POPUP)
        .anchored_fit(anchor.clone(), Side::Bottom, Align::End, space::S4)
        .modal_tx(true, |s: &mut State, _: &mut Tx| s.picker = None)
        .focus_return(anchor)
        // Clicking a row does not take focus from the filter.
        .preserve_focus_on_press(true)
        .focusable(matches!(p.step, Step::From { .. }))
        .radius(radius::LG)
        .clip_rounded(radius::LG)
        .fill(t.surface)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::STRONG_Y, shadow::STRONG_BLUR, t.shadow_strong);
    if let Step::To { .. } = p.step {
        popup = popup.child(filter(p, t, tr));
    }
    popup.child(body.child(list)).child(
        row()
            .border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider)
            .pt(space::S8)
            .pb(space::S4)
            .pl(space::S8 + space::S4)
            .pr(space::S8)
            .child(hints),
    )
}

/// What the list hangs from: the row's link; if another note changed the item with the list open
/// (the link vanished), its message, so the list stays in view and Enter says what happened.
fn anchor(chat: &Chat, p: &Picker) -> String {
    let link = chat
        .stream
        .cards
        .iter()
        .find(|c| c.message.id == p.message)
        .is_some_and(|c| {
            !c.undone
                && super::result::shown_lines(c)
                    .iter()
                    .any(|l| l.claim.id == p.claim && l.standing == Standing::Current)
        });
    if link {
        p.anchor.clone()
    } else {
        format!("msg-{}", p.message.0)
    }
}

/// `.popup .filter`: the magnifier and the field, 32 high, with the line below.
fn filter(p: &Picker, t: &Theme, tr: &T) -> El {
    let field = text_input(&p.filter, type_::BODY)
        .key("picker-filter")
        .label(tr.filter_projects())
        .placeholder(tr.filter_projects(), t.text_placeholder)
        .color(t.text)
        .grow(1.0)
        .min_w(0.0)
        .on_edit_opt(|s: &mut State| s.picker.as_mut().map(|p| &mut p.filter))
        .on_input_change(|s: &mut State, _: &mut Tx| picker::filtered(s));
    row()
        .key("picker-filter-row")
        .h(size::CONTROL)
        .px(space::S8)
        .gap(space::S8)
        .items_center()
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider)
        .child(icon(&icons::SEARCH, size::ICON).color(t.text_muted))
        .child(field)
}

/// `.popup .opt`: the icon, the name and, where the item already is, a quiet «já está aqui» at the
/// end.
fn opt(s: &State, r: &Row, i: usize, selected: bool, t: &Theme, tr: &T) -> El {
    let muted = t.text_muted;
    let o = match r {
        Row::Inbox { .. } => option(t, &icons::INBOX, muted, tr.inbox(), None, false),
        Row::Project { id, name, .. } => {
            let glyph = super::color::glyph(s, t, tr, *id, size::ICON);
            option_with(t, glyph, shown(tr, name), None, false)
        }
        Row::Create(q) => option(
            t,
            &icons::PLUS,
            muted,
            &tr.create_project(q),
            Some(tr.enter().to_owned()),
            false,
        ),
    };
    let o = o
        .key(format!("picker-opt-{i}"))
        .role("option")
        .a11y_selected(selected);
    if !r.open() {
        let here = tr.already_here();
        return o.disabled(true).child(
            row()
                .key(format!("picker-here-{i}"))
                .gap(space::S4)
                .items_center()
                .child(icon(&icons::CHECK, size::ICON).color(muted))
                .child(text(here).font(type_::HINT).color(muted)),
        );
    }
    let o = if selected {
        o.fill(t.tint_selected)
    } else {
        o.hover_fill(t.tint_hover)
    };
    o.on_press(move |s: &mut State, tx: &mut Tx| picker::choose(s, tx, i))
}

/// What goes at the end of an open card row's head: «escolher projeto» (the item only in
/// "Notas sem projeto") or «Mover»; in the 8 s after moving, «Desfazer». Nothing on a pending,
/// replaced, concluded or undone item.
pub(crate) fn line_control(
    chat: &Chat,
    card: &Card,
    line: &CardLine,
    moved: Option<&Moved>,
    t: &Theme,
    tr: &T,
) -> Option<El> {
    if card.undone || line.standing != Standing::Current || line.project_ids.is_empty() {
        return None;
    }
    let msg = card.message.id;
    let id = line.claim.id;
    if moved.is_some_and(|m| m.now == id && matches!(m.what, Took::Move | Took::Edit)) {
        return Some(
            Button::new(&undo_key(id, msg), tr.undo())
                .disabled(busy(chat, msg))
                .on_press(move |s: &mut State| picker::undo(s, msg, id))
                .el(t),
        );
    }
    let homeless = line.projects.iter().all(|p| p == INBOX_NAME);
    let label = if homeless {
        tr.choose_project()
    } else {
        tr.move_item()
    };
    let key = link_key(id, msg);
    // «Mover» repeated on every item is noise: it keeps its place and shows with the pointer or
    // the focus on the item. «escolher projeto» asks for something, so it always shows.
    let at = Some((msg, id));
    let shown = homeless || chat.stream.pointed == at || chat.stream.focused_item == at;
    let line = line.clone();
    Some(
        link(t, &key.clone(), label.into(), busy(chat, msg))
            .label(tr.with_item(label, &line.claim.text))
            .opacity(if shown { 1.0 } else { 0.0 })
            .on_press(move |s: &mut State, tx: &mut Tx| picker::open(s, tx, &line, &key)),
    )
}

/// The «Não movido» line (or «Não desfeita», of the 8 s «Desfazer») under the item whose request
/// did not work, with the why and, when trying again may work, «Tentar de novo».
pub(crate) fn line_error(
    chat: &Chat,
    card: &Card,
    line: &CardLine,
    t: &Theme,
    tr: &T,
) -> Option<El> {
    let (job, e) = chat.stream.card_errors.get(&card.message.id)?;
    let id = line.claim.id;
    let (tag, why, retry) = match (job, e) {
        (Job::Move { claim, .. }, _) if *claim == id => {
            let (tag, why) = not_moved(chat, job, e, tr);
            let again = matches!(e, JobError::Move(MoveError::Store(_)) | JobError::Panicked);
            (tag, why, again)
        }
        (Job::UndoItem(now), _) if *now == id => {
            let again = matches!(e, JobError::Item(ItemError::Store(_)) | JobError::Panicked);
            (tr.item_not_undone(), not_undone(line, e, tr), again)
        }
        _ => return None,
    };
    let msg = card.message.id;
    let k = |part: &str| format!("{part}-{}-{}", id.0, msg.0);
    let retry = retry.then(|| {
        let job = job.clone();
        Button::new(&k("move-retry"), tr.try_again())
            .on_press(move |s: &mut State| picker::retry(s, msg, &job))
            .el(t)
    });
    Some(
        error_row(
            t,
            &k("move-error"),
            tag,
            text(why)
                .key(k("move-error-why"))
                .font(type_::SMALL)
                .color(t.text_muted)
                .wrap(),
            retry,
        )
        .mt(space::S4),
    )
}

/// Why the item was not moved: the label and the sentence. With «Criar o projeto», if the project
/// was created and only the move failed, the sentence says both things.
pub(crate) fn not_moved<'a>(chat: &Chat, job: &Job, e: &JobError, tr: &'a T) -> (&'a str, String) {
    let Job::Move { claim, from, to } = job else {
        return (tr.not_done(), tr.internal_error().into());
    };
    // The sidebar's name first: a card keeps a merged project's old name beside the survivor's id.
    let still = || {
        let name = chat
            .shell
            .projects
            .iter()
            .find(|p| p.id == *from)
            .map(|p| p.name.clone())
            .or_else(|| {
                chat.stream
                    .cards
                    .iter()
                    .flat_map(|c| c.lines.iter())
                    .find(|l| l.claim.id == *claim)
                    .and_then(|l| {
                        l.project_ids
                            .iter()
                            .position(|p| p == from)
                            .map(|i| l.projects[i].clone())
                    })
            })
            .unwrap_or_default();
        tr.still_in(shown(tr, &name))
    };
    // The «Novo projeto» dialog's sentence for a taken name, with the name.
    if let (JobError::Project(NameError::Taken), MoveTo::New(name)) = (e, to) {
        return (tr.not_moved(), tr.project_exists(name.trim()));
    }
    let why = match e {
        JobError::Project(n) => {
            let (what, why) = super::composer::error_parts(tr, &SendError::Project(n.clone()));
            return (what, why.into());
        }
        JobError::Move(MoveError::Store(_)) => still(),
        JobError::Move(MoveError::Excluded) => tr.project_in_deleted().into(),
        JobError::Move(_) => tr.item_changed().into(),
        _ => tr.internal_error().into(),
    };
    let why = match to {
        MoveTo::New(name) if matches!(e, JobError::Move(_)) => {
            format!("{}; {why}", tr.project_created(name.trim()))
        }
        _ => why,
    };
    (tr.not_moved(), why)
}

/// Why the 8 s «Desfazer» did not work, in the undo sentences that already exist.
pub(crate) fn not_undone(line: &CardLine, e: &JobError, tr: &T) -> String {
    match e {
        JobError::Item(ItemError::Blocked { .. }) => match line.standing {
            Standing::ConcludedBy(_) => tr.undo_blocked(line.claim.kind, true),
            Standing::SupersededBy(_) => tr.undo_blocked(line.claim.kind, false),
            _ => tr.undo_blocked_any().into(),
        },
        JobError::Item(ItemError::AwaitingAnswer) => tr.undo_awaits_answer().into(),
        JobError::Item(ItemError::Store(e)) => store_why(tr, e).into(),
        JobError::Item(_) => tr.nothing_to_undo().into(),
        _ => tr.internal_error().into(),
    }
}

#[cfg(test)]
mod tests {
    use ibid_core::ids::ClaimId;
    use ibid_core::ports::StoreError;
    use ibid_core::usecases::MoveError;
    use rune::{Key, Mods, Runtime};

    use crate::sample::board_09;
    use crate::screens::picker::{self, Step, UNDO_FOR};
    use crate::state::State;
    use crate::testing::{
        CTRL, chat_of, chat_rt, click, el, press, settle, text_of, typ, with_model,
    };
    use crate::worker::{Event, Job, JobError, MoveTo, Seq, Worker};

    fn focused(rt: &Runtime<State>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
    }

    /// The text item `text` in the loaded cards.
    fn claim(rt: &Runtime<State>, text: &str) -> ClaimId {
        chat_of(rt)
            .stream
            .cards
            .iter()
            .flat_map(|c| &c.lines)
            .rfind(|l| l.claim.text == text)
            .unwrap_or_else(|| panic!("without the item {text}"))
            .claim
            .id
    }

    /// The note of item `id` in the loaded cards.
    fn message_of(rt: &Runtime<State>, id: ClaimId) -> ibid_core::ids::MessageId {
        chat_of(rt)
            .stream
            .cards
            .iter()
            .find(|c| c.lines.iter().any(|l| l.claim.id == id))
            .expect("the item's card")
            .message
            .id
    }

    fn link_key(rt: &Runtime<State>, id: ClaimId) -> String {
        picker::link_key(id, message_of(rt, id))
    }

    fn undo_key(rt: &Runtime<State>, id: ClaimId) -> String {
        picker::undo_key(id, message_of(rt, id))
    }

    /// A piece of item `id`'s error line: `move-error`, `move-error-why`, `move-retry`.
    fn part(rt: &Runtime<State>, part: &str, id: ClaimId) -> String {
        format!("{part}-{}-{}", id.0, message_of(rt, id).0)
    }

    const DOMAIN: &str = "Renovar o domínio da cooperativa no registro.br";
    const TWO: &str = "Autenticação via gh CLI";

    /// What the list on an item of the newest note asked the worker.
    fn idle(rt: &mut Runtime<State>) -> std::sync::mpsc::Receiver<(Seq, Job)> {
        let (worker, inbox) = Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        inbox
    }

    fn moves(inbox: &std::sync::mpsc::Receiver<(Seq, Job)>) -> Vec<(Seq, Job)> {
        inbox
            .try_iter()
            .filter(|(_, j)| matches!(j, Job::Move { .. }))
            .collect()
    }

    #[test]
    fn the_link_reads_choose_project_in_the_inbox_and_move_elsewhere() {
        let notes = board_09();
        let mut chat = notes.chat();
        for c in &chat.stream.cards.clone() {
            chat.stream.expanded.insert(c.message.id);
        }
        let rt = chat_rt(chat);
        assert_eq!(
            text_of(&rt, &link_key(&rt, claim(&rt, DOMAIN))),
            "Escolher projeto"
        );
        let oauth = claim(
            &rt,
            "Autenticação por OAuth device flow, no lugar do gh CLI",
        );
        assert_eq!(text_of(&rt, &link_key(&rt, oauth)), "Mover de projeto");
    }

    #[test]
    fn typing_filters_and_enter_moves() {
        let notes = board_09();
        let (mut rt, _model) = with_model(&notes);
        let id = claim(&rt, DOMAIN);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        assert!(rt.find("picker").is_some());
        assert_eq!(
            focused(&rt).as_deref(),
            Some("picker-filter"),
            "focus in the filter"
        );
        assert_eq!(text_of(&rt, "picker-opt-0"), "Notas sem projeto");
        assert_eq!(text_of(&rt, "picker-here-0"), "já está aqui");
        typ(&mut rt, "ap");
        assert_eq!(text_of(&rt, "picker-opt-0"), "api");
        assert!(rt.find("picker-opt-1").is_none(), "only api is left");
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "movido", |rt| rt.state.moved.is_some());
        settle(&mut rt, "a linha nova", |rt| {
            let now = rt.state.moved.as_ref().unwrap().now;
            rt.find(&undo_key(rt, now)).is_some()
        });
        let now = rt.state.moved.as_ref().unwrap().now;
        assert!(rt.find("picker").is_none(), "the list closed");
        let card = chat_of(&rt).stream.cards.last().unwrap().message.id;
        assert_eq!(
            text_of(&rt, &format!("meta-{}-0", card.0)),
            "em api · até 10/01/2027",
            "the row says the new project, in the same place"
        );
        assert_eq!(text_of(&rt, &undo_key(&rt, now)), "Desfazer");
        assert!(
            rt.find(&format!("{}-cap", undo_key(&rt, now))).is_none(),
            "no Ctrl Z: the shortcut belongs to the newest note"
        );
        assert_eq!(focused(&rt), Some(undo_key(&rt, now)), "focus on Desfazer");
    }

    #[test]
    fn undo_stays_eight_seconds_then_the_link_returns() {
        let notes = board_09();
        let (mut rt, _model) = with_model(&notes);
        let id = claim(&rt, DOMAIN);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        typ(&mut rt, "notas-f");
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "movido", |rt| {
            rt.state
                .moved
                .as_ref()
                .is_some_and(|m| rt.find(&undo_key(rt, m.now)).is_some())
        });
        let now = rt.state.moved.as_ref().unwrap().now;
        rt.frame(7.9);
        rt.frame(0.0);
        assert!(rt.find(&undo_key(&rt, now)).is_some(), "7.9 s: still there");
        rt.frame(0.2);
        rt.frame(0.0);
        assert!(rt.find(&undo_key(&rt, now)).is_none(), "8.1 s: gone");
        assert_eq!(
            text_of(&rt, &link_key(&rt, now)),
            "Mover de projeto",
            "the link comes back"
        );

        // Again, and this time «Desfazer» within the 8 s: the item goes back to where it was.
        let k = link_key(&rt, now);
        click(&mut rt, &k);
        typ(&mut rt, "infra");
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "movido de novo", |rt| {
            rt.state
                .moved
                .as_ref()
                .is_some_and(|m| m.now != now && rt.find(&undo_key(rt, m.now)).is_some())
        });
        let again = rt.state.moved.as_ref().unwrap().now;
        let k = undo_key(&rt, again);
        click(&mut rt, &k);
        settle(&mut rt, "de volta", |rt| {
            rt.find(&link_key(rt, now)).is_some() && rt.state.moved.is_none()
        });
        let card = chat_of(&rt).stream.cards.last().unwrap().message.id;
        assert_eq!(
            text_of(&rt, &format!("meta-{}-0", card.0)),
            "em notas-fiscais-importador-legado · até 10/01/2027"
        );
    }

    #[test]
    fn an_item_in_two_projects_asks_which_it_leaves_first() {
        let notes = board_09();
        let mut chat = notes.chat();
        let first = chat.stream.cards[0].message.id;
        chat.stream.expanded.insert(first);
        let mut rt = chat_rt(chat);
        let inbox = idle(&mut rt);
        let id = claim(&rt, TWO);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        assert_eq!(
            text_of(&rt, "picker-question"),
            "Este item está em notas e em api. De qual projeto ele sai?"
        );
        assert!(
            rt.find("picker-filter").is_none(),
            "no filter on the first step"
        );
        assert_eq!(text_of(&rt, "picker-hint-1"), "continuar");
        press(&mut rt, Key::Down, Mods::default());
        press(&mut rt, Key::Enter, Mods::default());
        assert_eq!(text_of(&rt, "picker-section"), "Sai de api e vai para");
        assert_eq!(focused(&rt).as_deref(), Some("picker-filter"));
        let notas = (0..8)
            .find(|i| text_of(&rt, &format!("picker-opt-{i}")) == "notas")
            .expect("notes in the list");
        assert_eq!(
            text_of(&rt, &format!("picker-here-{notas}")),
            "já está aqui"
        );
        assert!(
            (0..8).all(|i| rt
                .find(&format!("picker-opt-{i}"))
                .is_none_or(|_| text_of(&rt, &format!("picker-opt-{i}")) != "api")),
            "api, where it leaves from, is not in the list"
        );
        assert_eq!(text_of(&rt, "picker-hint-2"), "voltar");
        // Typing the name of the project it leaves: one quiet line, not an empty list.
        crate::testing::typ(&mut rt, "api");
        assert_eq!(text_of(&rt, "picker-note"), "O item já está saindo de api.");
        for _ in 0..3 {
            press(&mut rt, Key::Backspace, Mods::default());
        }
        press(&mut rt, Key::Escape, Mods::default());
        assert!(matches!(
            rt.state.picker.as_ref().map(|p| &p.step),
            Some(Step::From { .. })
        ));
        assert!(
            rt.find("picker-question").is_some(),
            "Esc goes back to the first step"
        );
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.find("picker").is_none());
        assert!(moves(&inbox).is_empty());
    }

    #[test]
    fn a_failed_move_keeps_the_line_and_offers_to_try_again() {
        let notes = board_09();
        let mut rt = chat_rt(notes.chat());
        let inbox = idle(&mut rt);
        let id = claim(&rt, DOMAIN);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        press(&mut rt, Key::Enter, Mods::default());
        let sent = moves(&inbox);
        let [(seq, job)] = sent.as_slice() else {
            panic!("one request: {sent:?}");
        };
        press(&mut rt, Key::Enter, Mods::default());
        assert!(moves(&inbox).is_empty(), "another Enter, nothing");
        let seq = *seq;
        let e = JobError::Move(MoveError::Store(StoreError::Backend("ocupado".into())));
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Failed(Some(seq), e)));
        rt.frame(0.016);
        assert!(rt.find("picker").is_none(), "the list closes");
        let err = part(&rt, "move-error", id);
        assert_eq!(text_of(&rt, &err), "Não movido");
        assert_eq!(
            text_of(&rt, &part(&rt, "move-error-why", id)),
            "o item continua em Notas sem projeto"
        );
        assert_eq!(
            text_of(&rt, &link_key(&rt, id)),
            "Escolher projeto",
            "the row stays"
        );
        let k = part(&rt, "move-retry", id);
        click(&mut rt, &k);
        let again = moves(&inbox);
        assert_eq!(
            again.iter().map(|(_, j)| j.clone()).collect::<Vec<_>>(),
            std::slice::from_ref(job),
            "the same destination"
        );
        // The item changed while the list was open: the same row, with the why.
        let seq = again[0].0;
        let e = JobError::Move(MoveError::NotCurrent);
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Failed(Some(seq), e)));
        rt.frame(0.016);
        assert_eq!(
            text_of(&rt, &part(&rt, "move-error-why", id)),
            "o item mudou enquanto a lista estava aberta"
        );
        assert!(
            rt.find(&part(&rt, "move-retry", id)).is_none(),
            "trying again would not work"
        );
        // A destination excluded while the list was open says so.
        let tr = crate::i18n::T(crate::i18n::Lang::Pt);
        let e = JobError::Move(MoveError::Excluded);
        assert_eq!(
            super::not_moved(chat_of(&rt), job, &e, &tr).1,
            "Este projeto está em Excluídos. Restaure o projeto antes."
        );
        assert_eq!(
            chat_of(&rt).composer.send_error,
            None,
            "nothing in the field"
        );
    }

    #[test]
    fn create_and_move_says_the_project_exists_when_only_the_move_failed() {
        let notes = board_09();
        let mut rt = chat_rt(notes.chat());
        let inbox = idle(&mut rt);
        let id = claim(&rt, DOMAIN);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        typ(&mut rt, "relat");
        assert_eq!(text_of(&rt, "picker-note"), "Nenhum projeto com «relat».");
        assert_eq!(text_of(&rt, "picker-opt-0"), "Criar o projeto «relat»");
        press(&mut rt, Key::Enter, Mods::default());
        let sent = moves(&inbox);
        assert!(matches!(&sent[0].1, Job::Move { to: MoveTo::New(n), .. } if n == "relat"));
        let seq = sent[0].0;
        let e = JobError::Move(MoveError::Store(StoreError::Backend("ocupado".into())));
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Failed(Some(seq), e)));
        rt.frame(0.016);
        assert_eq!(
            text_of(&rt, &part(&rt, "move-error-why", id)),
            "o projeto «relat» foi criado; o item continua em Notas sem projeto"
        );
        // The name the core refuses: the name sentences that already exist.
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        typ(&mut rt, "#relat");
        press(&mut rt, Key::Enter, Mods::default());
        let seq = moves(&inbox)[0].0;
        let e = JobError::Project(ibid_core::usecases::NameError::Invalid);
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Failed(Some(seq), e)));
        rt.frame(0.016);
        assert_eq!(
            text_of(&rt, &part(&rt, "move-error", id)),
            "Projeto não criado"
        );
        assert_eq!(
            text_of(&rt, &part(&rt, "move-error-why", id)),
            "O nome não pode começar com # nem com @, nem ter aspas ou quebra de linha."
        );
    }

    #[test]
    fn escape_returns_the_focus_to_the_link() {
        let notes = board_09();
        let mut rt = chat_rt(notes.chat());
        let id = claim(&rt, DOMAIN);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        assert!(rt.find("picker").is_some());
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.find("picker").is_none());
        assert_eq!(focused(&rt), Some(link_key(&rt, id)));
    }

    #[test]
    fn with_the_list_open_ctrl_z_does_nothing_to_cards() {
        let notes = board_09();
        let mut rt = chat_rt(notes.chat());
        let inbox = idle(&mut rt);
        let id = claim(&rt, DOMAIN);
        let newest = chat_of(&rt).stream.cards.last().unwrap().message.id;
        let cap = format!("undo-{}-cap", newest.0);
        assert!(rt.find(&cap).is_some(), "closed, the shortcut acts");
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        assert!(
            rt.find(&cap).is_none(),
            "open, the button does not show the shortcut"
        );
        typ(&mut rt, "ap");
        press(&mut rt, Key::Command('z'), CTRL);
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            !inbox.try_iter().any(|(_, j)| matches!(j, Job::Undo(_))),
            "no undone card"
        );
        assert!(chat_of(&rt).stream.acting.is_empty());
        assert!(rt.find("picker").is_some(), "the list stays open");
        press(&mut rt, Key::Command('k'), CTRL);
        assert!(
            rt.state.palette.is_none(),
            "Ctrl K waits for the list to close"
        );
        assert_eq!(
            rt.state.picker.as_ref().unwrap().filter.text,
            "",
            "Ctrl Z undid what was written in the filter"
        );
        // On the first step of an item in two projects, focus is not in a field: Ctrl Z
        // does not reach the cards either.
        press(&mut rt, Key::Escape, Mods::default());
        let first = chat_of(&rt).stream.cards[0].message.id;
        rt.update(move |s, _| {
            s.chat.stream.expanded.insert(first);
            s.chat.stream.stream_rev += 1;
        });
        rt.frame(0.016);
        let two = link_key(&rt, claim(&rt, TWO));
        click(&mut rt, &two);
        assert!(rt.find("picker-question").is_some());
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            !inbox.try_iter().any(|(_, j)| matches!(j, Job::Undo(_))),
            "no undone card on the first step"
        );
        assert!(chat_of(&rt).stream.acting.is_empty());
    }

    #[test]
    fn a_moved_reply_for_a_request_no_longer_current_is_dropped() {
        let notes = board_09();
        let mut rt = chat_rt(notes.chat());
        let id = claim(&rt, DOMAIN);
        rt.update(move |s, tx| {
            crate::events::apply(
                s,
                tx,
                Event::Moved {
                    seq: 99,
                    was: id,
                    now: id,
                },
            )
        });
        rt.frame(0.016);
        assert!(rt.state.moved.is_none());
        assert_eq!(text_of(&rt, &link_key(&rt, id)), "Escolher projeto");
    }

    #[test]
    fn the_list_hangs_under_the_link_inside_the_window() {
        for size in [(1280.0, 800.0), (720.0, 480.0)] {
            let notes = board_09();
            let mut rt =
                crate::testing::rt_sized(crate::testing::chat_state(notes.chat()), size, false);
            let id = claim(&rt, DOMAIN);
            let k = link_key(&rt, id);
            click(&mut rt, &k);
            let link = el(&rt, &link_key(&rt, id)).rect;
            let list = el(&rt, "picker").rect;
            assert!((list[2] - 320.0).abs() < 0.5, "320 wide: {list:?}");
            assert!(
                (list[0] + list[2] - (link[0] + link[2])).abs() < 1.0,
                "right-aligned to the link: {list:?} {link:?}"
            );
            let below = list[1] >= link[1] + link[3];
            let above = list[1] + list[3] <= link[1];
            assert!(below || above, "does not cover the link: {list:?} {link:?}");
            assert!(
                list[0] >= 0.0
                    && list[1] >= 0.0
                    && list[0] + list[2] <= size.0
                    && list[1] + list[3] <= size.1,
                "inside the window {size:?}: {list:?}"
            );
        }
    }

    /// Another note replaces the item with the list open: the list stays where it was and Enter
    /// sends the request; the core refuses and the row says why.
    #[test]
    fn an_item_replaced_while_the_list_is_open_is_refused_truthfully() {
        let notes = crate::sample::Notes::new();
        notes.project("notas");
        notes.project("api");
        let msg = notes.note(
            "banco vai ser postgres #notas",
            Some(Ok(crate::sample::reply(
                &[crate::sample::item(
                    "decision",
                    "Banco: Postgres",
                    &["notas"],
                )],
                &[],
                None,
            ))),
        );
        let mut rt = chat_rt(notes.chat());
        let inbox = idle(&mut rt);
        let id = claim(&rt, "Banco: Postgres");
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        let before = el(&rt, "picker").rect;
        notes.note(
            "não é só postgres: vamos de sqlite #notas",
            Some(Ok(crate::sample::reply(
                &[crate::sample::item("decision", "Banco: SQLite", &["notas"])],
                &[("supersedes", 0, "k1")],
                None,
            ))),
        );
        let card = pollster::block_on(ibid_core::usecases::card_of(notes.store(), msg))
            .unwrap()
            .unwrap();
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Changed(card)));
        rt.frame(0.016);
        assert!(rt.find(&k).is_none(), "the row no longer offers to move");
        let after = el(&rt, "picker").rect;
        assert_eq!(after[2..], before[2..], "the list stays in view: {after:?}");
        assert!(after[0] > 0.0 && after[1] > 0.0 && after[1] + after[3] <= 800.0);
        press(&mut rt, Key::Enter, Mods::default());
        let seq = moves(&inbox)[0].0;
        let e = JobError::Move(MoveError::NotCurrent);
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Failed(Some(seq), e)));
        rt.frame(0.016);
        assert!(rt.find("picker").is_none());
        assert_eq!(text_of(&rt, &part(&rt, "move-error", id)), "Não movido");
        assert_eq!(
            text_of(&rt, &part(&rt, "move-error-why", id)),
            "o item mudou enquanto a lista estava aberta"
        );
    }

    #[test]
    fn the_list_closes_when_its_note_is_deleted_forever() {
        let notes = board_09();
        let mut rt = chat_rt(notes.chat());
        let id = claim(&rt, DOMAIN);
        let msg = message_of(&rt, id);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        assert!(rt.find("picker").is_some());
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Removed(msg)));
        rt.frame(0.016);
        assert!(rt.state.picker.is_none());
        assert!(rt.find("picker").is_none());
    }

    /// The item's row is not in view (the closed card): the error goes on the card's row, with
    /// the same words.
    #[test]
    fn a_failed_move_on_a_closed_card_says_the_same_under_it() {
        let notes = board_09();
        let mut chat = notes.chat();
        let card = chat.stream.cards[0].clone();
        let line = &card.lines[0];
        let e = JobError::Move(MoveError::Store(StoreError::Backend("ocupado".into())));
        let job = Job::Move {
            claim: line.claim.id,
            from: line.project_ids[1],
            to: MoveTo::Inbox,
        };
        chat.stream.card_errors.insert(card.message.id, (job, e));
        let rt = chat_rt(chat);
        let k = |p: &str| format!("{p}-{}", card.message.id.0);
        assert_eq!(text_of(&rt, &k("card-error")), "Não movido");
        assert_eq!(text_of(&rt, &k("card-error-why")), "o item continua em api");
    }

    /// A name taken between typing and creating: the same sentence as the «Novo projeto» dialog.
    #[test]
    fn a_taken_name_in_the_picker_says_the_dialogs_sentence() {
        let notes = board_09();
        let chat = notes.chat();
        let line = chat.stream.cards[0].lines[0].clone();
        let job = Job::Move {
            claim: line.claim.id,
            from: line.project_ids[0],
            to: MoveTo::New(" relatórios ".into()),
        };
        let e = JobError::Project(ibid_core::usecases::NameError::Taken);
        let (tag, why) =
            crate::view::picker::not_moved(&chat, &job, &e, &crate::i18n::T(crate::i18n::Lang::Pt));
        assert_eq!(
            (tag, why.as_str()),
            ("Não movido", "Já existe o projeto «relatórios».")
        );
    }

    /// The card still carries a merged project's old name; the sentence names the project the
    /// item is in now, by its id.
    #[test]
    fn a_failed_move_names_the_surviving_project_not_a_merged_ones_old_name() {
        let notes = board_09();
        let mut chat = notes.chat();
        let mut card = chat.stream.cards[0].clone();
        card.lines[0].projects[1] = "api antiga".into();
        chat.stream.cards[0] = card.clone();
        let line = &card.lines[0];
        let e = JobError::Move(MoveError::Store(StoreError::Backend("ocupado".into())));
        let job = Job::Move {
            claim: line.claim.id,
            from: line.project_ids[1],
            to: MoveTo::Inbox,
        };
        chat.stream.card_errors.insert(card.message.id, (job, e));
        let rt = chat_rt(chat);
        let k = |p: &str| format!("{p}-{}", card.message.id.0);
        assert_eq!(text_of(&rt, &k("card-error-why")), "o item continua em api");
    }

    /// Finding 1: in a SQLite database without the reserved project (no note has landed in it yet),
    /// «Notas sem projeto» — the row chosen on opening — moves the item.
    #[test]
    fn moving_to_the_inbox_before_it_exists_works_on_sqlite() {
        use ibid_core::model::EntityKind;
        use ibid_core::ports::Store;
        use ibid_core::testing::FakeStructurer;
        use ibid_core::usecases::{capture, create_project, inbox_id, structure_next};
        use pollster::block_on;
        let db = crate::testing::db();
        let (s, c) = (&*db.store, &db.clock);
        block_on(create_project(s, c, "notas")).unwrap();
        block_on(capture(s, c, "banco vai ser postgres #notas", vec![])).unwrap();
        let raw = crate::sample::reply(
            &[crate::sample::item(
                "decision",
                "Banco: Postgres",
                &["notas"],
            )],
            &[],
            None,
        );
        let model = FakeStructurer::replying(vec![Ok(raw.as_str())]);
        block_on(structure_next(s, &model, c)).unwrap();
        assert_eq!(block_on(inbox_id(s)).unwrap(), None);
        let mut rt = crate::testing::on(&db);
        let id = claim(&rt, "Banco: Postgres");
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        assert_eq!(text_of(&rt, "picker-opt-0"), "Notas sem projeto");
        assert_eq!(
            rt.state.picker.as_ref().unwrap().selected,
            0,
            "the one chosen on opening"
        );
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "movido ou recusado", |rt| {
            rt.state.moved.is_some() || rt.find(&part(rt, "move-error", id)).is_some()
        });
        assert!(rt.state.moved.is_some(), "moved, no «Não movido»");
        let inbox = block_on(inbox_id(s))
            .unwrap()
            .expect("the reserved one was born");
        assert_eq!(block_on(s.claims_of_entity(inbox)).unwrap().len(), 1);
        assert_eq!(block_on(s.entities(EntityKind::Project)).unwrap().len(), 2);
    }

    /// Finding 3: moved to api and back, the undone note lists each item once.
    #[test]
    fn a_note_undone_after_a_move_lists_each_item_once() {
        let notes = board_09();
        let (mut rt, _model) = with_model(&notes);
        let id = claim(&rt, DOMAIN);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        typ(&mut rt, "api");
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "movido", |rt| rt.state.moved.is_some());
        let api = rt.state.moved.as_ref().unwrap().now;
        rt.frame(UNDO_FOR + 0.1);
        settle(&mut rt, "o link de novo", |rt| {
            rt.find(&link_key(rt, api)).is_some()
        });
        let k = link_key(&rt, api);
        click(&mut rt, &k);
        typ(&mut rt, "sem proj");
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "de volta", |rt| {
            rt.state.moved.as_ref().is_some_and(|m| m.now != api)
        });
        let msg = message_of(&rt, id);
        let k = format!("undo-{}", msg.0);
        click(&mut rt, &k);
        settle(&mut rt, "nota desfeita", |rt| {
            chat_of(rt)
                .stream
                .cards
                .iter()
                .any(|c| c.message.id == msg && c.undone)
        });
        let lines = (0..8)
            .filter(|i| rt.find(&format!("claim-{}-{i}", msg.0)).is_some())
            .count();
        assert_eq!(lines, 2, "each item once");
        assert!(
            (0..8).all(|i| rt.find(&format!("diff-{}-{i}", msg.0)).is_none()),
            "no −old / +new swap: moving is not replacing"
        );
    }

    /// Findings 6 and 7: the «Desfazer» stays until the answer; if the database fails,
    /// the row says «Não desfeito» (the item) and offers «Tentar de novo», which sends the same
    /// request.
    #[test]
    fn a_failed_undo_of_a_move_keeps_a_way_to_try_again() {
        let notes = board_09();
        let mut rt = chat_rt(notes.chat());
        let inbox = idle(&mut rt);
        let id = claim(&rt, DOMAIN);
        let msg = message_of(&rt, id);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        press(&mut rt, Key::Enter, Mods::default());
        let seq = moves(&inbox)[0].0;
        rt.update(move |s, tx| {
            crate::events::apply(
                s,
                tx,
                Event::Moved {
                    seq,
                    was: id,
                    now: id,
                },
            );
            crate::events::apply(s, tx, Event::Done(seq));
        });
        rt.frame(0.016);
        let undo = picker::undo_key(id, msg);
        click(&mut rt, &undo);
        let sent: Vec<(Seq, Job)> = inbox.try_iter().collect();
        let [(seq, Job::UndoItem(c))] = sent.as_slice() else {
            panic!("one request: {sent:?}");
        };
        assert_eq!(*c, id);
        assert!(
            rt.find(&undo).is_some(),
            "the button stays until the answer"
        );
        let seq = *seq;
        let e = JobError::Item(ibid_core::usecases::ItemError::Store(StoreError::Backend(
            "ocupado".into(),
        )));
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Failed(Some(seq), e)));
        rt.frame(0.016);
        assert_eq!(text_of(&rt, &part(&rt, "move-error", id)), "Não desfeito");
        let retry = part(&rt, "move-retry", id);
        click(&mut rt, &retry);
        let again: Vec<Job> = inbox.try_iter().map(|(_, j)| j).collect();
        assert_eq!(again, [Job::UndoItem(id)], "the same request");
    }

    /// Finding 8: the 8 s count from the time the answer arrives, not from the last earlier frame.
    #[test]
    fn the_eight_seconds_start_when_the_reply_is_handled() {
        let notes = board_09();
        let mut rt = chat_rt(notes.chat());
        let inbox = idle(&mut rt);
        let id = claim(&rt, DOMAIN);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        press(&mut rt, Key::Enter, Mods::default());
        let seq = moves(&inbox)[0].0;
        rt.frame(5.0);
        let at = std::rc::Rc::new(std::cell::Cell::new(0.0));
        let seen = at.clone();
        rt.update(move |s, tx| {
            // The last `poll` was a while ago: the answer arrives now, in a frame without it yet.
            s.chat.shell.clock = 0.0;
            seen.set(tx.clock());
            crate::events::apply(
                s,
                tx,
                Event::Moved {
                    seq,
                    was: id,
                    now: id,
                },
            );
        });
        let until = rt.state.moved.as_ref().unwrap().until;
        assert!(at.get() >= 5.0);
        assert_eq!(until, at.get() + UNDO_FOR);
    }

    /// Finding 9: after the 8 s, focus that was on «Desfazer» goes to the row's «Mover»
    /// link; if the person took it elsewhere, it stays there.
    #[test]
    fn after_eight_seconds_the_focus_goes_back_to_the_link() {
        for moved_away in [false, true] {
            let notes = board_09();
            let (mut rt, _model) = with_model(&notes);
            let id = claim(&rt, DOMAIN);
            let k = link_key(&rt, id);
            click(&mut rt, &k);
            typ(&mut rt, "api");
            press(&mut rt, Key::Enter, Mods::default());
            settle(&mut rt, "o foco no Desfazer", |rt| {
                rt.state
                    .moved
                    .as_ref()
                    .is_some_and(|m| focused(rt) == Some(undo_key(rt, m.now)))
            });
            let now = rt.state.moved.as_ref().unwrap().now;
            if moved_away {
                click(&mut rt, "field");
            }
            rt.frame(UNDO_FOR + 0.1);
            rt.frame(0.016);
            rt.frame(0.016);
            let want = if moved_away {
                "field".to_owned()
            } else {
                link_key(&rt, now)
            };
            assert_eq!(focused(&rt), Some(want), "taken elsewhere: {moved_away}");
        }
    }

    /// Finding 10: the screen reader hears «movido para api» and «Não movido: …».
    #[test]
    fn moving_and_failing_to_move_are_announced() {
        let notes = board_09();
        let mut rt = chat_rt(notes.chat());
        let inbox = idle(&mut rt);
        let id = claim(&rt, DOMAIN);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        typ(&mut rt, "api");
        press(&mut rt, Key::Enter, Mods::default());
        let seq = moves(&inbox)[0].0;
        let _ = rt.take_announcements();
        rt.update(move |s, tx| {
            crate::events::apply(
                s,
                tx,
                Event::Moved {
                    seq,
                    was: id,
                    now: id,
                },
            )
        });
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Done(seq)));
        let said: Vec<String> = rt
            .take_announcements()
            .into_iter()
            .map(|(t, _)| t)
            .collect();
        assert_eq!(said, ["movido para api"]);

        rt.frame(UNDO_FOR + 0.1);
        rt.frame(0.016);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        press(&mut rt, Key::Enter, Mods::default());
        let seq = moves(&inbox)[0].0;
        let e = JobError::Move(MoveError::Store(StoreError::Backend("ocupado".into())));
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Failed(Some(seq), e)));
        let said: Vec<String> = rt
            .take_announcements()
            .into_iter()
            .map(|(t, _)| t)
            .collect();
        assert_eq!(said, ["Não movido: o item continua em Notas sem projeto"]);
    }

    /// Finding 11: ↑ ↓ skip the «já está aqui» row and wrap around.
    #[test]
    fn arrows_skip_the_row_where_the_item_already_is() {
        let notes = board_09();
        let mut rt = chat_rt(notes.chat());
        let id = claim(&rt, DOMAIN);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        let sel = |rt: &Runtime<State>| rt.state.picker.as_ref().unwrap().selected;
        assert_eq!(text_of(&rt, "picker-here-0"), "já está aqui");
        assert_eq!(sel(&rt), 1);
        press(&mut rt, Key::Up, Mods::default());
        let last = (0..20)
            .filter(|i| rt.find(&format!("picker-opt-{i}")).is_some())
            .last()
            .unwrap();
        assert_eq!(
            sel(&rt),
            last,
            "↑ from the first free one goes to the last, without stopping at 0"
        );
        press(&mut rt, Key::Down, Mods::default());
        assert_eq!(
            sel(&rt),
            1,
            "↓ from the last goes back to the first free one"
        );
    }

    /// Finding 12, measured (run with `--release -- --ignored`): a key in the filter with 300
    /// projects, from the event to the drawn frame.
    #[test]
    #[ignore]
    fn a_keystroke_with_three_hundred_projects() {
        let notes = board_09();
        for i in 0..300 {
            notes.project(&format!("projeto-de-teste-{i:03}"));
        }
        let mut rt = chat_rt(notes.chat());
        let id = claim(&rt, DOMAIN);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        let mut worst = std::time::Duration::ZERO;
        for (i, ch) in "projeto".chars().chain("\u{8}\u{8}".chars()).enumerate() {
            let start = std::time::Instant::now();
            match ch {
                '\u{8}' => press(&mut rt, Key::Backspace, Mods::default()),
                c => typ(&mut rt, &c.to_string()),
            }
            let took = start.elapsed();
            eprintln!("tecla {i}: {took:?}");
            worst = worst.max(took);
        }
        rt.frame(0.016);
        let start = std::time::Instant::now();
        press(&mut rt, Key::Escape, Mods::default());
        click(&mut rt, &k);
        eprintln!("abrir: {:?}", start.elapsed());
        eprintln!("pior tecla: {worst:?}");
    }
}
