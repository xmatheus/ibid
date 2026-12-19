//! A página de um projeto (e a de "Notas sem projeto"): o que o trabalhador leu, o pedido em
//! andamento, a nota escrita nela, o que a pessoa abriu e a linha escolhida pelo teclado.

use std::collections::{HashMap, HashSet};

use ibid_core::card::CardLine;
use ibid_core::fold::fold;
use ibid_core::host::ItemRef;
use ibid_core::ids::{ClaimId, EntityId, MessageId};
use ibid_core::model::ClaimKind;
use ibid_core::project_page::{ProjectPage, SECTION_FIRST, SECTION_STEP, Section};
use ibid_core::usecases::valid_name;
use rune::{Key, KeyEvent, Tx};

use crate::compose_text::note_text;
use crate::state::{Screen, State};
use crate::worker::{Job, Seq};

/// Uma linha da página que as setas percorrem.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RowKey {
    /// A linha das notas marcadas com o projeto que ficaram sem organizar.
    Unorganized,
    Item(ClaimId),
    /// Uma issue ou PR, aberto ou fechado nesta semana.
    Host(ItemRef),
}

impl RowKey {
    /// A chave da linha na árvore da janela.
    pub fn key(&self) -> String {
        match self {
            RowKey::Unorganized => "unorganized".into(),
            RowKey::Item(id) => format!("row-{}", id.0),
            RowKey::Host(at) => format!("issue-{at}"),
        }
    }
}

pub struct ProjectScreen {
    /// O projeto; `None` é "Notas sem projeto", que pode ainda não existir no banco.
    pub id: Option<EntityId>,
    /// O nome como está na barra lateral: o título antes de a página chegar.
    pub name: String,
    /// O que o trabalhador leu; `None` antes de chegar, ou se o projeto não existe mais.
    pub page: Option<ProjectPage>,
    /// O pedido da página ainda sem resposta.
    pub asked: Option<Seq>,
    /// O último pedido da página não deu: o banco não respondeu.
    pub failed: bool,
    /// Alguma resposta chegou: sem ela (o pedido nem saiu, a janela fechando), a página não diz
    /// que o projeto sumiu nem que está vazia.
    pub answered: bool,
    /// O pedido da última nota escrita nesta página, até ela ser guardada.
    pub sending: Option<Seq>,
    /// A última nota escrita nesta página e guardada: o `Ctrl Z` daqui só age nela.
    pub sent_here: Option<MessageId>,
    /// A linha escolhida pelo teclado (ou pelo clique): o fundo de escolhida.
    pub selected: Option<RowKey>,
    /// Quantas linhas cada seção mostra além das `SECTION_FIRST`.
    pub shown: HashMap<ClaimKind, usize>,
    /// As seções com o que não vale mais aberto.
    pub past_open: HashSet<ClaimKind>,
    /// A issue ou PR aberto com os itens que o citam embaixo.
    pub host_open: Option<ItemRef>,
    /// «2 fecharam nesta semana» aberto.
    pub closed_open: bool,
    /// A chave a rolar até a vista no próximo quadro (`events::poll`): a página que abre num
    /// lugar dela.
    pub reveal: Option<String>,
    /// As setas e o Enter da página agem agora (o foco numa linha, ou em lugar nenhum): a dica
    /// de teclas só aparece assim. Conferido a cada quadro (`events::poll`).
    pub keys_act: bool,
}

impl ProjectScreen {
    /// A página de `id` (ou de "Notas sem projeto"), ainda sem nada lido.
    pub fn new(id: Option<EntityId>, name: String) -> Self {
        Self {
            id,
            name,
            page: None,
            asked: None,
            failed: false,
            answered: false,
            sending: None,
            sent_here: None,
            selected: None,
            shown: HashMap::new(),
            past_open: HashSet::new(),
            host_open: None,
            closed_open: false,
            reveal: None,
            keys_act: true,
        }
    }

    /// Quantas linhas da seção `kind`, de `total`, estão à mostra.
    pub fn visible(&self, kind: ClaimKind, total: usize) -> usize {
        (SECTION_FIRST + self.shown.get(&kind).copied().unwrap_or(0)).min(total)
    }

    /// É a página de "Notas sem projeto".
    pub fn inbox(&self) -> bool {
        self.id.is_none() || self.page.as_ref().is_some_and(|p| p.inbox)
    }

    /// O projeto não existe mais: a resposta chegou sem página.
    pub fn gone(&self) -> bool {
        !self.inbox()
            && self.answered
            && self.page.is_none()
            && self.asked.is_none()
            && !self.failed
    }

    /// O nome como está gravado: o da página, ou o da barra lateral antes de ela chegar.
    pub fn stored_name(&self) -> &str {
        self.page.as_ref().map_or(&self.name, |p| &p.project.name)
    }

    /// A nota escrita nesta página: com a marcação do projeto no fim, escrita como o core a lê
    /// (`#"água viva"`), a não ser que ela já marque o projeto. Em "Notas sem projeto", como veio.
    pub fn tagged(&self, note: &str) -> String {
        let name = self.stored_name();
        // Uma marcação que não leria o projeto (ou o projeto que sumiu) não entra.
        if self.inbox() || self.gone() || name.is_empty() || !valid_name(name) {
            return note.to_owned();
        }
        let already = crate::view::composer::tagged_projects(note)
            .iter()
            .any(|n| fold(n) == fold(name));
        if already {
            return note.to_owned();
        }
        let label = format!("#{name}");
        let tag = note_text(&label, &[(0..label.len(), label.clone())]);
        let sep = if note.is_empty() || note.ends_with(char::is_whitespace) {
            ""
        } else {
            " "
        };
        format!("{note}{sep}{tag}")
    }
}

/// O que a seção lista, na ordem do core.
pub fn listed(s: &Section) -> Vec<&CardLine> {
    s.listed()
}

/// O que não vale mais na seção: substituídos, concluídos e desfeitos, nessa ordem.
pub fn past(s: &Section) -> impl Iterator<Item = &CardLine> {
    s.replaced.iter().chain(&s.concluded).chain(&s.undone)
}

/// Quantas linhas «Mostrar mais» acrescenta, com `hidden` escondidas: todas até 50, senão 50.
pub fn more_step(hidden: usize) -> usize {
    hidden.min(SECTION_STEP)
}

/// Toda linha à mostra, de cima para baixo: o que ↑ e ↓ percorrem.
pub fn rows(p: &ProjectScreen) -> Vec<RowKey> {
    let Some(page) = &p.page else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if !page.unorganized.is_empty() {
        out.push(RowKey::Unorganized);
    }
    for s in &page.sections {
        let l = listed(s);
        let n = p.visible(s.kind, l.len());
        out.extend(l[..n].iter().map(|l| RowKey::Item(l.claim.id)));
        if p.past_open.contains(&s.kind) {
            out.extend(past(s).map(|l| RowKey::Item(l.claim.id)));
        }
    }
    if !page.repos.is_empty() {
        out.extend(
            page.host_items
                .iter()
                .map(|h| RowKey::Host(h.item.at.clone())),
        );
        if p.closed_open {
            out.extend(
                page.recently_closed
                    .iter()
                    .map(|i| RowKey::Host(i.at.clone())),
            );
        }
    }
    out
}

/// A linha depois (`down`) ou antes de `from` em `rows`; sem `from`, a primeira (ou a última).
/// Nas pontas, fica.
pub fn step(rows: &[RowKey], from: Option<&RowKey>, down: bool) -> Option<RowKey> {
    let last = rows.len().checked_sub(1)?;
    let at = from.and_then(|f| rows.iter().position(|r| r == f));
    let i = match (at, down) {
        (None, true) => 0,
        (None, false) => last,
        (Some(i), true) => (i + 1).min(last),
        (Some(i), false) => i.saturating_sub(1),
    };
    Some(rows[i].clone())
}

/// Escolhe a linha `row`: o fundo de escolhida, o foco nela e à vista.
pub fn choose(p: &mut ProjectScreen, tx: &mut Tx, row: RowKey) {
    let key = row.key();
    p.selected = Some(row);
    tx.focus(key.clone(), true);
    tx.scroll_into_view(key);
}

/// Escolhe o item `id` e mostra a seção dele até ele, se estiver escondido; um que não vale
/// mais abre antes o «Não valem mais» da seção.
pub fn reveal(p: &mut ProjectScreen, tx: &mut Tx, id: ClaimId) {
    let Some(page) = &p.page else {
        return;
    };
    for s in &page.sections {
        if let Some(i) = listed(s).iter().position(|l| l.claim.id == id) {
            let extra = (i + 1).saturating_sub(SECTION_FIRST);
            let shown = p.shown.entry(s.kind).or_default();
            *shown = (*shown).max(extra);
        } else if past(s).any(|l| l.claim.id == id) {
            p.past_open.insert(s.kind);
        }
    }
    choose(p, tx, RowKey::Item(id));
}

/// O que a linha `row` faz com Enter (`ctrl`: Ctrl Enter): o item fica escolhido e abre no
/// painel do item; a issue ou PR mostra os itens que a citam, ou, com Ctrl, abre no navegador;
/// a linha das notas sem organizar leva ao chat, na mais nova.
pub fn enter(s: &mut State, tx: &mut Tx, row: RowKey, ctrl: bool) {
    let Screen::Project(p) = &mut s.screen else {
        return;
    };
    match row {
        RowKey::Item(id) if !ctrl => {
            let key = row.key();
            p.selected = Some(row);
            crate::screens::item::open(s, tx, id, &key);
        }
        RowKey::Host(at) if ctrl => {
            let url = p.page.as_ref().and_then(|page| {
                page.host_items
                    .iter()
                    .map(|h| &h.item)
                    .chain(&page.recently_closed)
                    .find(|i| i.at == at)
                    .map(|i| i.url.clone())
            });
            if let Some(url) = url.filter(|u| !u.is_empty()) {
                (s.open_url)(&url);
            }
        }
        RowKey::Host(at) => {
            p.host_open = if p.host_open.as_ref() == Some(&at) {
                None
            } else {
                Some(at.clone())
            };
            p.selected = Some(RowKey::Host(at));
        }
        RowKey::Unorganized if !ctrl => {
            let newest = p.page.as_ref().and_then(|page| page.unorganized.first());
            if let Some(m) = newest.map(|m| m.id) {
                crate::nav::go(s, tx, crate::nav::Dest::ChatAt(m));
            }
        }
        RowKey::Item(_) | RowKey::Unorganized => {}
    }
}

/// ↑ ↓ e Enter na página, com o foco nela e não num campo: as setas andam por `rows()` (de
/// seção em seção) e põem a linha à vista; Enter (e Ctrl Enter) age na linha com o foco.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let c = &s.chat;
    let covered = c.shell.drawer
        || c.stream.menu.is_some()
        || c.stream.purge.is_some()
        || s.settings.model_menu.is_some();
    let Screen::Project(p) = &mut s.screen else {
        return false;
    };
    // Com o foco num campo (que não é uma linha), as teclas seguem para ele: ver `on_row`.
    if covered || ev.mods.alt || ev.mods.shift {
        return false;
    }
    let all = rows(p);
    let focused = tx.focused().map(str::to_owned);
    let on_row = focused
        .as_deref()
        .and_then(|k| all.iter().find(|r| r.key() == k))
        .cloned();
    let ctrl = ev.mods.ctrl || ev.mods.cmd;
    match ev.key {
        Key::Up | Key::Down if !ctrl => {
            // O foco num controle da página (um link), não numa linha: a tecla segue para ele.
            if focused.is_some() && on_row.is_none() {
                return false;
            }
            let from = on_row.or_else(|| p.selected.clone());
            match step(&all, from.as_ref(), ev.key == Key::Down) {
                Some(next) => {
                    choose(p, tx, next);
                    true
                }
                None => false,
            }
        }
        Key::Enter => match on_row {
            Some(row) => {
                enter(s, tx, row, ctrl);
                true
            }
            None => false,
        },
        _ => false,
    }
}

/// A página que a tela de projeto aberta mostra, se é essa a tela.
fn open(s: &mut State) -> Option<&mut ProjectScreen> {
    match &mut s.screen {
        Screen::Project(p) => Some(p),
        _ => None,
    }
}

/// A resposta do pedido `seq`: só entra se é o último pedido da página aberta; a de outro
/// projeto, ou de um pedido mais antigo, é deixada de lado.
pub fn landed(s: &mut State, seq: Seq, page: Option<ProjectPage>) {
    if let Some(p) = open(s).filter(|p| p.asked == Some(seq)) {
        p.page = page;
        p.asked = None;
        p.failed = false;
        p.answered = true;
    }
}

/// O pedido `seq` não deu; diz se era o da página aberta.
pub fn failed(s: &mut State, seq: Seq) -> bool {
    match open(s).filter(|p| p.asked == Some(seq)) {
        Some(p) => {
            p.asked = None;
            p.failed = true;
            true
        }
        None => false,
    }
}

/// Pede a página de novo (ao abrir, em «Tentar de novo» e quando a barra lateral muda); sem
/// trabalhador (cenas), nada.
pub fn refresh(s: &mut State) {
    let State {
        screen,
        worker,
        page_asks,
        ..
    } = s;
    let (Screen::Project(p), Some(w)) = (screen, worker.as_ref()) else {
        return;
    };
    let job = match p.id {
        Some(id) => Job::Project(id),
        None => Job::Inbox,
    };
    if let Ok(seq) = w.send(job) {
        p.asked = Some(seq);
        p.failed = false;
        page_asks.insert(seq);
    }
}

/// A nota do pedido `seq` foi guardada como `id`: se foi escrita nesta página, é a do `Ctrl Z`.
pub fn captured(s: &mut State, seq: Seq, id: MessageId) {
    if let Some(p) = open(s).filter(|p| p.sending == Some(seq)) {
        p.sending = None;
        p.sent_here = Some(id);
    }
}

/// O pedido `seq` da nota escrita nesta página não deu.
pub fn not_captured(s: &mut State, seq: Seq) {
    if let Some(p) = open(s).filter(|p| p.sending == Some(seq)) {
        p.sending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::ProjectScreen;

    fn on(name: &str) -> ProjectScreen {
        let id = ibid_core::ids::EntityId::new(chrono::Utc::now());
        ProjectScreen::new(Some(id), name.into())
    }

    #[test]
    fn a_note_written_on_a_page_gets_the_tag_once() {
        let p = on("água viva");
        assert_eq!(
            p.tagged("rever a migração"),
            r#"rever a migração #"água viva""#
        );
        assert_eq!(
            p.tagged("rever a migração\n"),
            "rever a migração\n#\"água viva\""
        );
        assert_eq!(
            p.tagged(r#"ação do #"Água Viva" amanhã"#),
            r#"ação do #"Água Viva" amanhã"#,
            "já marca o projeto"
        );
        assert_eq!(
            on("notas").tagged("não é só trocar"),
            "não é só trocar #notas"
        );
        assert_eq!(
            on("notas").tagged("#notas não é só trocar"),
            "#notas não é só trocar"
        );
        // Sem nome que uma marcação leia, ou o projeto que não existe mais: sem marcação.
        assert_eq!(on("").tagged("migração"), "migração");
        assert_eq!(on("#notas").tagged("migração"), "migração");
        let mut gone = on("notas");
        gone.answered = true;
        assert_eq!(gone.tagged("migração"), "migração", "não existe mais");
        let inbox = ProjectScreen::new(None, String::new());
        assert_eq!(
            inbox.tagged("migração"),
            "migração",
            "Notas sem projeto: como veio"
        );
    }

    use super::{RowKey, listed, past, rows, step};
    use ibid_core::model::ClaimKind;
    use ibid_core::project_page::SECTION_STEP;

    /// A página de `projeto/01` como o trabalhador a lê.
    fn board() -> ProjectScreen {
        let (notes, id) = crate::sample::project_01();
        let mut p = ProjectScreen::new(Some(id), crate::sample::SITE.into());
        p.page = Some(crate::sample::page(&notes, id));
        p.answered = true;
        p
    }

    fn section(p: &ProjectScreen, k: ClaimKind) -> &ibid_core::project_page::Section {
        let page = p.page.as_ref().unwrap();
        page.sections.iter().find(|s| s.kind == k).unwrap()
    }

    /// Os números do board saem das notas de exemplo, pelo core.
    #[test]
    fn the_sample_page_has_the_numbers_of_the_board() {
        let p = board();
        let count = |k| {
            let s = section(&p, k);
            (
                listed(s).len(),
                s.replaced.len(),
                s.concluded.len(),
                s.undone.len(),
            )
        };
        assert_eq!(count(ClaimKind::Decision), (9, 3, 0, 0));
        assert_eq!(count(ClaimKind::Task), (14, 0, 9, 1));
        assert_eq!(count(ClaimKind::Question), (5, 0, 0, 0));
        assert_eq!(count(ClaimKind::Fact), (7, 2, 0, 0));
        assert_eq!(count(ClaimKind::Idea), (2, 0, 0, 0));
        assert_eq!(section(&p, ClaimKind::Decision).pending.len(), 1);
        let page = p.page.as_ref().unwrap();
        assert_eq!(page.host_items.len(), 6);
        assert_eq!(page.recently_closed.len(), 2);
        assert_eq!(page.unorganized.len(), 1);
        assert_eq!(
            page.stale.len(),
            1,
            "o PR #43 entrou depois da tarefa que o cita"
        );
        assert_eq!(page.repos.len(), 2);
    }

    #[test]
    fn rows_go_from_the_unorganized_note_through_each_section_to_the_issues() {
        let p = board();
        let r = rows(&p);
        assert_eq!(r[0], RowKey::Unorganized);
        // Quatro de cada seção com mais de quatro, todas das outras, e as seis issues e PRs.
        assert_eq!(r.len(), 1 + 4 + 4 + 4 + 4 + 2 + 6);
        let first_task = listed(section(&p, ClaimKind::Task))[0].claim.id;
        assert_eq!(r[5], RowKey::Item(first_task));
        assert!(matches!(r[r.len() - 6], RowKey::Host(_)));
        // ↓ na última decisão à mostra vai para a primeira tarefa.
        assert_eq!(step(&r, Some(&r[4]), true), Some(RowKey::Item(first_task)));
        assert_eq!(step(&r, Some(&r[5]), false), Some(r[4].clone()));
        assert_eq!(step(&r, None, true), Some(RowKey::Unorganized));
    }

    #[test]
    fn more_and_past_extend_the_rows_in_place() {
        let mut p = board();
        let before = rows(&p);
        p.shown.insert(ClaimKind::Decision, SECTION_STEP);
        let more = rows(&p);
        assert_eq!(more.len(), before.len() + 5, "as nove decisões");
        assert_eq!(more[..5], before[..5]);
        assert_eq!(more[10..], before[5..], "as tarefas logo depois");
        p.past_open.insert(ClaimKind::Decision);
        let with_past = rows(&p);
        let replaced: Vec<RowKey> = past(section(&p, ClaimKind::Decision))
            .map(|l| RowKey::Item(l.claim.id))
            .collect();
        assert_eq!(with_past[10..13], replaced[..], "sob as que valem");
        assert_eq!(with_past[13..], before[5..]);
        p.closed_open = true;
        assert_eq!(rows(&p).len(), with_past.len() + 2);
    }
}
