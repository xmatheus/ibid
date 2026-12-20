//! The text of the search (`Ctrl K`).

use ibid_core::palette::PALETTE_SCAN;

use super::{Lang, T};

strings! {
    find_control: "Buscar ou ir para", "Search or go to";
    find_placeholder: "Buscar itens, ir para um projeto ou pessoa", "Search items, go to a project or person";
    section_recent: "Recentes", "Recent";
    section_go: "Ir para", "Go to";
    section_people: "Pessoas", "People";
    section_items: "Itens", "Items";
    meta_project: "projeto", "project";
    meta_person: "pessoa", "person";
    tag_completed: "Concluída", "Completed";
    tag_pending: "Pendente", "Pending";
    tag_stale: "possivelmente vencido", "possibly outdated";
    hint_choose: "escolher", "choose";
    hint_next_group: "próximo grupo", "next group";
    hint_closes: "fecha", "closes";
    hint_unfilter: "tira a pessoa do filtro", "removes the person from the filter";
    nothing_help: "A busca olha itens que valem e que não valem mais, projetos e pessoas. Ela acha começos de palavra: tente uma palavra mais curta.", "Search looks at items in effect and no longer in effect, projects and people. It matches the start of words: try a shorter word.";
    ctrl_k: "Ctrl K", "Ctrl K";
    tab: "Tab", "Tab";
    backspace: "⌫", "⌫";
    search_failed: "A busca falhou. Digite de novo para tentar.", "The search failed. Type again to retry.";
    results_label: "Resultados", "Results";
}

impl T {
    /// «Substituída» / «Substituído» (a fact) / "Replaced".
    pub fn tag_replaced(&self, k: ibid_core::model::ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Substituíd{}", super::gender(k)),
            Lang::En => "Replaced".into(),
        }
    }

    /// «Desfeita» / «Desfeito» (a fact) / "Undone".
    pub fn tag_undone(&self, k: ibid_core::model::ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Desfeit{}", super::gender(k)),
            Lang::En => "Undone".into(),
        }
    }

    /// A section's total: «46», or «mais de 200» when the search stopped at the read limit.
    pub fn total(&self, n: usize, capped: bool) -> String {
        match (self.0, capped) {
            (_, false) => n.to_string(),
            (Lang::Pt, true) => format!("mais de {PALETTE_SCAN}"),
            (Lang::En, true) => format!("more than {PALETTE_SCAN}"),
        }
    }

    /// A section's title with the total on the right: «Itens · 46».
    pub fn section_count(&self, title: &str, total: &str) -> String {
        format!("{title}{}{total}", self.meta_sep())
    }

    /// «Itens de Maria · 12»: the section of the items of the person in the filter.
    pub fn items_of(&self, person: &str, total: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Itens de {person}{}{total}", self.meta_sep()),
            Lang::En => format!("Items of {person}{}{total}", self.meta_sep()),
        }
    }

    /// «12 itens» / "12 items": how many items in effect cite the person.
    pub fn person_items(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 item".to_owned(),
            (Lang::Pt, _) => format!("{n} itens"),
            (Lang::En, 1) => "1 item".to_owned(),
            (Lang::En, _) => format!("{n} items"),
        }
    }

    /// «48 resultados» / "48 results", in the list's footer.
    pub fn results(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 resultado".to_owned(),
            (Lang::Pt, _) => format!("{n} resultados"),
            (Lang::En, 1) => "1 result".to_owned(),
            (Lang::En, _) => format!("{n} results"),
        }
    }

    /// The search stopped at the read limit: «mais de 200 resultados».
    pub fn results_over(&self) -> String {
        match self.0 {
            Lang::Pt => format!("mais de {PALETTE_SCAN} resultados"),
            Lang::En => format!("more than {PALETTE_SCAN} results"),
        }
    }

    /// Nothing found: what was searched for, between each language's quotes.
    pub fn nothing_with(&self, q: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Nada com «{q}»."),
            Lang::En => format!("Nothing with “{q}”."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Lang, T};

    /// A fact is «fato», masculine: its tags agree with it.
    #[test]
    fn the_tags_of_a_fact_are_masculine() {
        use ibid_core::model::ClaimKind::{Decision, Fact};
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        assert_eq!(pt.tag_replaced(Fact), "Substituído");
        assert_eq!(pt.tag_undone(Fact), "Desfeito");
        assert_eq!(pt.tag_replaced(Decision), "Substituída");
        assert_eq!(pt.tag_undone(Decision), "Desfeita");
        assert_eq!(en.tag_replaced(Fact), "Replaced");
    }

    #[test]
    fn the_search_sentences_in_both_languages() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        assert_eq!(pt.find_control(), "Buscar ou ir para");
        assert_eq!(en.find_control(), "Search or go to");
        assert_eq!(
            pt.find_placeholder(),
            "Buscar itens, ir para um projeto ou pessoa"
        );
        assert_eq!(
            en.find_placeholder(),
            "Search items, go to a project or person"
        );
        assert_eq!(pt.section_count("Itens", "46"), "Itens · 46");
        assert_eq!(
            pt.items_of("Maria Fernanda", "12"),
            "Itens de Maria Fernanda · 12"
        );
        assert_eq!(
            en.items_of("Maria Fernanda", "12"),
            "Items of Maria Fernanda · 12"
        );
        assert_eq!(pt.total(46, false), "46");
        assert_eq!(pt.total(200, true), "mais de 200");
        assert_eq!(en.total(200, true), "more than 200");
        assert_eq!(
            pt.search_failed(),
            "A busca falhou. Digite de novo para tentar."
        );
        assert_eq!(
            en.search_failed(),
            "The search failed. Type again to retry."
        );
        assert_eq!(
            (pt.results_label(), en.results_label()),
            ("Resultados", "Results")
        );
        assert_eq!(pt.person_items(12), "12 itens");
        assert_eq!(pt.person_items(1), "1 item");
        assert_eq!(en.person_items(12), "12 items");
        assert_eq!(en.person_items(1), "1 item");
        assert_eq!(pt.results(48), "48 resultados");
        assert_eq!(pt.results(1), "1 resultado");
        assert_eq!(en.results(48), "48 results");
        assert_eq!(en.results(1), "1 result");
        assert_eq!(pt.results_over(), "mais de 200 resultados");
        assert_eq!(en.results_over(), "more than 200 results");
        assert_eq!(
            pt.nothing_with("orçamento hostgator"),
            "Nada com «orçamento hostgator»."
        );
        assert_eq!(
            en.nothing_with("orçamento hostgator"),
            "Nothing with “orçamento hostgator”."
        );
        assert_eq!(
            pt.nothing_help(),
            "A busca olha itens que valem e que não valem mais, projetos e pessoas. Ela acha começos de palavra: tente uma palavra mais curta."
        );
        assert_eq!(
            en.nothing_help(),
            "Search looks at items in effect and no longer in effect, projects and people. It matches the start of words: try a shorter word."
        );
    }
}
