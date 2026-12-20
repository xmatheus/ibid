//! The palette search (Ctrl K): projects, people and items, and where the text matches the query.

use crate::card::CardLine;
use crate::fold::fold;
use crate::ids::EntityId;
use crate::model::Entity;
use crate::usecases::SidebarRow;
use std::ops::Range;

/// How many items the list shows, how many the search reads and how many names of each kind.
pub const PALETTE_ROWS: usize = 50;
pub const PALETTE_SCAN: usize = 200;
pub const PALETTE_NAMES: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PaletteQuery {
    pub text: String,
    /// Only items that mention this person.
    pub person: Option<EntityId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Found {
    pub projects: Vec<SidebarRow>,
    /// Each person with how many current items mention them.
    pub people: Vec<(Entity, usize)>,
    pub items: Vec<CardLine>,
    /// How many items matched among those read.
    pub total: usize,
    /// The reading stopped at `PALETTE_SCAN`.
    pub capped: bool,
}

/// The spans of `text` (in bytes) that the query matches: each query word as the start of a
/// word of the text, by the folding of `fold.rs` (ignoring case and accents). In order, without
/// overlap. SQLite (`unicode61 remove_diacritics 2`) matches more (`munoz` finds «Muñoz»,
/// `ist` finds «İstanbul»): a row the `Store` found may come without highlight.
pub fn hits(text: &str, query: &str) -> Vec<Range<usize>> {
    let terms = terms(query);
    let mut out: Vec<Range<usize>> = words(text)
        .flat_map(|w| {
            terms.iter().filter_map(move |t| {
                prefix_end(&text[w.clone()], t).map(|end| w.start..w.start + end)
            })
        })
        .collect();
    out.sort_by_key(|r| (r.start, std::cmp::Reverse(r.end)));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for r in out {
        match merged.last_mut() {
            Some(last) if r.start < last.end => last.end = last.end.max(r.end),
            _ => merged.push(r),
        }
    }
    merged
}

/// Every query word matches the text (the `SearchMode::All` rule, by the folding of
/// `fold.rs`); a query with no word does not match.
pub fn matches(text: &str, query: &str) -> bool {
    let terms = terms(query);
    !terms.is_empty()
        && terms
            .iter()
            .all(|t| words(text).any(|w| prefix_end(&text[w], t).is_some()))
}

/// The query words, folded: runs of letters and digits.
fn terms(query: &str) -> Vec<String> {
    fold(query)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The runs of letters and digits of the text, in bytes.
fn words(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    text.char_indices()
        .filter(|&(i, c)| {
            c.is_alphanumeric()
                && !text[..i]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphanumeric)
        })
        .map(|(i, _)| {
            let len = text[i..]
                .find(|c: char| !c.is_alphanumeric())
                .unwrap_or(text.len() - i);
            i..i + len
        })
}

/// Where, in bytes, the start of `word` that folds to `term` ends.
fn prefix_end(word: &str, term: &str) -> Option<usize> {
    let mut folded = String::new();
    for (i, c) in word.char_indices() {
        folded.push_str(&fold(c.encode_utf8(&mut [0; 4])));
        if folded.len() >= term.len() {
            return folded.starts_with(term).then_some(i + c.len_utf8());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found<'a>(text: &'a str, query: &str) -> Vec<&'a str> {
        hits(text, query).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn a_word_start_matches() {
        let text = "Lançamento passa para março";
        let start = text.find("março").unwrap();
        assert_eq!(hits(text, "mar"), vec![start..start + 3]);
    }

    #[test]
    fn case_and_accents_are_folded() {
        assert_eq!(found("Ação em lote", "acao"), ["Ação"]);
        assert_eq!(found("migração não é só", "NAO"), ["não"]);
    }

    #[test]
    fn two_words_give_two_ranges() {
        assert_eq!(
            found("A migração não é só trocar o banco", "banco migr"),
            ["migr", "banco"]
        );
    }

    #[test]
    fn no_match_gives_none() {
        assert!(hits("Lançamento passa para março", "abril").is_empty());
        assert!(
            hits("Lançamento passa para março", "arço").is_empty(),
            "only the start of a word"
        );
        assert!(hits("Lançamento", "  ").is_empty());
    }
}
