//! A lista de projetos que move um item (board `chat/09`, primeira metade): `.popup.is-floating`
//! de 320, sob o link da linha (acima, sem lugar embaixo), o filtro no topo, as linhas e as
//! teclas no pé. E, na linha do item, o link, o «Desfazer» de 8 s e a linha de «Não movido».

use ibid_core::card::{Card, CardLine};
use ibid_core::model::INBOX_NAME;
use ibid_core::state::Standing;
use rune::{Align, El, ScrollSpec, Side, Tx, col, icon, row, text, text_input};

use super::actions::{busy, store_why};
use super::parts::{Button, error_row, key_hints, link};
use super::popup::option;
use crate::i18n::T;
use crate::icons;
use crate::screens::picker::{self, Moved, Picker, Row, Step, Took, link_key, undo_key};
use crate::state::{Chat, SendError, State};
use crate::theme::{Theme, radius, shadow, size, space, type_};
use crate::worker::{Job, JobError, MoveTo};
use ibid_core::usecases::{ItemError, MoveError};

/// O nome de um projeto como a pessoa o vê: o reservado é "Notas sem projeto".
fn shown<'a>(tr: &T, name: &'a str) -> &'a str {
    if name == INBOX_NAME { tr.inbox() } else { name }
}

/// A lista aberta.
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
        list = list.child(opt(s, p, r, i, i == selected, t, tr));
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
                // `.popup .sec`, com o nome do projeto como está gravado (sem caixa alta).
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
            if let [Row::Create(q)] = all.as_slice() {
                body = body.child(
                    text(tr.no_project_with(q))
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
        // Clicar numa linha não tira o foco do filtro.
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

/// De onde a lista pende: o link da linha; se outra nota mudou o item com a lista aberta (o
/// link sumiu), a mensagem dele, para a lista continuar à vista e o Enter dizer o que houve.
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

/// `.popup .filter`: a lupa e o campo, 32 de altura, com a linha embaixo.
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

/// `.popup .opt`: o ícone, o nome e, onde o item já está, «está aqui» quieto no fim.
fn opt(s: &State, p: &Picker, r: &Row, i: usize, selected: bool, t: &Theme, tr: &T) -> El {
    let muted = t.text_muted;
    let o = match r {
        Row::Inbox { .. } => option(t, &icons::INBOX, muted, tr.inbox(), None, false),
        Row::Project { id, name, .. } => {
            let from_host = s
                .chat
                .shell
                .projects
                .iter()
                .any(|p| p.id == *id && p.from_host);
            let ic = if from_host {
                &icons::BOOK
            } else {
                &icons::FOLDER
            };
            option(t, ic, muted, shown(tr, name), None, false)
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
        let here = if p.places.len() > 1 {
            tr.already_here()
        } else {
            tr.is_here()
        };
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

/// O que fica no fim da cabeça da linha de um cartão aberto: «escolher projeto» (o item só em
/// "Notas sem projeto") ou «Mover»; nos 8 s depois de mover, «Desfazer». Nada em item pendente,
/// substituído, concluído ou desfeito.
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
    if moved.is_some_and(|m| m.now == id && m.what == Took::Move) {
        return Some(
            Button::new(&undo_key(id, msg), tr.undo_move())
                .disabled(busy(chat, msg))
                .on_press(move |s: &mut State| picker::undo(s, msg, id))
                .el(t),
        );
    }
    let label = if line.projects.iter().all(|p| p == INBOX_NAME) {
        tr.choose_project()
    } else {
        tr.move_item()
    };
    let key = link_key(id, msg);
    let line = line.clone();
    Some(
        link(t, &key.clone(), label.into(), busy(chat, msg))
            .on_press(move |s: &mut State, tx: &mut Tx| picker::open(s, tx, &line, &key)),
    )
}

/// A linha de «Não movido» (ou de «Não desfeita», do «Desfazer» de 8 s) sob o item cujo pedido
/// não deu, com o porquê e, quando tentar de novo pode dar certo, «Tentar de novo».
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

/// Por que o item não foi movido: a etiqueta e a frase. Com «Criar o projeto», se o projeto foi
/// criado e só o movimento falhou, a frase diz as duas coisas.
pub(crate) fn not_moved<'a>(chat: &Chat, job: &Job, e: &JobError, tr: &'a T) -> (&'a str, String) {
    let Job::Move { claim, from, to } = job else {
        return (tr.not_done(), tr.internal_error().into());
    };
    let still = || {
        let name = chat
            .stream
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
            .or_else(|| {
                chat.shell
                    .projects
                    .iter()
                    .find(|p| p.id == *from)
                    .map(|p| p.name.clone())
            })
            .unwrap_or_default();
        tr.still_in(shown(tr, &name))
    };
    let why = match e {
        JobError::Project(n) => {
            let (what, why) = super::composer::error_parts(tr, &SendError::Project(n.clone()));
            return (what, why.into());
        }
        JobError::Move(MoveError::Store(_)) => still(),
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

/// Por que o «Desfazer» de 8 s não deu, nas frases de desfazer que já existem.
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

    /// O item de texto `text` nos cartões carregados.
    fn claim(rt: &Runtime<State>, text: &str) -> ClaimId {
        chat_of(rt)
            .stream
            .cards
            .iter()
            .flat_map(|c| &c.lines)
            .rfind(|l| l.claim.text == text)
            .unwrap_or_else(|| panic!("sem o item {text}"))
            .claim
            .id
    }

    /// A mensagem do item `id` nos cartões carregados.
    fn message_of(rt: &Runtime<State>, id: ClaimId) -> ibid_core::ids::MessageId {
        chat_of(rt)
            .stream
            .cards
            .iter()
            .find(|c| c.lines.iter().any(|l| l.claim.id == id))
            .expect("o cartão do item")
            .message
            .id
    }

    fn link_key(rt: &Runtime<State>, id: ClaimId) -> String {
        picker::link_key(id, message_of(rt, id))
    }

    fn undo_key(rt: &Runtime<State>, id: ClaimId) -> String {
        picker::undo_key(id, message_of(rt, id))
    }

    /// Uma peça da linha de erro do item `id`: `move-error`, `move-error-why`, `move-retry`.
    fn part(rt: &Runtime<State>, part: &str, id: ClaimId) -> String {
        format!("{part}-{}-{}", id.0, message_of(rt, id).0)
    }

    const DOMAIN: &str = "Renovar o domínio da cooperativa no registro.br";
    const TWO: &str = "Autenticação via gh CLI";

    /// O que a lista sobre um item da nota mais nova pediu ao trabalhador.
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
            "escolher projeto"
        );
        let oauth = claim(
            &rt,
            "Autenticação por OAuth device flow, no lugar do gh CLI",
        );
        assert_eq!(text_of(&rt, &link_key(&rt, oauth)), "Mover");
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
            "o foco no filtro"
        );
        assert_eq!(text_of(&rt, "picker-opt-0"), "Notas sem projeto");
        assert_eq!(text_of(&rt, "picker-here-0"), "está aqui");
        typ(&mut rt, "ap");
        assert_eq!(text_of(&rt, "picker-opt-0"), "api");
        assert!(rt.find("picker-opt-1").is_none(), "só api sobra");
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "movido", |rt| rt.state.moved.is_some());
        settle(&mut rt, "a linha nova", |rt| {
            let now = rt.state.moved.as_ref().unwrap().now;
            rt.find(&undo_key(rt, now)).is_some()
        });
        let now = rt.state.moved.as_ref().unwrap().now;
        assert!(rt.find("picker").is_none(), "a lista fechou");
        let card = chat_of(&rt).stream.cards.last().unwrap().message.id;
        assert_eq!(
            text_of(&rt, &format!("meta-{}-0", card.0)),
            "em api · até 10/01/2027",
            "a linha diz o projeto novo, no mesmo lugar"
        );
        assert_eq!(text_of(&rt, &undo_key(&rt, now)), "Desfazer o movimento");
        assert!(
            rt.find(&format!("{}-cap", undo_key(&rt, now))).is_none(),
            "sem Ctrl Z: o atalho é da nota mais nova"
        );
        assert_eq!(focused(&rt), Some(undo_key(&rt, now)), "o foco no Desfazer");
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
        assert!(rt.find(&undo_key(&rt, now)).is_some(), "7,9 s: ainda");
        rt.frame(0.2);
        rt.frame(0.0);
        assert!(rt.find(&undo_key(&rt, now)).is_none(), "8,1 s: saiu");
        assert_eq!(text_of(&rt, &link_key(&rt, now)), "Mover", "o link volta");

        // De novo, e desta vez «Desfazer» dentro dos 8 s: o item volta para onde estava.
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
            "Este item está em notas e em api. Sai de qual?"
        );
        assert!(
            rt.find("picker-filter").is_none(),
            "sem filtro no primeiro passo"
        );
        assert_eq!(text_of(&rt, "picker-hint-1"), "seguir");
        press(&mut rt, Key::Down, Mods::default());
        press(&mut rt, Key::Enter, Mods::default());
        assert_eq!(text_of(&rt, "picker-section"), "Sai de api e vai para");
        assert_eq!(focused(&rt).as_deref(), Some("picker-filter"));
        let notas = (0..8)
            .find(|i| text_of(&rt, &format!("picker-opt-{i}")) == "notas")
            .expect("notas na lista");
        assert_eq!(
            text_of(&rt, &format!("picker-here-{notas}")),
            "já está aqui"
        );
        assert!(
            (0..8).all(|i| rt
                .find(&format!("picker-opt-{i}"))
                .is_none_or(|_| text_of(&rt, &format!("picker-opt-{i}")) != "api")),
            "api, de onde sai, não está na lista"
        );
        assert_eq!(text_of(&rt, "picker-hint-2"), "volta");
        press(&mut rt, Key::Escape, Mods::default());
        assert!(matches!(
            rt.state.picker.as_ref().map(|p| &p.step),
            Some(Step::From { .. })
        ));
        assert!(
            rt.find("picker-question").is_some(),
            "Esc volta ao primeiro passo"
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
            panic!("um pedido: {sent:?}");
        };
        press(&mut rt, Key::Enter, Mods::default());
        assert!(moves(&inbox).is_empty(), "outro Enter, nada");
        let seq = *seq;
        let e = JobError::Move(MoveError::Store(StoreError::Backend("ocupado".into())));
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Failed(Some(seq), e)));
        rt.frame(0.016);
        assert!(rt.find("picker").is_none(), "a lista fecha");
        let err = part(&rt, "move-error", id);
        assert_eq!(text_of(&rt, &err), "Não movido");
        assert_eq!(
            text_of(&rt, &part(&rt, "move-error-why", id)),
            "o item continua em Notas sem projeto"
        );
        assert_eq!(
            text_of(&rt, &link_key(&rt, id)),
            "escolher projeto",
            "a linha fica"
        );
        let k = part(&rt, "move-retry", id);
        click(&mut rt, &k);
        let again = moves(&inbox);
        assert_eq!(
            again.iter().map(|(_, j)| j.clone()).collect::<Vec<_>>(),
            std::slice::from_ref(job),
            "o mesmo destino"
        );
        // O item mudou enquanto a lista estava aberta: a mesma linha, com o porquê.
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
            "tentar de novo não daria"
        );
        assert_eq!(chat_of(&rt).composer.send_error, None, "nada no campo");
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
        assert_eq!(text_of(&rt, "picker-note"), "Nenhum projeto com \"relat\".");
        assert_eq!(text_of(&rt, "picker-opt-0"), "Criar o projeto \"relat\"");
        press(&mut rt, Key::Enter, Mods::default());
        let sent = moves(&inbox);
        assert!(matches!(&sent[0].1, Job::Move { to: MoveTo::New(n), .. } if n == "relat"));
        let seq = sent[0].0;
        let e = JobError::Move(MoveError::Store(StoreError::Backend("ocupado".into())));
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Failed(Some(seq), e)));
        rt.frame(0.016);
        assert_eq!(
            text_of(&rt, &part(&rt, "move-error-why", id)),
            "o projeto \"relat\" foi criado; o item continua em Notas sem projeto"
        );
        // O nome que o core recusa: as frases de nome que já existem.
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
        assert!(rt.find(&cap).is_some(), "fechada, o atalho age");
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        assert!(
            rt.find(&cap).is_none(),
            "aberta, o botão não mostra o atalho"
        );
        typ(&mut rt, "ap");
        press(&mut rt, Key::Command('z'), CTRL);
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            !inbox.try_iter().any(|(_, j)| matches!(j, Job::Undo(_))),
            "nenhum cartão desfeito"
        );
        assert!(chat_of(&rt).stream.acting.is_empty());
        assert!(rt.find("picker").is_some(), "a lista continua aberta");
        press(&mut rt, Key::Command('k'), CTRL);
        assert!(rt.state.palette.is_none(), "Ctrl K espera a lista fechar");
        assert_eq!(
            rt.state.picker.as_ref().unwrap().filter.text,
            "",
            "Ctrl Z desfez o que se escreveu no filtro"
        );
        // No primeiro passo de um item em dois projetos, o foco não está num campo: o Ctrl Z
        // também não chega aos cartões.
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
            "nenhum cartão desfeito no primeiro passo"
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
        assert_eq!(text_of(&rt, &link_key(&rt, id)), "escolher projeto");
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
            assert!((list[2] - 320.0).abs() < 0.5, "320 de largura: {list:?}");
            assert!(
                (list[0] + list[2] - (link[0] + link[2])).abs() < 1.0,
                "alinhada à direita do link: {list:?} {link:?}"
            );
            let below = list[1] >= link[1] + link[3];
            let above = list[1] + list[3] <= link[1];
            assert!(below || above, "não cobre o link: {list:?} {link:?}");
            assert!(
                list[0] >= 0.0
                    && list[1] >= 0.0
                    && list[0] + list[2] <= size.0
                    && list[1] + list[3] <= size.1,
                "dentro da janela {size:?}: {list:?}"
            );
        }
    }

    /// Outra nota substitui o item com a lista aberta: a lista fica onde estava e o Enter manda o
    /// pedido; o core recusa e a linha diz por quê.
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
        assert!(rt.find(&k).is_none(), "a linha já não oferece mover");
        let after = el(&rt, "picker").rect;
        assert_eq!(
            after[2..],
            before[2..],
            "a lista continua à vista: {after:?}"
        );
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

    /// A linha do item não está à mostra (o cartão fechado): o erro vai na linha do cartão, com
    /// as mesmas palavras.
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

    /// Finding 1: em um banco SQLite sem o projeto reservado (nenhuma nota caiu nele ainda),
    /// «Notas sem projeto» — a linha escolhida ao abrir — move o item.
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
            "a escolhida ao abrir"
        );
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "movido ou recusado", |rt| {
            rt.state.moved.is_some() || rt.find(&part(rt, "move-error", id)).is_some()
        });
        assert!(rt.state.moved.is_some(), "movido, sem «Não movido»");
        let inbox = block_on(inbox_id(s)).unwrap().expect("o reservado nasceu");
        assert_eq!(block_on(s.claims_of_entity(inbox)).unwrap().len(), 1);
        assert_eq!(block_on(s.entities(EntityKind::Project)).unwrap().len(), 2);
    }

    /// Finding 3: movido para api e de volta, a nota desfeita lista cada item uma vez.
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
        assert_eq!(lines, 2, "cada item uma vez");
        assert!(
            (0..8).all(|i| rt.find(&format!("diff-{}-{i}", msg.0)).is_none()),
            "nenhuma troca −antigo / +novo: mover não é substituir"
        );
    }

    /// Findings 6 e 7: o «Desfazer o movimento» fica até a resposta; se o banco falhar, a linha
    /// diz «Não desfeito» (o item) e oferece «Tentar de novo», que manda o mesmo pedido.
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
            panic!("um pedido: {sent:?}");
        };
        assert_eq!(*c, id);
        assert!(rt.find(&undo).is_some(), "o botão fica até a resposta");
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
        assert_eq!(again, [Job::UndoItem(id)], "o mesmo pedido");
    }

    /// Finding 8: os 8 s contam da hora em que a resposta chega, não do último quadro anterior.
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
            // O último `poll` foi há tempo: a resposta chega agora, num quadro sem ele ainda.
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

    /// Finding 9: passados os 8 s, o foco que estava no «Desfazer o movimento» vai para o link
    /// «Mover» da linha; se a pessoa o levou para outro lugar, fica lá.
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
            assert_eq!(
                focused(&rt),
                Some(want),
                "levado para outro lugar: {moved_away}"
            );
        }
    }

    /// Finding 10: o leitor de tela ouve «movido para api» e «Não movido: …».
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

    /// Finding 11: ↑ ↓ pulam a linha «está aqui» e dão a volta.
    #[test]
    fn arrows_skip_the_row_where_the_item_already_is() {
        let notes = board_09();
        let mut rt = chat_rt(notes.chat());
        let id = claim(&rt, DOMAIN);
        let k = link_key(&rt, id);
        click(&mut rt, &k);
        let sel = |rt: &Runtime<State>| rt.state.picker.as_ref().unwrap().selected;
        assert_eq!(text_of(&rt, "picker-here-0"), "está aqui");
        assert_eq!(sel(&rt), 1);
        press(&mut rt, Key::Up, Mods::default());
        let last = (0..20)
            .filter(|i| rt.find(&format!("picker-opt-{i}")).is_some())
            .last()
            .unwrap();
        assert_eq!(
            sel(&rt),
            last,
            "↑ da primeira livre vai para a última, sem parar na 0"
        );
        press(&mut rt, Key::Down, Mods::default());
        assert_eq!(sel(&rt), 1, "↓ da última volta à primeira livre");
    }

    /// Finding 12, medida (rode com `--release -- --ignored`): uma tecla no filtro com 300
    /// projetos, do evento ao quadro desenhado.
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
