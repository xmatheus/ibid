//! The text of a project's head (its «⋯» menu, the repository menus, renaming, the «Excluir
//! projeto» dialog) and of an excluded project, in «Excluídos» and in the strip after excluding it.

use ibid_core::usecases::NameError;

use super::{Lang, T};

strings! {
    project_actions: "Ações do projeto", "Project actions";
    rename: "Renomear", "Rename";
    f2: "F2", "F2";
    delete_project_menu: "Excluir projeto…", "Delete project…";
    delete_project: "Excluir projeto", "Delete project";
    unlink_here: "Desvincular deste projeto", "Unlink from this project";
    nothing_changes_on_github: "Nada muda no GitHub.", "Nothing changes on GitHub.";
    repo_actions: "Ações do repositório", "Repository actions";
    rename_note: "Muda o nome no ibid. Os repositórios continuam com o nome que têm no GitHub.", "Changes the name in ibid. The repositories keep the name they have on GitHub.";
    rename_note_manual: "Muda o nome no ibid.", "Changes the name in ibid.";
    project_name: "Nome do projeto", "Project name";
    hint_save: "salvar", "save";
    hint_cancel: "cancelar", "cancel";
    deleted_project_kind: "Projeto", "Project";
    rename_and_restore: "Renomear e restaurar", "Rename and restore";
    project_restored: "Projeto restaurado.", "Project restored.";
    page_order: "Ordem dos itens", "Item order";
    by_kind: "Por tipo", "By kind";
    by_date: "Por data", "By date";
}

impl T {
    /// «Por data»: the closed list of what no longer holds.
    pub fn inactive_n(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 inativo".into(),
            (Lang::Pt, n) => format!("{n} inativos"),
            (Lang::En, n) => format!("{n} inactive"),
        }
    }

    /// Why a new name cannot be, under the name's field.
    pub fn rename_problem(&self, e: &NameError, name: &str) -> String {
        let hash = name.starts_with(['#', '@']);
        match (self.0, e) {
            (Lang::Pt, NameError::Taken) => format!("Já existe um projeto chamado {name}."),
            (Lang::Pt, NameError::Reserved) => "Notas sem projeto é um nome reservado.".into(),
            (Lang::Pt, NameError::Invalid) if hash => {
                "O nome não pode começar com # nem com @.".into()
            }
            (Lang::Pt, NameError::Invalid) => {
                "O nome não pode ter aspas (\") nem quebra de linha.".into()
            }
            (Lang::Pt, NameError::Empty) => "Escreva um nome.".into(),
            (Lang::Pt, NameError::Store(_)) => "O banco de notas não respondeu.".into(),
            (_, NameError::Excluded) => self.project_in_deleted().into(),
            (Lang::En, NameError::Taken) => format!("A project called {name} already exists."),
            (Lang::En, NameError::Reserved) => "Notes without a project is a reserved name.".into(),
            (Lang::En, NameError::Invalid) if hash => "The name cannot start with # or @.".into(),
            (Lang::En, NameError::Invalid) => {
                "The name cannot have quotes (\") or line breaks.".into()
            }
            (Lang::En, NameError::Empty) => "Write a name.".into(),
            (Lang::En, NameError::Store(_)) => "The notes database did not respond.".into(),
        }
    }

    /// Heard when the new name is saved.
    pub fn renamed_to(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Projeto renomeado para {name}."),
            Lang::En => format!("Project renamed to {name}."),
        }
    }

    /// The dialog's title.
    pub fn delete_project_title(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Excluir o projeto {name}?"),
            Lang::En => format!("Delete the project {name}?"),
        }
    }

    /// The dialog's sentence: what goes and how it comes back; with a repository, that GitHub does
    /// not change.
    pub fn delete_project_body(&self, items: usize, github: bool) -> String {
        let what = match (self.0, items) {
            (Lang::Pt, 0) => "O projeto vai para Excluídos. Lá, «Restaurar» traz o projeto de volta.".to_owned(),
            (Lang::Pt, 1) => "O projeto e o item dele vão juntos para Excluídos. Lá, «Restaurar» traz o projeto e o item de volta.".to_owned(),
            (Lang::Pt, n) => format!("O projeto e os {n} itens dele vão juntos para Excluídos. Lá, «Restaurar» traz o projeto e todos os itens de volta."),
            (Lang::En, 0) => "The project goes to Deleted. There, “Restore” brings the project back.".to_owned(),
            (Lang::En, 1) => "The project and its item go to Deleted together. There, “Restore” brings the project and the item back.".to_owned(),
            (Lang::En, n) => format!("The project and its {n} items go to Deleted together. There, “Restore” brings the project and all its items back."),
        };
        if github {
            format!("{what} {}", self.nothing_changes_on_github())
        } else {
            what
        }
    }

    /// The dialog's second sentence, only when `n` items also belong to another live project.
    pub fn delete_project_shared(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 item também está em outro projeto e continua lá.".to_owned(),
            (Lang::Pt, n) => format!("{n} itens também estão em outro projeto e continuam lá."),
            (Lang::En, 1) => "1 item is also in another project and stays there.".to_owned(),
            (Lang::En, n) => format!("{n} items are also in another project and stay there."),
        }
    }

    /// The strip after excluding, and what the screen reader hears.
    pub fn project_deleted(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Projeto {name} excluído."),
            Lang::En => format!("Project {name} deleted."),
        }
    }

    /// The row in «Excluídos»: «14 itens · Excluído em 18/12».
    pub fn deleted_project_meta(&self, items: usize, when: &str) -> String {
        format!("{}{}{when}", self.items_n(items), self.meta_sep())
    }

    /// The restore was refused: another project has the name now.
    pub fn restore_taken(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!(
                "O nome «{name}» agora é de outro projeto. Escolha outro nome para este e restaure."
            ),
            Lang::En => format!(
                "The name “{name}” now belongs to another project. Choose another name for this one and restore it."
            ),
        }
    }

    /// The restore was refused because a name merged into the project now belongs to another one:
    /// renaming this project cannot fix it.
    pub fn restore_taken_absorbed(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!(
                "O nome «{name}» agora é de outro projeto. Renomeie ou exclua o outro projeto e tente restaurar de novo."
            ),
            Lang::En => format!(
                "The name “{name}” now belongs to another project. Rename or delete the other project and try to restore again."
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Lang, T};
    use ibid_core::usecases::NameError;

    #[test]
    fn the_head_sentences_in_both_languages() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        assert_eq!(
            pt.rename_problem(&NameError::Taken, "api"),
            "Já existe um projeto chamado api."
        );
        assert_eq!(
            pt.rename_problem(&NameError::Invalid, "o \"novo\""),
            "O nome não pode ter aspas (\") nem quebra de linha."
        );
        assert_eq!(pt.rename_problem(&NameError::Empty, ""), "Escreva um nome.");
        assert_eq!(
            pt.rename_problem(&NameError::Reserved, "inbox"),
            "Notas sem projeto é um nome reservado."
        );
        assert_eq!(
            pt.delete_project_body(14, true),
            "O projeto e os 14 itens dele vão juntos para Excluídos. Lá, «Restaurar» traz o projeto e todos os itens de volta. Nada muda no GitHub."
        );
        assert_eq!(
            en.delete_project_body(3, false),
            "The project and its 3 items go to Deleted together. There, “Restore” brings the project and all its items back."
        );
        assert_eq!(
            pt.delete_project_shared(1),
            "1 item também está em outro projeto e continua lá."
        );
        assert_eq!(
            pt.delete_project_shared(3),
            "3 itens também estão em outro projeto e continuam lá."
        );
        assert_eq!(
            en.delete_project_shared(1),
            "1 item is also in another project and stays there."
        );
        assert_eq!(
            en.delete_project_shared(3),
            "3 items are also in another project and stay there."
        );
        assert_eq!(
            pt.delete_project_title("Teste23"),
            "Excluir o projeto Teste23?"
        );
        assert_eq!(
            pt.deleted_project_meta(14, "Excluído em 18/12"),
            "14 itens · Excluído em 18/12"
        );
        assert_eq!(en.project_deleted("ibid"), "Project ibid deleted.");
    }
}
