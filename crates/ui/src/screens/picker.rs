//! «escolher projeto» / «Mover» (board `chat/09`): a lista de projetos que move um item, aberta
//! de um cartão de resultado (e, depois, do painel do item). O filtro tem o foco; ↑ ↓ escolhem,
//! Enter move, Esc fecha (ou volta ao primeiro passo). Depois de mover, «Desfazer» fica 8 s.

use ibid_core::card::CardLine;
use ibid_core::ids::{ClaimId, EntityId, MessageId};
use ibid_core::model::INBOX_NAME;
use ibid_core::palette::matches;
use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::i18n::T;
use crate::state::{Shell, State};
use crate::worker::{Job, MoveTo, Seq};

/// A lista aberta sobre um item.
pub struct Picker {
    pub claim: ClaimId,
    /// A mensagem do item: o pedido de mover é dela (um por vez, e o erro aparece sob ela).
    pub message: MessageId,
    /// A chave do elemento de onde a lista pende (o link da linha), que recebe o foco de volta.
    pub anchor: String,
    pub step: Step,
    pub filter: TextEdit,
    pub selected: usize,
    /// O pedido de mover enviado e ainda sem resposta: outro Enter não manda de novo.
    pub asked: Option<Seq>,
    /// Os projetos em que o item está, na ordem dele (o reservado como `INBOX_NAME`).
    pub places: Vec<(EntityId, String)>,
}

pub enum Step {
    /// O item está em mais de um projeto: de qual ele sai.
    From { choices: Vec<(EntityId, String)> },
    /// Para onde vai, saindo de `from`.
    To { from: (EntityId, String) },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// "Notas sem projeto". A janela não sabe o id do projeto reservado: o trabalhador acha.
    Inbox { here: bool },
    Project {
        id: EntityId,
        name: String,
        /// O item já está nele: aparece, sem poder ser escolhido.
        here: bool,
    },
    /// Nada casa com o filtro: cria o projeto com este nome e move o item para ele.
    Create(String),
}

impl Row {
    /// Pode ser escolhida (não é onde o item já está).
    pub fn open(&self) -> bool {
        !matches!(
            self,
            Row::Inbox { here: true } | Row::Project { here: true, .. }
        )
    }
}

/// O tempo do «Desfazer» depois de mover ou concluir, em segundos do relógio dos quadros.
pub const UNDO_FOR: f64 = 8.0;

/// Os 8 s depois de mover ou concluir: o que «Desfazer» retoma.
#[derive(Debug, Clone, PartialEq)]
pub struct Moved {
    pub was: ClaimId,
    pub now: ClaimId,
    /// Até quando (relógio dos quadros) o botão fica.
    pub until: f64,
    pub what: Took,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Took {
    Move,
    Completion,
}

/// O que os cartões do fluxo sabem da lista: o «Desfazer» de 8 s e se ela está aberta (aberta,
/// o `Ctrl Z` não age nos cartões e o botão do pé não mostra o atalho).
#[derive(Debug, Clone, Copy, Default)]
pub struct OnCards<'a> {
    pub moved: Option<&'a Moved>,
    pub open: bool,
}

/// A chave do link «escolher projeto» / «Mover» da linha do item.
pub fn link_key(claim: ClaimId, message: MessageId) -> String {
    format!("move-{}-{}", claim.0, message.0)
}

/// A chave do «Desfazer» que fica no lugar do link depois de mover.
pub fn undo_key(claim: ClaimId, message: MessageId) -> String {
    format!("move-undo-{}-{}", claim.0, message.0)
}

/// A lista sobre o item da linha, ou nada se o item não está em projeto nenhum.
pub fn new(line: &CardLine, anchor: &str) -> Option<Picker> {
    let places: Vec<(EntityId, String)> = line
        .project_ids
        .iter()
        .copied()
        .zip(line.projects.iter().cloned())
        .collect();
    let step = match places.as_slice() {
        [] => return None,
        [one] => Step::To { from: one.clone() },
        _ => Step::From {
            choices: places.clone(),
        },
    };
    Some(Picker {
        claim: line.claim.id,
        message: line.claim.message,
        anchor: anchor.to_owned(),
        step,
        filter: TextEdit::new(""),
        selected: 0,
        asked: None,
        places,
    })
}

/// Abre a lista sobre o item da linha, pendendo de `anchor`, com o foco no filtro (ou na
/// lista, no passo de escolher de qual projeto sai).
pub fn open(s: &mut State, tx: &mut Tx, line: &CardLine, anchor: &str) {
    let Some(mut p) = new(line, anchor) else {
        return;
    };
    p.selected = first_open(&rows(&p, &s.chat.shell, &T(s.lang)));
    focus(tx, &p);
    s.picker = Some(p);
}

fn focus(tx: &mut Tx, p: &Picker) {
    match p.step {
        Step::From { .. } => tx.focus_when_shown("picker", false),
        Step::To { .. } => tx.focus_when_shown("picker-filter", false),
    }
}

/// As linhas da lista. No primeiro passo, os projetos em que o item está. No segundo,
/// "Notas sem projeto" e os projetos por nome (sem o de onde sai, quando o item está em mais de
/// um), filtrados pelo começo de qualquer palavra, sem caixa e sem acento; sem nada que case,
/// só «Criar o projeto».
pub fn rows(p: &Picker, shell: &Shell, tr: &T) -> Vec<Row> {
    let from = match &p.step {
        Step::From { choices } => {
            return choices
                .iter()
                .map(|(id, name)| Row::Project {
                    id: *id,
                    name: name.clone(),
                    here: false,
                })
                .collect();
        }
        Step::To { from } => from,
    };
    let query = p.filter.text.trim();
    let keep = |shown: &str| query.is_empty() || matches(shown, query);
    let mut out = Vec::new();
    let two = p.places.len() > 1;
    // Saindo de um de dois projetos, o item fica no outro: «Notas sem projeto» não cabe.
    if !two && keep(tr.inbox()) {
        out.push(Row::Inbox {
            here: p.places.iter().any(|(_, n)| n == INBOX_NAME),
        });
    }
    for r in &shell.projects {
        if two && r.id == from.0 {
            continue;
        }
        if keep(&r.name) {
            out.push(Row::Project {
                id: r.id,
                name: r.name.clone(),
                here: p.places.iter().any(|(id, _)| *id == r.id),
            });
        }
    }
    // O nome de um projeto que já existe (até o de onde sai) não se cria: o core recusaria.
    let taken = shell
        .projects
        .iter()
        .any(|r| ibid_core::fold::fold(&r.name) == ibid_core::fold::fold(query));
    if out.is_empty() && !query.is_empty() && !taken {
        out.push(Row::Create(query.to_owned()));
    }
    out
}

/// A primeira linha que pode ser escolhida (0 se nenhuma).
pub fn first_open(rows: &[Row]) -> usize {
    rows.iter().position(Row::open).unwrap_or(0)
}

/// A próxima linha que pode ser escolhida, para baixo ou para cima, dando a volta.
fn step(rows: &[Row], from: usize, down: bool) -> usize {
    let n = rows.len();
    (1..=n)
        .map(|i| {
            if down {
                (from + i) % n
            } else {
                (from + n - i % n) % n
            }
        })
        .find(|&i| rows[i].open())
        .unwrap_or(from)
}

/// As teclas com a lista aberta (`nav::keys`, antes de tudo): nenhuma chega à página atrás.
/// ↑ ↓ escolhem, Enter move (ou segue), Esc volta ou fecha; o resto vai para o filtro.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(p) = &mut s.picker else {
        return false;
    };
    if ev.mods.ctrl || ev.mods.alt || ev.mods.cmd {
        // `Ctrl Z` desfaz o que se escreveu no filtro, nunca um cartão.
        return false;
    }
    let all = rows(p, &s.chat.shell, &T(s.lang));
    match ev.key {
        Key::Escape => escape(s, tx),
        Key::Up | Key::Down if !all.is_empty() => {
            p.selected = step(&all, p.selected.min(all.len() - 1), ev.key == Key::Down);
            tx.scroll_into_view(format!("picker-opt-{}", p.selected));
            true
        }
        Key::Enter => {
            let i = p.selected;
            choose(s, tx, i);
            true
        }
        _ => false,
    }
}

/// Esc: do segundo passo de um item em dois projetos, volta ao primeiro; senão, fecha e
/// devolve o foco ao link.
pub fn escape(s: &mut State, tx: &mut Tx) -> bool {
    let Some(p) = &mut s.picker else {
        return false;
    };
    match &p.step {
        Step::To { from } if p.places.len() > 1 => {
            p.selected = p.places.iter().position(|c| c.0 == from.0).unwrap_or(0);
            p.step = Step::From {
                choices: p.places.clone(),
            };
            p.filter = TextEdit::new("");
            focus(tx, p);
        }
        _ => close(s, tx),
    }
    true
}

/// Fecha a lista; o foco volta ao link de onde ela abriu.
pub fn close(s: &mut State, tx: &mut Tx) {
    if let Some(p) = s.picker.take() {
        tx.focus(p.anchor, true);
    }
}

/// O filtro mudou: a primeira linha que sobra fica escolhida.
pub fn filtered(s: &mut State) {
    let tr = T(s.lang);
    if let Some(p) = &mut s.picker {
        p.selected = first_open(&rows(p, &s.chat.shell, &tr));
    }
}

/// Escolhe a linha `i`: no primeiro passo, segue para o segundo; no segundo, manda mover (uma
/// vez só, enquanto não houver resposta).
pub fn choose(s: &mut State, tx: &mut Tx, i: usize) {
    let tr = T(s.lang);
    let Some(p) = &mut s.picker else {
        return;
    };
    if p.asked.is_some() {
        return;
    }
    let all = rows(p, &s.chat.shell, &tr);
    let Some(row) = all.get(i).filter(|r| r.open()).cloned() else {
        return;
    };
    p.selected = i;
    let from = match &p.step {
        Step::From { .. } => {
            if let Row::Project { id, name, .. } = row {
                p.step = Step::To { from: (id, name) };
                p.filter = TextEdit::new("");
                p.selected = first_open(&rows(p, &s.chat.shell, &tr));
                focus(tx, p);
            }
            return;
        }
        Step::To { from } => from.0,
    };
    let to = match row {
        Row::Inbox { .. } => MoveTo::Inbox,
        Row::Project { id, .. } => MoveTo::Project(id),
        Row::Create(name) => MoveTo::New(name),
    };
    let (message, job) = (
        p.message,
        Job::Move {
            claim: p.claim,
            from,
            to,
        },
    );
    if crate::view::message::act(s, message, job.clone()) {
        let seq = s
            .chat
            .stream
            .acting
            .iter()
            .find(|(_, (m, j))| *m == message && *j == job)
            .map(|(seq, _)| *seq);
        if let Some(p) = &mut s.picker {
            p.asked = seq;
        }
    }
}

/// O trabalhador moveu o item: «Desfazer» por 8 s no lugar do link, a lista fecha e o foco vai
/// para o «Desfazer». Uma resposta a um pedido que já não vale (a mensagem saiu) some.
pub fn moved(s: &mut State, tx: &mut Tx, seq: Seq, was: ClaimId, now: ClaimId) {
    let Some((message, job)) = s.chat.stream.acting.get(&seq) else {
        return;
    };
    let message = *message;
    let tr = T(s.lang);
    if let Job::Move { to, .. } = job {
        let name = match to {
            MoveTo::Inbox => Some(tr.inbox().to_owned()),
            MoveTo::New(name) => Some(name.trim().to_owned()),
            MoveTo::Project(id) => s
                .chat
                .shell
                .projects
                .iter()
                .find(|p| p.id == *id)
                .map(|p| p.name.clone()),
        };
        if let Some(name) = name {
            tx.announce(tr.moved_to(&name), rune::LiveRegion::Polite);
        }
    }
    s.moved = Some(Moved {
        was,
        now,
        until: tx.clock() + UNDO_FOR,
        what: Took::Move,
    });
    s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
    if s.picker.as_ref().is_some_and(|p| p.asked == Some(seq)) {
        s.picker = None;
        tx.focus_when_shown(undo_key(now, message), true);
    }
}

/// O pedido de mover respondeu (terminou ou não deu): a lista que esperava por ele fecha.
pub fn answered(s: &mut State, tx: &mut Tx, seq: Seq) {
    if s.picker.as_ref().is_some_and(|p| p.asked == Some(seq)) {
        close(s, tx);
    }
}

/// A cada quadro: passados os 8 s, o «Desfazer» sai e o link volta. Diz se mudou e quanto falta.
pub fn tick(moved: &mut Option<Moved>, t: f64) -> (bool, Option<f64>) {
    match moved {
        Some(m) if t >= m.until => {
            *moved = None;
            (true, None)
        }
        Some(m) => (false, Some(m.until - t)),
        None => (false, None),
    }
}

/// «Desfazer» depois de mover: retrata a cópia movida. O botão fica (desligado) até a resposta.
pub fn undo(s: &mut State, message: MessageId, now: ClaimId) {
    crate::view::message::act(s, message, Job::UndoItem(now));
}

/// Um pedido da linha do item não deu: o leitor de tela ouve o mesmo que a linha diz.
pub fn failed(s: &State, tx: &mut Tx, seq: Seq, e: &crate::worker::JobError) {
    let Some((_, job)) = s.chat.stream.acting.get(&seq) else {
        return;
    };
    let tr = T(s.lang);
    let (what, why) = match job {
        Job::Move { .. } => crate::view::picker::not_moved(&s.chat, job, e, &tr),
        _ => return,
    };
    tx.announce(tr.failed_because(what, &why), rune::LiveRegion::Polite);
}

/// O «Desfazer» de 8 s respondeu (deu ou não): o botão sai; se não deu, a linha diz por quê.
pub fn undo_answered(s: &mut State, seq: Seq) {
    let Some((_, Job::UndoItem(now))) = s.chat.stream.acting.get(&seq) else {
        return;
    };
    if s.moved.as_ref().is_some_and(|m| m.now == *now) {
        s.moved = None;
    }
}

/// «Tentar de novo» de um movimento que não deu, para o mesmo destino. Se o projeto de «Criar»
/// já foi criado (o movimento é que falhou), vai para ele, sem criar de novo.
pub fn retry(s: &mut State, message: MessageId, job: &Job) {
    let job =
        match job {
            Job::Move {
                claim,
                from,
                to: MoveTo::New(name),
            } => {
                let made =
                    s.chat.shell.projects.iter().find(|p| {
                        ibid_core::fold::fold(&p.name) == ibid_core::fold::fold(name.trim())
                    });
                match made {
                    Some(p) => Job::Move {
                        claim: *claim,
                        from: *from,
                        to: MoveTo::Project(p.id),
                    },
                    None => job.clone(),
                }
            }
            _ => job.clone(),
        };
    crate::view::message::act(s, message, job);
}

#[cfg(test)]
mod tests {
    use ibid_core::card::CardLine;
    use ibid_core::model::INBOX_NAME;

    use super::{Picker, Row, Step, first_open, new, rows};
    use crate::i18n::{Lang, T};
    use crate::sample::{Notes, item, project_id, reply};
    use crate::state::Chat;

    /// A primeira linha do cartão `id` das notas.
    fn line_of(chat: &Chat, text: &str) -> CardLine {
        chat.stream
            .cards
            .iter()
            .flat_map(|c| &c.lines)
            .find(|l| l.claim.text == text)
            .unwrap_or_else(|| panic!("sem o item {text}"))
            .clone()
    }

    fn names(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| match r {
                Row::Inbox { here } => {
                    format!("Notas sem projeto{}", if *here { " *" } else { "" })
                }
                Row::Project { name, here, .. } => {
                    format!("{name}{}", if *here { " *" } else { "" })
                }
                Row::Create(q) => format!("+{q}"),
            })
            .collect()
    }

    fn notes() -> Notes {
        let n = Notes::new();
        for p in [
            "notas",
            "api",
            "site-institucional-da-cooperativa-2027",
            "site-antigo-wordpress",
            "água viva",
        ] {
            n.project(p);
        }
        n.note(
            "lembrar de renovar o domínio",
            Some(Ok(reply(
                &[item("task", "Renovar o domínio", &[])],
                &[],
                None,
            ))),
        );
        n.note(
            "#api trocar a auth",
            Some(Ok(reply(
                &[item("decision", "Auth por device flow", &["api"])],
                &[],
                None,
            ))),
        );
        n.note(
            "#notas e #api: gh nos dois",
            Some(Ok(reply(
                &[item(
                    "decision",
                    "Autenticação via gh CLI",
                    &["notas", "api"],
                )],
                &[],
                None,
            ))),
        );
        n
    }

    fn picker(chat: &Chat, text: &str) -> Picker {
        new(&line_of(chat, text), "anchor").unwrap()
    }

    fn typed(mut p: Picker, q: &str) -> Picker {
        p.filter = rune::TextEdit::new(q);
        p
    }

    #[test]
    fn the_inbox_comes_first_and_the_project_it_is_in_is_marked_and_skipped() {
        let n = notes();
        let chat = n.chat();
        let tr = T(Lang::Pt);
        let p = picker(&chat, "Renovar o domínio");
        assert!(matches!(&p.step, Step::To { from } if from.1 == INBOX_NAME));
        let all = rows(&p, &chat.shell, &tr);
        assert_eq!(
            names(&all),
            [
                "Notas sem projeto *",
                "água viva",
                "api",
                "notas",
                "site-antigo-wordpress",
                "site-institucional-da-cooperativa-2027"
            ]
        );
        assert_eq!(first_open(&all), 1, "a primeira que pode ser escolhida");
        let p = picker(&chat, "Auth por device flow");
        let all = rows(&p, &chat.shell, &tr);
        assert_eq!(names(&all)[2], "api *");
        assert_eq!(first_open(&all), 0, "Notas sem projeto pode ser escolhida");
    }

    #[test]
    fn typing_filters_by_the_start_of_any_word_without_case_or_accents() {
        let n = notes();
        let chat = n.chat();
        let tr = T(Lang::Pt);
        let base = || picker(&chat, "Auth por device flow");
        assert_eq!(
            names(&rows(&typed(base(), "site"), &chat.shell, &tr)),
            [
                "site-antigo-wordpress",
                "site-institucional-da-cooperativa-2027"
            ]
        );
        assert_eq!(
            names(&rows(&typed(base(), "AGUA"), &chat.shell, &tr)),
            ["água viva"]
        );
        assert_eq!(
            names(&rows(&typed(base(), "viva"), &chat.shell, &tr)),
            ["água viva"],
            "o começo de qualquer palavra"
        );
        assert_eq!(
            names(&rows(&typed(base(), "sem proj"), &chat.shell, &tr)),
            ["Notas sem projeto"]
        );
        assert_eq!(
            rows(&typed(base(), " relat "), &chat.shell, &tr),
            [Row::Create("relat".into())]
        );
        assert!(
            names(&rows(&typed(base(), "ite"), &chat.shell, &tr))
                .iter()
                .all(|r| r.starts_with('+')),
            "o meio da palavra não casa"
        );
    }

    #[test]
    fn an_item_in_two_projects_first_asks_which_it_leaves_then_marks_the_other() {
        let n = notes();
        let chat = n.chat();
        let tr = T(Lang::Pt);
        let mut p = picker(&chat, "Autenticação via gh CLI");
        assert!(matches!(p.step, Step::From { .. }));
        assert_eq!(names(&rows(&p, &chat.shell, &tr)), ["notas", "api"]);
        let api = project_id(&n, "api");
        p.step = Step::To {
            from: (api, "api".into()),
        };
        let all = rows(&p, &chat.shell, &tr);
        assert_eq!(
            names(&all),
            [
                "água viva",
                "notas *",
                "site-antigo-wordpress",
                "site-institucional-da-cooperativa-2027"
            ],
            "sem api, de onde sai, e sem Notas sem projeto (board 09); notas já está"
        );
        // Finding 4: o nome de um projeto que existe (até o de onde sai) não vira «Criar».
        for q in ["api", "API", "Notas"] {
            assert!(
                !rows(
                    &typed(
                        new(&line_of(&chat, "Autenticação via gh CLI"), "a")
                            .map(|mut p| {
                                p.step = Step::To {
                                    from: (api, "api".into()),
                                };
                                p
                            })
                            .unwrap(),
                        q
                    ),
                    &chat.shell,
                    &tr
                )
                .iter()
                .any(|r| matches!(r, Row::Create(_))),
                "sem «Criar o projeto \"{q}\"»"
            );
        }
        let one = picker(&chat, "Auth por device flow");
        assert_eq!(
            names(&rows(&typed(one, "água VIVA"), &chat.shell, &tr)),
            ["água viva"]
        );
    }

    /// Finding 5: o item num projeto fundido em outro: o que sobrou aparece «está aqui».
    #[test]
    fn a_merged_project_marks_its_survivor_as_here() {
        let n = notes();
        let api = project_id(&n, "api");
        n.project("velho");
        let velho = project_id(&n, "velho");
        n.note(
            "#velho a reunião é na sexta",
            Some(Ok(reply(
                &[item("fact", "A reunião é na sexta", &["velho"])],
                &[],
                None,
            ))),
        );
        pollster::block_on(ibid_core::usecases::merge(n.store(), n.clock(), velho, api)).unwrap();
        let chat = n.chat();
        let tr = T(Lang::Pt);
        let all = rows(&picker(&chat, "A reunião é na sexta"), &chat.shell, &tr);
        assert!(
            names(&all).contains(&"api *".to_owned()),
            "{:?}",
            names(&all)
        );
    }
}
