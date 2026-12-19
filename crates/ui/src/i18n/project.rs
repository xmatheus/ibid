//! O texto da página de um projeto.

use chrono::NaiveDate;

use super::{Lang, T};

strings! {
    no_items_title: "Nenhum item ainda", "No items yet";
    no_items_inbox: "As notas que o ibid não soube em que projeto guardar aparecem aqui.", "Notes that ibid could not place in a project appear here.";
    project_gone: "Este projeto não existe mais.", "This project no longer exists.";
    stream_label: "Mensagens", "Messages";
}

impl T {
    /// O que o campo de escrever diz numa página de projeto.
    pub fn write_in(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Escreva uma nota em {project}"),
            Lang::En => format!("Write a note in {project}"),
        }
    }

    /// "Criado em 02/12" / "Created on Dec 2", no cabeçalho da página.
    pub fn created_on(&self, d: NaiveDate, today: NaiveDate) -> String {
        let date = self.date(d, today);
        match self.0 {
            Lang::Pt => format!("Criado em {date}"),
            Lang::En => format!("Created on {date}"),
        }
    }

    /// O projeto sem item: onde escrever, com a marcação `tag` (`#notas`) que a vista mostra como
    /// marcação.
    pub fn no_items_body(&self, tag: &str) -> String {
        match self.0 {
            Lang::Pt => format!(
                "Escreva uma nota aqui embaixo, ou no chat com {tag}. O ibid organiza o que ela diz e guarda aqui."
            ),
            Lang::En => format!(
                "Write a note below, or in the chat with {tag}. ibid organizes what it says and saves it here."
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::super::{Lang, T};

    #[test]
    fn the_page_sentences_in_both_languages() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        let d = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        assert_eq!(pt.write_in("água viva"), "Escreva uma nota em água viva");
        assert_eq!(en.write_in("água viva"), "Write a note in água viva");
        assert_eq!(pt.created_on(d, today), "Criado em 02/12");
        assert_eq!(en.created_on(d, today), "Created on Dec 2");
        assert_eq!(pt.no_items_title(), "Nenhum item ainda");
        assert_eq!(en.no_items_title(), "No items yet");
        assert_eq!(
            pt.no_items_body("#notas"),
            "Escreva uma nota aqui embaixo, ou no chat com #notas. O ibid organiza o que ela diz e guarda aqui."
        );
        assert_eq!(
            en.no_items_body("#notas"),
            "Write a note below, or in the chat with #notas. ibid organizes what it says and saves it here."
        );
        assert_eq!(
            pt.no_items_inbox(),
            "As notas que o ibid não soube em que projeto guardar aparecem aqui."
        );
        assert_eq!(
            en.no_items_inbox(),
            "Notes that ibid could not place in a project appear here."
        );
        assert_eq!(pt.project_gone(), "Este projeto não existe mais.");
        assert_eq!(en.project_gone(), "This project no longer exists.");
    }
}
