//! The text of «Excluídos»: the sidebar row and its page.

use chrono::NaiveDate;

use super::{Lang, T};

strings! {
    deleted_place: "Excluídos", "Deleted";
    nothing_deleted: "Nada excluído.", "Nothing deleted.";
    nothing_deleted_body: "O que você excluir aparece aqui e pode ser restaurado.", "What you delete shows up here and can be restored.";
    deleted_rows: "Notas e itens excluídos", "Deleted notes and items";
    note_kind: "Nota", "Note";
    only_whole_note: "Só a nota inteira pode ser apagada definitivamente.", "Only the whole note can be deleted permanently.";
}

impl T {
    /// The sidebar count's tooltip and label: what «Excluídos» holds.
    pub fn deleted_count(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 nota ou item excluído".into(),
            (Lang::Pt, n) => format!("{n} notas ou itens excluídos"),
            (Lang::En, 1) => "1 deleted note or item".into(),
            (Lang::En, n) => format!("{n} deleted notes or items"),
        }
    }

    /// «Excluída em 18/12» for a note (always feminine) / "Deleted on Dec 18".
    pub fn note_deleted_on(&self, d: NaiveDate, today: NaiveDate) -> String {
        self.undone_on(ibid_core::model::ClaimKind::Decision, d, today)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Lang, T};

    #[test]
    fn the_deleted_sentences_in_both_languages() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        assert_eq!(T(Lang::Pt).note_deleted_on(d, today), "Excluída em 14/12");
        assert_eq!(T(Lang::En).note_deleted_on(d, today), "Deleted on Dec 14");
        assert_eq!(T(Lang::Pt).nothing_deleted(), "Nada excluído.");
        assert_eq!(T(Lang::Pt).deleted_count(2), "2 notas ou itens excluídos");
        assert_eq!(T(Lang::En).deleted_count(1), "1 deleted note or item");
    }
    use chrono::NaiveDate;
}
