//! O texto de «Novo projeto» e de «Ligar repositórios». Para o GitHub, só "ler": o diálogo cria
//! um projeto a partir de um repositório e lê as issues e os PRs dele.

use chrono::NaiveTime;

use super::{Lang, T};

strings! {
    new_project: "Novo projeto", "New project";
    way_by_hand: "Criar à mão", "Create by hand";
    way_repos: "A partir de repositórios do GitHub", "From GitHub repositories";
    name_label: "Nome", "Name";
    name_example: "Ex.: reforma da sede", "E.g. office renovation";
    name_help: "Notas vão para ele com # e o nome.", "Notes go to it with # and the name.";
    name_no_marks:
        "O nome não pode começar com # nem com @. O # é só para marcar na nota.",
        "The name cannot start with # or @. The # is only for tagging in a note.";
    create_one_project: "Criar projeto", "Create project";
    create_projects: "Criar projetos", "Create projects";
    repos_intro:
        "Lidos pelo `gh`. Cada repositório escolhido vira um projeto, e o ibid passa a ler as issues e os PRs dele. Nada é escrito no GitHub.",
        "Read through `gh`. Each chosen repository becomes a project, and ibid starts reading its issues and PRs. Nothing is written to GitHub.";
    already_project: "já ligado a um projeto", "already linked to a project";
    already_linked: "já ligado", "already linked";
    reading_repos: "Lendo seus repositórios no GitHub", "Reading your repositories on GitHub";
    no_gh_dialog:
        "O programa `gh` não está instalado. O ibid lê o GitHub por ele. Instale o `gh` (cli.github.com), rode `gh auth login` num terminal e procure de novo.",
        "The `gh` program is not installed. ibid reads GitHub through it. Install `gh` (cli.github.com), run `gh auth login` in a terminal and look again.";
    look_gh_again: "Procurar o gh de novo", "Look for gh again";
    gh_no_account:
        "O `gh` está sem conta. Rode `gh auth login` num terminal e procure de novo. Projetos criados à mão continuam funcionando.",
        "`gh` has no account. Run `gh auth login` in a terminal and look again. Projects created by hand keep working.";
    not_created: "Não criado", "Not created";
    not_linked: "Não ligado", "Not linked";
    name_in_use: "já existe um projeto com esse nome", "a project with that name already exists";
    list_not_read: "Não lido", "Not read";
    repo_list: "a lista de repositórios", "the list of repositories";
    filter_repos_plain: "Filtrar repositórios", "Filter repositories";
    link_title: "Ligar repositórios", "Link repositories";
    link_intro:
        "Lidos pelo `gh`. O ibid passa a ler neste projeto as issues e os PRs dos repositórios escolhidos. Nada é escrito no GitHub.",
        "Read through `gh`. ibid starts reading in this project the issues and PRs of the chosen repositories. Nothing is written to GitHub.";
    link_a_repo: "Ligar a um repositório do GitHub", "Link to a GitHub repository";
    link_another: "Ligar outro", "Link another";
    space_key: "Espaço", "Space";
    hint_mark: "marcar", "mark";
    hint_create: "criar", "create";
    hint_link: "ligar", "link";
}

impl T {
    /// A ajuda sob o nome, com a marcação como a nota a escreveria: «#reforma», `#"água viva"`.
    pub fn name_help_tag(&self, tag: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Notas vão para ele com {tag}."),
            Lang::En => format!("Notes go to it with {tag}."),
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
            (Lang::Pt, 1) => "Ligar 1 repositório".into(),
            (Lang::Pt, n) => format!("Ligar {n} repositórios"),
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

    /// Passando do teto da lista: o filtro acha os que não foram desenhados.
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

    /// Na linha de um repositório com o nome de um projeto que já existe.
    pub fn already_named(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("já existe o projeto «{name}»"),
            Lang::En => format!("the project “{name}” already exists"),
        }
    }

    /// O link que liga o repositório ao projeto de mesmo nome.
    pub fn link_to(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Ligar a {name}"),
            Lang::En => format!("Link to {name}"),
        }
    }

    /// «{repo}: {motivo}» na linha do que não foi criado ou ligado.
    pub fn repo_why(&self, repo: &str, why: &str) -> String {
        format!("{repo}: {why}")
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
            "Notas vão para ele com #\"reforma da sede\"."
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
        assert_eq!(pt.link_n(2), "Ligar 2 repositórios");
        assert_eq!(pt.link_n(1), "Ligar 1 repositório");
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
        assert_eq!(pt.link_to("api"), "Ligar a api");
        assert_eq!(
            pt.repo_why("cooperativa-sul/api", pt.name_in_use()),
            "cooperativa-sul/api: já existe um projeto com esse nome"
        );
    }
}
