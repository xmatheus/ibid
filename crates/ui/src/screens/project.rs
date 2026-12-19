//! A página de um projeto (e a de "Notas sem projeto"): o que o trabalhador leu, o pedido em
//! andamento e a nota escrita nela.

use ibid_core::fold::fold;
use ibid_core::ids::{EntityId, MessageId};
use ibid_core::project_page::ProjectPage;
use ibid_core::usecases::valid_name;

use crate::compose_text::note_text;
use crate::state::{Screen, State};
use crate::worker::{Job, Seq};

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
        }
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
}
