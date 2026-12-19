//! «Novo projeto» (board `novo-projeto/01`): criar à mão, pelo nome, ou a partir dos repositórios
//! do GitHub que a pessoa escolhe; a mesma lista, sozinha, é «Ligar repositórios» num projeto.
//! Nada chama o `gh` antes de a pessoa pedir a lista. Diálogo por cima da tela: a tela de baixo
//! não muda nem recebe teclas enquanto ele está aberto.

use chrono::{DateTime, Utc};
use ibid_core::fold::fold;
use ibid_core::host::RepoRef;
use ibid_core::ids::EntityId;
use ibid_core::ports::HostError;
use ibid_core::usecases::{
    ImportError, NameError, RepoRow, Taken, project_name_problem, valid_name,
};
use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::compose_text::note_text;
use crate::nav::{Dest, go};
use crate::state::State;
use crate::worker::{Job, JobError, ReposError, Seq};

/// O campo do nome, o do filtro e o controle dos dois jeitos.
pub const NAME: &str = "np-name";
pub const FILTER: &str = "np-filter";
pub const WAYS: &str = "np-ways";
/// A caixa do que não deu: recebe o foco e rola pelas setas.
pub const FAILS: &str = "np-fails";

/// Quantas linhas a lista desenha no máximo: o filtro acha as outras.
pub const SHOWN: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    ByHand,
    FromRepos,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Purpose {
    Create,
    /// Só a lista, com o título «Ligar repositórios».
    Link {
        project: EntityId,
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Repos {
    /// O pedido da lista, ainda sem resposta.
    Asking(Seq),
    Listed(Vec<RepoRow>),
    NoGh,
    /// O `gh` sem conta (`HostError::Unavailable`, como a leitura do GitHub trata).
    NoAccount,
    /// O GitHub (ou o `gh`) não deu, e quando (relógio de parede).
    Failed {
        why: HostError,
        at: DateTime<Utc>,
    },
    /// O banco de notas não respondeu ao marcar os já tomados.
    Store,
    /// Um erro do ibid interrompeu a leitura.
    Broke,
}

pub struct NewProject {
    pub purpose: Purpose,
    pub way: Way,
    pub name: TextEdit,
    pub name_error: Option<NameError>,
    /// `None`: a lista ainda não foi pedida.
    pub repos: Option<Repos>,
    pub filter: TextEdit,
    /// Na ordem em que foram marcados.
    pub marked: Vec<RepoRef>,
    /// A linha escolhida, entre as que `visible` devolve.
    pub selected: usize,
    /// O pedido de criar (ou ligar) ainda sem resposta: fechar e um segundo aperto esperam.
    pub creating: Option<Seq>,
    /// Os que não viraram projeto (ou não foram ligados) no último pedido, e por quê.
    pub not_made: Vec<(RepoRef, ImportError)>,
    /// O último pedido de criar quebrou no meio (um erro do ibid).
    pub broke: bool,
    /// Ligados no último pedido, mas a leitura destes não deu (a ligação fica).
    pub unread: Vec<(RepoRef, HostError)>,
    /// Quem tinha o foco ao abrir: volta para ele ao fechar.
    pub back_to: Option<String>,
}

impl NewProject {
    pub(crate) fn new(purpose: Purpose, back_to: Option<String>) -> Self {
        let way = match purpose {
            Purpose::Create => Way::ByHand,
            Purpose::Link { .. } => Way::FromRepos,
        };
        Self {
            purpose,
            way,
            name: TextEdit::new(""),
            name_error: None,
            repos: None,
            filter: TextEdit::new(""),
            marked: Vec::new(),
            selected: 0,
            creating: None,
            not_made: Vec::new(),
            broke: false,
            unread: Vec::new(),
            back_to,
        }
    }

    /// O projeto a que a lista liga, em «Ligar repositórios».
    pub fn linking(&self) -> Option<EntityId> {
        match &self.purpose {
            Purpose::Link { project, .. } => Some(*project),
            Purpose::Create => None,
        }
    }

    /// A linha pode ser marcada (ou desmarcada): livre para virar projeto; em «Ligar
    /// repositórios», todas (desmarcar um já ligado o desliga deste projeto).
    pub fn markable(&self, row: &RepoRow) -> bool {
        match self.purpose {
            Purpose::Create => row.taken.is_none(),
            Purpose::Link { .. } => true,
        }
    }

    /// Os ligados a este projeto quando a lista veio.
    fn here(&self) -> Vec<RepoRef> {
        match &self.repos {
            Some(Repos::Listed(rows)) => rows
                .iter()
                .filter(|r| r.taken == Some(Taken::Here))
                .map(|r| r.repo.clone())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Em «Ligar repositórios»: os marcados que ainda não estão ligados, e os ligados que foram
    /// desmarcados.
    pub fn changes(&self) -> (Vec<RepoRef>, Vec<RepoRef>) {
        let here = self.here();
        let link = self
            .marked
            .iter()
            .filter(|r| !here.contains(r))
            .cloned()
            .collect();
        let unlink = here
            .into_iter()
            .filter(|r| !self.marked.contains(r))
            .collect();
        (link, unlink)
    }

    /// O nome digitado, sem espaços nas pontas.
    pub fn typed(&self) -> &str {
        self.name.text.trim()
    }

    /// A marcação que a nota escreveria para o nome digitado (`#"reforma da sede"`).
    pub fn tag(&self) -> Option<String> {
        let name = self.typed();
        (!name.is_empty() && valid_name(name)).then(|| {
            let label = format!("#{name}");
            note_text(&label, &[(0..label.len(), label.clone())])
        })
    }

    /// «Criar projeto» pode ser apertado.
    pub fn can_create_by_hand(&self) -> bool {
        !self.typed().is_empty()
            && self.creating.is_none()
            && !matches!(
                self.name_error,
                Some(NameError::Invalid | NameError::Taken | NameError::Reserved)
            )
    }
}

/// O que a lista mostra: as linhas cujo `dono/nome` tem o filtro, sem caixa nem acento.
pub fn visible(n: &NewProject) -> Vec<&RepoRow> {
    let Some(Repos::Listed(rows)) = &n.repos else {
        return Vec::new();
    };
    let q = fold(n.filter.text.trim());
    rows.iter()
        .filter(|r| q.is_empty() || fold(&r.repo.to_string()).contains(&q))
        .collect()
}

/// Abre o diálogo por cima da tela. Criar abre em «Criar à mão», com o foco no nome, e não pede
/// nada ao `gh`; ligar abre só a lista e a pede.
pub fn open(s: &mut State, tx: &mut Tx, purpose: Purpose) {
    if !s.screen.live() || s.new_project.is_some() {
        return;
    }
    // Uma camada por vez: a lista de projetos de um item fecha (ela prende teclas e cliques).
    s.picker = None;
    // Aberto da busca: o campo dela some; o foco volta a quem abriu a busca.
    let back_to = tx
        .focused()
        .filter(|k| !k.starts_with("palette"))
        .map(str::to_owned);
    let link = matches!(purpose, Purpose::Link { .. });
    let mut n = NewProject::new(purpose, back_to);
    if link {
        n.filter.focused = true;
    } else {
        n.name.focused = true;
    }
    s.new_project = Some(n);
    if link {
        ask(s);
        tx.focus_when_shown(FILTER, false);
    } else {
        tx.focus_when_shown(NAME, false);
    }
}

/// «Ligar a api» numa linha de repositório: o diálogo vira «Ligar repositórios» desse projeto,
/// com o repositório já marcado.
pub fn link_to(s: &mut State, tx: &mut Tx, project: EntityId, name: String, repo: RepoRef) {
    let Some(back_to) = s.new_project.as_ref().map(|n| n.back_to.clone()) else {
        return;
    };
    if s.new_project.as_ref().is_some_and(|n| n.creating.is_some()) {
        return;
    }
    s.new_project = None;
    open(s, tx, Purpose::Link { project, name });
    if let Some(n) = &mut s.new_project {
        n.back_to = back_to;
        n.marked.push(repo);
    }
}

/// `Esc` ou «Cancelar»: fecha e devolve o foco. Recusado enquanto cria.
pub fn close(s: &mut State, tx: &mut Tx) {
    if s.new_project.as_ref().is_some_and(|n| n.creating.is_some()) {
        return;
    }
    if let Some(n) = s.new_project.take() {
        tx.focus(n.back_to.as_deref().unwrap_or("field"), false);
    }
}

/// Pede a lista de repositórios (a primeira vez, ou de novo pelos botões dos estados).
pub fn ask(s: &mut State) {
    let (Some(n), Some(w)) = (&mut s.new_project, &s.worker) else {
        return;
    };
    if n.creating.is_some() {
        return;
    }
    if let Ok(seq) = w.send(Job::Repos(n.linking())) {
        n.repos = Some(Repos::Asking(seq));
        s.new_project_asks.insert(seq);
    }
}

/// Troca de jeito; a lista é pedida na primeira vez que a pessoa escolhe o segundo.
/// As teclas da lista (↑ ↓, Espaço, `Ctrl ↵`) ficam no filtro: com a lista lida, ele recebe o
/// foco; antes, quando ela chegar (`listed`).
pub fn switch(s: &mut State, tx: &mut Tx, way: Way) {
    let Some(n) = &mut s.new_project else {
        return;
    };
    if n.creating.is_some() || n.linking().is_some() || n.way == way {
        return;
    }
    n.way = way;
    match way {
        Way::FromRepos if n.repos.is_none() => ask(s),
        Way::FromRepos => {
            if matches!(n.repos, Some(Repos::Listed(_))) {
                tx.focus_when_shown(FILTER, false);
            }
        }
        Way::ByHand => tx.focus_when_shown(NAME, false),
    }
}

/// O nome mudou: o erro é conferido de novo, como o core vai conferir ao criar.
pub fn name_edited(s: &mut State) {
    let Some(n) = &mut s.new_project else {
        return;
    };
    n.broke = false;
    let taken: Vec<&str> = s
        .chat
        .shell
        .projects
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    // A regra do core, a mesma de `create_project`; vazio ainda não é erro para mostrar.
    n.name_error =
        project_name_problem(n.name.text.trim(), &taken).filter(|e| *e != NameError::Empty);
}

/// O filtro mudou: a escolha volta à primeira linha que pode ser marcada.
pub fn filter_edited(s: &mut State) {
    if let Some(n) = &mut s.new_project {
        n.selected = first_markable(n);
    }
}

fn first_markable(n: &NewProject) -> usize {
    visible(n)
        .iter()
        .take(SHOWN)
        .position(|r| n.markable(r))
        .unwrap_or(0)
}

/// Marca ou desmarca o repositório (Espaço ou um clique na linha).
pub fn toggle(n: &mut NewProject, repo: &RepoRef) {
    if n.creating.is_some() {
        return;
    }
    let ok = visible(n).iter().any(|r| r.repo == *repo && n.markable(r));
    if !ok {
        return;
    }
    match n.marked.iter().position(|r| r == repo) {
        Some(i) => {
            n.marked.remove(i);
        }
        None => n.marked.push(repo.clone()),
    }
}

/// Um clique na linha: ela passa a ser a escolhida e é marcada ou desmarcada.
pub fn press_row(n: &mut NewProject, i: usize, repo: &RepoRef) {
    if n.creating.is_some() {
        return;
    }
    n.selected = i;
    toggle(n, repo);
}

/// ↑ ↓: a próxima linha que pode ser marcada; as tomadas não são paradas.
fn step(n: &mut NewProject, down: bool) -> Option<usize> {
    let shown: Vec<bool> = visible(n)
        .iter()
        .take(SHOWN)
        .map(|r| n.markable(r))
        .collect();
    let from = n.selected;
    let next = if down {
        (from + 1..shown.len()).find(|&i| shown[i])
    } else {
        (0..from.min(shown.len())).rev().find(|&i| shown[i])
    }?;
    n.selected = next;
    Some(next)
}

/// A chave da linha `i` da lista.
pub fn row_key(i: usize) -> String {
    format!("np-row-{i}")
}

/// O botão principal: cria à mão, cria a partir dos marcados ou liga. Um segundo aperto, com o
/// pedido em curso, não faz nada.
pub fn create(s: &mut State) {
    let (Some(n), Some(w)) = (&mut s.new_project, &s.worker) else {
        return;
    };
    if n.creating.is_some() {
        return;
    }
    let job = match (&n.purpose, n.way) {
        (Purpose::Create, Way::ByHand) => {
            if !n.can_create_by_hand() {
                return;
            }
            Job::CreateProject(n.typed().to_owned())
        }
        (Purpose::Link { project, .. }, _) => {
            let (repos, unlink) = n.changes();
            if repos.is_empty() && unlink.is_empty() {
                return;
            }
            Job::Link {
                project: *project,
                repos,
                unlink,
            }
        }
        _ if n.marked.is_empty() => return,
        (Purpose::Create, Way::FromRepos) => Job::Import(n.marked.clone()),
    };
    if let Ok(seq) = w.send(job) {
        n.creating = Some(seq);
        n.broke = false;
        n.not_made.clear();
        n.unread.clear();
        if n.way == Way::ByHand {
            n.name.focused = false;
        }
        s.new_project_asks.insert(seq);
    }
}

/// A lista (ou, sem `gh`, a resposta de criar ou ligar) chegou.
pub fn listed(s: &mut State, tx: &mut Tx, seq: Seq, r: Result<Vec<RepoRow>, ReposError>) {
    let tr = crate::i18n::T(s.lang);
    s.new_project_asks.remove(&seq);
    let wall = s.chat.shell.wall;
    let Some(n) = &mut s.new_project else {
        return;
    };
    let creating = n.creating == Some(seq);
    if !creating && n.repos != Some(Repos::Asking(seq)) {
        return;
    }
    if creating {
        n.creating = None;
    }
    n.repos = Some(match r {
        Ok(rows) => Repos::Listed(rows),
        Err(ReposError::NoGh) => Repos::NoGh,
        Err(ReposError::Host(HostError::Unavailable)) => Repos::NoAccount,
        Err(ReposError::Host(why)) => Repos::Failed { why, at: wall },
        Err(ReposError::Store) => Repos::Store,
    });
    if let Some(Repos::Listed(rows)) = &n.repos {
        // Um marcado que não pode mais ser marcado (ligado entre um pedido e outro) sai.
        let ok: Vec<RepoRef> = rows
            .iter()
            .filter(|r| n.markable(r))
            .map(|r| r.repo.clone())
            .collect();
        n.marked.retain(|r| ok.contains(r));
        if n.linking().is_some() {
            let here: Vec<RepoRef> = n.here();
            for r in here.into_iter().rev() {
                if !n.marked.contains(&r) {
                    n.marked.insert(0, r);
                }
            }
        }
        let Some(Repos::Listed(rows)) = &n.repos else {
            return;
        };
        tx.announce(tr.repos_n(rows.len()), rune::LiveRegion::Polite);
        if n.way == Way::FromRepos {
            tx.focus_when_shown(FILTER, false);
        }
    }
    n.selected = first_markable(n);
}

/// Os repositórios viraram projetos: todos → fecha e abre o primeiro; senão o diálogo fica, os
/// criados passam a «já ligado a um projeto» e cada um que não foi diz por quê.
pub fn imported(
    s: &mut State,
    tx: &mut Tx,
    seq: Seq,
    made: Vec<(EntityId, String)>,
    not_made: Vec<(RepoRef, ImportError)>,
) {
    s.new_project_asks.remove(&seq);
    let tr = crate::i18n::T(s.lang);
    let Some(n) = s.new_project.as_mut().filter(|n| n.creating == Some(seq)) else {
        return;
    };
    n.creating = None;
    tx.announce(
        tr.made_summary(made.len(), not_made.len()),
        rune::LiveRegion::Polite,
    );
    if not_made.is_empty() && !made.is_empty() {
        s.new_project = None;
        go(s, tx, Dest::Project(made[0].0));
        return;
    }
    // Um projeto que já tem o nome: o criado agora (dois repositórios de mesmo nome) ou um da
    // barra lateral.
    let projects: Vec<(EntityId, String)> = made
        .iter()
        .cloned()
        .chain(s.chat.shell.projects.iter().map(|p| (p.id, p.name.clone())))
        .collect();
    let Some(n) = s.new_project.as_mut() else {
        return;
    };
    let failed = |r: &RepoRef| not_made.iter().find(|(m, _)| m == r).map(|(_, e)| e);
    if let Some(Repos::Listed(rows)) = &mut n.repos {
        for row in rows.iter_mut() {
            if !n.marked.contains(&row.repo) {
                continue;
            }
            let name = row.repo.name().to_lowercase();
            let named = projects.iter().find(|(_, p)| p.to_lowercase() == name);
            match (failed(&row.repo), named) {
                // Virou projeto: pelo repositório inteiro, nunca só pelo nome.
                (None, Some((id, p))) => {
                    row.taken = Some(Taken::Linked {
                        project: *id,
                        name: p.clone(),
                        also: Vec::new(),
                    })
                }
                // O nome é de um projeto: tentar de novo nunca daria; o link liga a ele.
                (Some(ImportError::NameTaken), Some((id, p))) => {
                    row.taken = Some(Taken::Name {
                        project: *id,
                        name: p.clone(),
                    })
                }
                _ => {}
            }
        }
    }
    n.marked
        .retain(|r| failed(r).is_some_and(|e| *e != ImportError::NameTaken));
    // Todos pela conta do `gh`: a lista diz como entrar, como quando ela não vem.
    let no_account = not_made
        .iter()
        .all(|(_, e)| *e == ImportError::Read(HostError::Unavailable));
    if no_account && made.is_empty() {
        n.repos = Some(Repos::NoAccount);
        n.not_made.clear();
        return;
    }
    n.not_made = not_made;
    n.selected = first_markable(n);
}

/// Ligados: todos → fecha e a página é pedida de novo; senão fica, como em `imported`.
pub fn linked(
    s: &mut State,
    tx: &mut Tx,
    seq: Seq,
    not_linked: Vec<(RepoRef, ImportError)>,
    unread: Vec<(RepoRef, HostError)>,
) {
    s.new_project_asks.remove(&seq);
    let tr = crate::i18n::T(s.lang);
    let Some(n) = s.new_project.as_mut().filter(|n| n.creating == Some(seq)) else {
        return;
    };
    n.creating = None;
    let (link, unlink) = n.changes();
    let bad: Vec<RepoRef> = not_linked.iter().map(|(r, _)| r.clone()).collect();
    let count =
        |v: &[RepoRef], failed: bool| v.iter().filter(|r| bad.contains(r) == failed).count();
    tx.announce(
        tr.link_summary(
            [
                count(&link, false),
                count(&unlink, false),
                count(&link, true),
                count(&unlink, true),
            ],
            unread.len(),
        ),
        rune::LiveRegion::Polite,
    );
    if not_linked.is_empty() && unread.is_empty() {
        close(s, tx);
        crate::screens::project::refresh(s);
        return;
    }
    // Algo foi ligado: a página do projeto mostra a ligação já.
    crate::screens::project::refresh(s);
    let Some(n) = &mut s.new_project else {
        return;
    };
    if let Some(Repos::Listed(rows)) = &mut n.repos {
        for row in rows.iter_mut() {
            if link.contains(&row.repo) && !bad.contains(&row.repo) {
                row.taken = Some(Taken::Here);
            }
            if unlink.contains(&row.repo) && !bad.contains(&row.repo) {
                row.taken = None;
            }
        }
        // Desligado e fora da lista do GitHub: some da lista.
        rows.retain(|r| !(r.gone && r.taken.is_none()));
    }
    // Marcados: os ligados agora (os que deram e os que estavam), e os que falharam de ligar.
    let here = n.here();
    n.marked
        .retain(|r| here.contains(r) || (bad.contains(r) && !unlink.contains(r)));
    n.not_made = not_linked;
    n.unread = unread;
    n.selected = first_markable(n);
}

/// «Criar projeto» terminou bem: o diálogo fecha e o projeto abre (a barra lateral já o tem).
pub fn created(s: &mut State, tx: &mut Tx, seq: Seq) {
    s.new_project_asks.remove(&seq);
    let Some(n) = s.new_project.as_ref().filter(|n| n.creating == Some(seq)) else {
        return;
    };
    // Como o banco compara: sem caixa, com acento («acao» não é «ação»).
    let name = n.typed().to_lowercase();
    let id = s
        .chat
        .shell
        .projects
        .iter()
        .find(|p| p.name.to_lowercase() == name)
        .map(|p| p.id);
    s.new_project = None;
    match id {
        Some(id) => go(s, tx, Dest::Project(id)),
        None => tx.focus("field", false),
    }
}

/// Um pedido do diálogo não deu: o nome diz por quê (ou o banco não respondeu), e o principal
/// passa a «Tentar de novo». Nunca no campo de escrever.
pub fn failed(s: &mut State, seq: Seq, e: JobError) {
    s.new_project_asks.remove(&seq);
    let Some(n) = &mut s.new_project else {
        return;
    };
    if n.repos == Some(Repos::Asking(seq)) {
        n.repos = Some(Repos::Broke);
        return;
    }
    if n.creating != Some(seq) {
        return;
    }
    n.creating = None;
    match e {
        JobError::Project(why) => n.name_error = Some(why),
        _ => n.broke = true,
    }
}

/// As teclas com o diálogo aberto (`nav::keys`, antes de tudo): `Esc` fecha, Enter no nome e
/// `Ctrl ↵` criam, ← → trocam de jeito, ↑ ↓ andam na lista e Espaço marca. Nenhuma tecla chega à
/// tela de baixo; as outras seguem para o campo com o foco.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(n) = &mut s.new_project else {
        return false;
    };
    let ctrl = ev.mods.ctrl || ev.mods.cmd;
    let plain = !ctrl && !ev.mods.alt && !ev.mods.shift;
    let focused = tx.focused().map(str::to_owned);
    let on = |k: &str| focused.as_deref() == Some(k);
    match ev.key {
        Key::Escape if plain => {
            close(s, tx);
            true
        }
        Key::Enter if ctrl && !ev.mods.alt && !ev.mods.shift => {
            create(s);
            true
        }
        Key::Enter if plain && on(NAME) => {
            create(s);
            true
        }
        Key::Left | Key::Right if plain && on(WAYS) => {
            let way = if ev.key == Key::Left {
                Way::ByHand
            } else {
                Way::FromRepos
            };
            switch(s, tx, way);
            true
        }
        Key::Up | Key::Down if plain && on(FILTER) => {
            if let Some(i) = step(n, ev.key == Key::Down) {
                tx.scroll_into_view(row_key(i));
            }
            true
        }
        Key::Up | Key::Down | Key::PageUp | Key::PageDown if plain && on(FAILS) => {
            let down = matches!(ev.key, Key::Down | Key::PageDown);
            tx.scroll_page(FAILS, if down { 1 } else { -1 });
            true
        }
        Key::Text(ref t) if t == " " && plain && on(FILTER) => {
            let row = visible(n)
                .get(n.selected)
                .map(|r| r.repo.clone())
                .filter(|_| n.selected < SHOWN);
            if let Some(repo) = row {
                toggle(n, &repo);
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests;
