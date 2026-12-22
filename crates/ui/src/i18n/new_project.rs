//! The text of «Novo projeto» and «Vincular repositórios». For GitHub, only "read": the dialog creates
//! a project from a repository and reads its issues and PRs.

use chrono::NaiveTime;

use super::{Lang, T};

strings! {
    new_project: "Novo projeto", "New project";
    way_by_hand: "Criar à mão", "Create by hand";
    way_repos: "De repositórios do GitHub", "From GitHub repositories";
    name_label: "Nome", "Name";
    name_example: "Ex.: reforma da sede", "E.g. office renovation";
    name_help: "Para mandar uma nota para ele, escreva # e o nome.", "To send a note here, type # and the name.";
    name_no_marks:
        "O nome não pode começar com # nem com @. O # é só para marcar na nota.",
        "The name cannot start with # or @. The # is only for tagging in a note.";
    create_one_project: "Criar projeto", "Create project";
    create_projects: "Criar projetos", "Create projects";
    repos_intro:
        "A lista vem do `gh`. Cada repositório escolhido vira um projeto, e o ibid passa a ler as issues e os PRs dele. Nada é escrito no GitHub.",
        "The list comes from `gh`. Each chosen repository becomes a project, and ibid starts reading its issues and PRs. Nothing is written to GitHub.";
    already_linked: "já vinculado", "already linked";
    reading_repos: "Lendo seus repositórios no GitHub", "Reading your repositories on GitHub";
    no_gh_dialog:
        "O programa `gh` não está instalado. O ibid lê o GitHub por ele. Instale o `gh` (cli.github.com), rode `gh auth login` num terminal e clique em Verificar de novo.",
        "The `gh` program is not installed. ibid reads GitHub through it. Install `gh` (cli.github.com), run `gh auth login` in a terminal and choose Check again.";
    gh_no_account:
        "O `gh` está sem login. Rode `gh auth login` num terminal e clique em Verificar de novo. Projetos criados à mão continuam funcionando.",
        "`gh` is not logged in. Run `gh auth login` in a terminal and choose Check again. Projects created by hand keep working.";
    not_created: "Não criado", "Not created";
    not_linked: "Não vinculado", "Not linked";
    list_not_read: "Não lido", "Not read";
    repo_list: "a lista de repositórios", "the list of repositories";
    filter_repos_plain: "Filtrar repositórios", "Filter repositories";
    link_title: "Vincular repositórios", "Link repositories";
    link_intro:
        "A lista vem do `gh`. As issues e os PRs dos repositórios marcados aparecem neste projeto. Desmarcar desvincula o repositório e não apaga nada. Nada é escrito no GitHub.",
        "The list comes from `gh`. The issues and PRs of the marked repositories appear in this project. Unmarking unlinks the repository and deletes nothing. Nothing is written to GitHub.";
    will_unlink: "será desvinculado deste projeto", "will be unlinked from this project";
    link_a_repo: "Vincular repositório do GitHub", "Link a GitHub repository";
    link_another: "Vincular outro", "Link another";
    link_repository: "Vincular repositório", "Link repository";
    space_key: "Espaço", "Space";
    hint_mark: "marcar", "mark";
    hint_create: "criar", "create";
    hint_link: "vincular", "link";
    hint_unlink: "desvincular", "unlink";
    hint_link_unlink: "vincular e desvincular", "link and unlink";
    what_failed: "O que falhou", "What failed";
    gh_account: "Conta do gh", "gh account";
    not_in_account: "fora da lista desta conta", "not in this account's list";
    gone_from_list: "não está mais na lista do GitHub", "no longer in GitHub's list";
    same_name_taken:
        "Já existe um projeto com o mesmo nome.",
        "A project with the same name already exists.";
    linked_unread: "Vinculado, ainda não lido", "Linked, not read yet";
    created_unread: "Criado, ainda não lido", "Created, not read yet";
    db_no_answer: "O banco de notas não respondeu.", "The notes database did not respond.";
    inbox_no_repos: "«Notas sem projeto» não pode ter repositórios vinculados.", "“Notes without a project” cannot have linked repositories.";
    only_linked_shown: "Aparecem só os repositórios já vinculados a este projeto. Dá para desvincular mesmo sem o GitHub.", "Only the repositories already linked to this project appear. You can unlink even without GitHub.";
}

impl T {
    /// The help under the name, with the marking as the note would write it: «#reforma», `#"água
    /// viva"`.
    pub fn name_help_tag(&self, tag: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Para mandar uma nota para ele, escreva {tag}."),
            Lang::En => format!("To send a note here, type {tag}."),
        }
    }

    pub fn project_exists(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Já existe o projeto «{name}»."),
            Lang::En => format!("The project “{name}” already exists."),
        }
    }

    pub fn go_to(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Ir para {name}"),
            Lang::En => format!("Go to {name}"),
        }
    }

    pub fn create_n(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Criar 1 projeto".into(),
            (Lang::Pt, n) => format!("Criar {n} projetos"),
            (Lang::En, 1) => "Create 1 project".into(),
            (Lang::En, n) => format!("Create {n} projects"),
        }
    }

    pub fn link_n(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Vincular 1 repositório".into(),
            (Lang::Pt, n) => format!("Vincular {n} repositórios"),
            (Lang::En, 1) => "Link 1 repository".into(),
            (Lang::En, n) => format!("Link {n} repositories"),
        }
    }

    pub fn filter_repos(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Filtrar 1 repositório".into(),
            (Lang::Pt, n) => format!("Filtrar {n} repositórios"),
            (Lang::En, 1) => "Filter 1 repository".into(),
            (Lang::En, n) => format!("Filter {n} repositories"),
        }
    }

    pub fn repos_n(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 repositório".into(),
            (Lang::Pt, n) => format!("{n} repositórios"),
            (Lang::En, 1) => "1 repository".into(),
            (Lang::En, n) => format!("{n} repositories"),
        }
    }

    pub fn n_of(&self, a: usize, b: usize) -> String {
        match self.0 {
            Lang::Pt => format!("{a} de {b}"),
            Lang::En => format!("{a} of {b}"),
        }
    }

    pub fn chosen(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 0) => "Nenhum escolhido".into(),
            (Lang::Pt, n) => format!("{n} escolhido{}", if n == 1 { "" } else { "s" }),
            (Lang::En, 0) => "None chosen".into(),
            (Lang::En, n) => format!("{n} chosen"),
        }
    }

    pub fn no_repo_with(&self, q: &str) -> String {
        match self.0 {
            Lang::Pt => format!(
                "Nenhum repositório com «{q}». A lista traz os seus e os das organizações em que você está."
            ),
            Lang::En => format!(
                "No repository with “{q}”. The list has yours and those of the organizations you are in."
            ),
        }
    }

    /// Past the list's ceiling: the filter finds the ones that were not drawn.
    pub fn more_repos(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Mais 1 repositório: escreva no filtro para achar.".into(),
            (Lang::Pt, n) => format!("Mais {n} repositórios: escreva no filtro para achar."),
            (Lang::En, 1) => "1 more repository: type in the filter to find it.".into(),
            (Lang::En, n) => format!("{n} more repositories: type in the filter to find them."),
        }
    }

    pub fn tried_at(&self, t: NaiveTime) -> String {
        match self.0 {
            Lang::Pt => format!("Tentado às {}.", self.time(t)),
            Lang::En => format!("Tried at {}.", self.time(t)),
        }
    }

    /// On the row of a repository whose name is that of a project that already exists.
    pub fn already_named(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("já existe o projeto «{name}»"),
            Lang::En => format!("the project “{name}” already exists"),
        }
    }

    /// On the row of a repository linked to another project (`also`: the others, if more than one).
    pub fn already_linked_to(&self, name: &str, also: &[String]) -> String {
        match (self.0, also) {
            (Lang::Pt, []) => format!("já vinculado a {name}"),
            (Lang::Pt, [b]) => format!("já vinculado a {name} e {b}"),
            (Lang::Pt, more) => format!("já vinculado a {name} e mais {}", more.len()),
            (Lang::En, []) => format!("already linked to {name}"),
            (Lang::En, [b]) => format!("already linked to {name} and {b}"),
            (Lang::En, more) => format!("already linked to {name} and {} more", more.len()),
        }
    }

    /// In the footer of «Vincular repositórios»: the changes the button will make.
    pub fn changes_n(&self, l: usize, u: usize) -> String {
        let (link, unlink, sep) = match self.0 {
            Lang::Pt => ("a vincular", "a desvincular", " · "),
            Lang::En => ("to link", "to unlink", " · "),
        };
        match (l, u) {
            (l, 0) => format!("{l} {link}"),
            (0, u) => format!("{u} {unlink}"),
            (l, u) => format!("{l} {link}{sep}{u} {unlink}"),
        }
    }

    pub fn unlink_n(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Desvincular 1 repositório".into(),
            (Lang::Pt, n) => format!("Desvincular {n} repositórios"),
            (Lang::En, 1) => "Unlink 1 repository".into(),
            (Lang::En, n) => format!("Unlink {n} repositories"),
        }
    }

    pub fn link_and_unlink(&self, l: usize, u: usize) -> String {
        match self.0 {
            Lang::Pt => format!("Vincular {l} e desvincular {u}"),
            Lang::En => format!("Link {l} and unlink {u}"),
        }
    }

    /// The link that links the repository to the project of the same name.
    pub fn link_to(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Vincular a {name}"),
            Lang::En => format!("Link to {name}"),
        }
    }

    /// The label of a reason's block: «Não criado», «Não criados (6)».
    pub fn not_created_n(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Não criado".into(),
            (Lang::Pt, n) => format!("Não criados ({n})"),
            (Lang::En, 1) => "Not created".into(),
            (Lang::En, n) => format!("Not created ({n})"),
        }
    }

    pub fn not_linked_n(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Não vinculado".into(),
            (Lang::Pt, n) => format!("Não vinculados ({n})"),
            (Lang::En, 1) => "Not linked".into(),
            (Lang::En, n) => format!("Not linked ({n})"),
        }
    }

    pub fn not_unlinked_n(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Não desvinculado".into(),
            (Lang::Pt, n) => format!("Não desvinculados ({n})"),
            (Lang::En, 1) => "Not unlinked".into(),
            (Lang::En, n) => format!("Not unlinked ({n})"),
        }
    }

    /// The short reason, on the first line of a failure block: always in view.
    pub fn host_reason(&self, e: &ibid_core::ports::HostError) -> String {
        use ibid_core::ports::HostError as H;
        match (self.0, e) {
            (Lang::Pt, H::Unavailable) => "o gh está sem login".into(),
            (Lang::Pt, H::NoAccount(a)) => format!("a conta {a} não está mais no gh"),
            (Lang::Pt, H::CannotRun) => "o gh não pôde ser rodado".into(),
            (Lang::Pt, H::NotFound) => "não encontrado ou sem acesso".into(),
            (Lang::Pt, H::Timeout) => "o gh demorou demais".into(),
            (Lang::Pt, H::Offline) => "o GitHub não respondeu".into(),
            (Lang::Pt, H::RateLimited) => "o GitHub limitou as leituras".into(),
            (Lang::Pt, H::Renamed { now }) => format!("mudou de nome para {now}"),
            (Lang::Pt, H::BadResponse) => "a resposta do gh não pôde ser lida".into(),
            (Lang::Pt, H::Cancelled) => "a leitura foi interrompida".into(),
            (Lang::Pt, H::Failed(_)) => "o gh terminou com erro".into(),
            (Lang::En, H::Unavailable) => "gh is not logged in".into(),
            (Lang::En, H::NoAccount(a)) => format!("the account {a} is no longer in gh"),
            (Lang::En, H::CannotRun) => "gh could not be run".into(),
            (Lang::En, H::NotFound) => "not found or no access".into(),
            (Lang::En, H::Timeout) => "gh took too long".into(),
            (Lang::En, H::Offline) => "GitHub did not respond".into(),
            (Lang::En, H::RateLimited) => "GitHub limited the reads".into(),
            (Lang::En, H::Renamed { now }) => format!("renamed to {now}"),
            (Lang::En, H::BadResponse) => "the response from gh could not be read".into(),
            (Lang::En, H::Cancelled) => "the read was interrupted".into(),
            (Lang::En, H::Failed(_)) => "gh ended with an error".into(),
        }
    }

    pub fn fail_reason(&self, e: &ibid_core::usecases::ImportError) -> String {
        use ibid_core::usecases::{ImportError, RepoError};
        match (self.0, e) {
            (_, ImportError::Read(e)) => self.host_reason(e),
            (Lang::Pt, ImportError::NameTaken | ImportError::Repo(RepoError::NameTaken)) => {
                "o nome já é de um projeto".into()
            }
            (Lang::Pt, ImportError::Repo(RepoError::NotAProject)) => {
                "o projeto não existe mais".into()
            }
            (Lang::Pt, ImportError::Repo(RepoError::Excluded)) => {
                "o projeto está em Excluídos".into()
            }
            (
                Lang::Pt,
                ImportError::Repo(RepoError::Store(_))
                | ImportError::LinkedNotRead(_)
                | ImportError::CreatedNotRead(..),
            ) => "o banco de notas não respondeu".into(),
            (Lang::En, ImportError::NameTaken | ImportError::Repo(RepoError::NameTaken)) => {
                "the name already belongs to a project".into()
            }
            (Lang::En, ImportError::Repo(RepoError::NotAProject)) => {
                "the project no longer exists".into()
            }
            (Lang::En, ImportError::Repo(RepoError::Excluded)) => {
                "the project is in Deleted".into()
            }
            (
                Lang::En,
                ImportError::Repo(RepoError::Store(_))
                | ImportError::LinkedNotRead(_)
                | ImportError::CreatedNotRead(..),
            ) => "the notes database did not respond".into(),
            (_, ImportError::Repo(RepoError::Inbox)) => self.inbox_no_repos().into(),
        }
    }

    /// Linked and not read, inside «Vincular repositórios»: the person is already in the list that
    /// resolves it.
    pub fn unread_why(&self, e: &ibid_core::ports::HostError, repos: &str, n: usize) -> String {
        use ibid_core::ports::HostError as H;
        match (self.0, e) {
            (Lang::Pt, H::Renamed { now }) => format!(
                "Este repositório mudou de nome para {now}. Marque {now} e desmarque {repos} nesta lista."
            ),
            (Lang::En, H::Renamed { now }) => format!(
                "This repository was renamed to {now}. Mark {now} and unmark {repos} in this list."
            ),
            (Lang::Pt, H::NotFound) => format!(
                "{} Se ele mudou de lugar, marque o novo e desmarque {repos} nesta lista.",
                self.repos_not_found(n)
            ),
            (Lang::En, H::NotFound) => format!(
                "{} If it moved, mark the new one and unmark {repos} in this list.",
                self.repos_not_found(n)
            ),
            _ => self.host_sentence(self.these_repos(n), e),
        }
    }

    /// For the screen reader, when the link answer arrives: `[linked, unlinked, not linked, not
    /// unlinked]` and the linked-and-not-read ones.
    pub fn link_summary(&self, n: [usize; 4], unread: usize) -> String {
        let pt = self.0 == Lang::Pt;
        let repos = |k: usize| match (pt, k) {
            (true, 1) => "1 repositório".to_owned(),
            (true, k) => format!("{k} repositórios"),
            (false, 1) => "1 repository".to_owned(),
            (false, k) => format!("{k} repositories"),
        };
        let s = |k: usize| if k == 1 { "" } else { "s" };
        let mut parts = Vec::new();
        let [l, u, nl, nu] = n;
        if l > 0 {
            parts.push(if pt {
                format!("{} vinculado{}", repos(l), s(l))
            } else {
                format!("{} linked", repos(l))
            });
        }
        if u > 0 {
            parts.push(if pt {
                format!("{} desvinculado{}", repos(u), s(u))
            } else {
                format!("{} unlinked", repos(u))
            });
        }
        for (k, pt_w, en_w) in [
            (nl, "não vinculado", "not linked"),
            (nu, "não desvinculado", "not unlinked"),
            (unread, "não lido", "not read"),
        ] {
            if k > 0 {
                parts.push(if pt {
                    format!("{k} {pt_w}{}", s(k))
                } else {
                    format!("{k} {en_w}")
                });
            }
        }
        parts.join(", ")
    }

    /// The subject of the reading sentence in a block: the names are already on the line above.
    pub fn these_repos(&self, n: usize) -> &'static str {
        match (self.0, n) {
            (Lang::Pt, 1) => "este repositório",
            (Lang::Pt, _) => "estes repositórios",
            (Lang::En, 1) => "this repository",
            (Lang::En, _) => "these repositories",
        }
    }

    /// Not found, inside «Novo projeto»: nothing was created, so only what happened.
    pub fn repos_not_found(&self, n: usize) -> &'static str {
        match (self.0, n) {
            (Lang::Pt, 1) => "Este repositório não foi encontrado ou a conta não tem acesso.",
            (Lang::Pt, _) => {
                "Estes repositórios não foram encontrados ou a conta não tem acesso a eles."
            }
            (Lang::En, 1) => "This repository was not found or the account has no access.",
            (Lang::En, _) => {
                "These repositories were not found or the account has no access to them."
            }
        }
    }

    /// Renamed, inside «Novo projeto»: the new name is (or will be) in the list.
    pub fn renamed_mark(&self, now: &str) -> String {
        match self.0 {
            Lang::Pt => {
                format!("Este repositório mudou de nome para {now}. Marque {now} na lista.")
            }
            Lang::En => format!("This repository was renamed to {now}. Mark {now} in the list."),
        }
    }

    /// Why the `n` repositories of a block did not become a project (or were not linked).
    pub fn fail_why(&self, e: &ibid_core::usecases::ImportError, n: usize) -> String {
        use ibid_core::ports::HostError;
        use ibid_core::usecases::{ImportError, RepoError};
        match e {
            ImportError::NameTaken | ImportError::Repo(RepoError::NameTaken) => {
                self.same_name_taken().into()
            }
            ImportError::Read(HostError::NotFound) => self.repos_not_found(n).into(),
            ImportError::Read(HostError::Renamed { now }) => self.renamed_mark(now),
            ImportError::Read(e) => self.host_sentence(self.these_repos(n), e),
            // Linking to a project deleted between opening the dialog and linking.
            ImportError::Repo(RepoError::NotAProject) => self.project_gone().into(),
            ImportError::Repo(RepoError::Store(_))
            | ImportError::LinkedNotRead(_)
            | ImportError::CreatedNotRead(..) => self.db_no_answer().into(),
            ImportError::Repo(RepoError::Inbox) => self.inbox_no_repos().into(),
            ImportError::Repo(RepoError::Excluded) => self.project_in_deleted().into(),
        }
    }

    /// For the screen reader, when the create answer arrives.
    pub fn made_summary(&self, made: usize, not: usize) -> String {
        let made_s = match (self.0, made) {
            (Lang::Pt, 1) => "1 projeto criado".to_owned(),
            (Lang::Pt, m) => format!("{m} projetos criados"),
            (Lang::En, 1) => "1 project created".to_owned(),
            (Lang::En, m) => format!("{m} projects created"),
        };
        match (self.0, not) {
            (_, 0) => made_s,
            (Lang::Pt, 1) => format!("{made_s}, 1 não criado"),
            (Lang::Pt, k) => format!("{made_s}, {k} não criados"),
            (Lang::En, k) => format!("{made_s}, {k} not created"),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveTime;

    use super::super::{Lang, T};

    #[test]
    fn the_new_project_sentences_in_both_languages() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        assert_eq!(
            pt.name_help_tag("#\"reforma da sede\""),
            "Para mandar uma nota para ele, escreva #\"reforma da sede\"."
        );
        assert_eq!(pt.project_exists("api"), "Já existe o projeto «api».");
        assert_eq!(
            en.project_exists("api"),
            "The project “api” already exists."
        );
        assert_eq!(pt.go_to("api"), "Ir para api");
        assert_eq!(en.go_to("api"), "Go to api");
        assert_eq!(pt.create_n(3), "Criar 3 projetos");
        assert_eq!(pt.create_n(1), "Criar 1 projeto");
        assert_eq!(en.create_n(3), "Create 3 projects");
        assert_eq!(en.create_n(1), "Create 1 project");
        assert_eq!(pt.link_n(2), "Vincular 2 repositórios");
        assert_eq!(pt.link_n(1), "Vincular 1 repositório");
        assert_eq!(en.link_n(2), "Link 2 repositories");
        assert_eq!(pt.filter_repos(81), "Filtrar 81 repositórios");
        assert_eq!(en.filter_repos(81), "Filter 81 repositories");
        assert_eq!(pt.repos_n(81), "81 repositórios");
        assert_eq!(en.repos_n(1), "1 repository");
        assert_eq!(pt.n_of(2, 81), "2 de 81");
        assert_eq!(en.n_of(2, 81), "2 of 81");
        assert_eq!(pt.chosen(0), "Nenhum escolhido");
        assert_eq!(pt.chosen(1), "1 escolhido");
        assert_eq!(pt.chosen(3), "3 escolhidos");
        assert_eq!(en.chosen(0), "None chosen");
        assert_eq!(en.chosen(3), "3 chosen");
        assert_eq!(
            pt.no_repo_with("sede-nova"),
            "Nenhum repositório com «sede-nova». A lista traz os seus e os das organizações em que você está."
        );
        assert_eq!(
            en.no_repo_with("sede-nova"),
            "No repository with “sede-nova”. The list has yours and those of the organizations you are in."
        );
        let t = NaiveTime::from_hms_opt(14, 20, 0).unwrap();
        assert_eq!(pt.tried_at(t), "Tentado às 14h20.");
        assert_eq!(en.tried_at(t), "Tried at 14:20.");
        assert_eq!(pt.already_named("api"), "já existe o projeto «api»");
        assert_eq!(pt.link_to("api"), "Vincular a api");
        assert_eq!(pt.changes_n(1, 0), "1 a vincular");
        assert_eq!(en.changes_n(2, 1), "2 to link · 1 to unlink");
        assert_eq!(
            pt.link_summary([2, 1, 0, 1], 1),
            "2 repositórios vinculados, 1 repositório desvinculado, 1 não desvinculado, 1 não lido"
        );
        assert_eq!(
            en.link_summary([1, 0, 2, 0], 0),
            "1 repository linked, 2 not linked"
        );
        assert_eq!(
            en.already_linked_to("notas", &["api".into()]),
            "already linked to notas and api"
        );
    }
}
