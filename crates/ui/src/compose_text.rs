//! The compose field's text: where the `#` and `@` list opens and what goes to `capture`. Pure
//! rules, no I/O.

use std::ops::Range;

use ibid_core::mentions::MentionSource;
use ibid_core::tags::{TagKind, tag_spans};
use ibid_core::usecases::valid_name;

/// A `#` or `@` before the cursor, with what was written after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    /// Where the sign is, in bytes.
    pub start: usize,
    pub sigil: char,
    pub query: String,
}

/// The `#` or `@` the cursor (`caret`, in bytes) is writing, outside the markings already made. The
/// sign opens at the start of the text or after a space. Without quotes, it is the first character
/// of the word (`#acme/site#14`) and a space ends the query. With quotes (`#"água vi`), the query
/// is what comes after them, with spaces, up to the closing quote or a line break.
pub fn trigger(text: &str, caret: usize, pills: &[Range<usize>]) -> Option<Trigger> {
    let before = text.get(..caret)?;
    let boundary = |at: usize| {
        before[..at]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace)
    };
    let quoted = before.match_indices(['#', '@']).rev().find(|(at, _)| {
        before[at + 1..].starts_with('"')
            && !before[at + 2..].contains(['"', '\n', '\r'])
            && boundary(*at)
    });
    let (start, query) = match quoted {
        Some((at, _)) => (at, &before[at + 2..]),
        None => {
            let word = before
                .char_indices()
                .rev()
                .find(|(_, c)| c.is_whitespace())
                .map_or(0, |(i, c)| i + c.len_utf8());
            if !before[word..].starts_with(['#', '@']) {
                return None;
            }
            (word, &before[word + 1..])
        }
    };
    if pills.iter().any(|p| p.contains(&start)) {
        return None;
    }
    Some(Trigger {
        start,
        sigil: before[start..].chars().next()?,
        query: query.to_owned(),
    })
}

/// What the list can offer: without the old names that no marking reads whole.
pub fn offerable(src: &MentionSource) -> MentionSource {
    MentionSource {
        projects: src
            .projects
            .iter()
            .filter(|(n, ..)| valid_name(n))
            .cloned()
            .collect(),
        items: src.items.clone(),
        people: src
            .people
            .iter()
            .filter(|n| valid_name(n))
            .cloned()
            .collect(),
        linked: src.linked.clone(),
    }
}

/// The marking the core reads for the chosen name (`#nome`, `@nome` or `dono/repo#12`): in quotes
/// when the name alone would not be read whole, like `#"água viva"`.
pub fn tag_for(label: &str) -> String {
    let whole = |s: &str| {
        matches!(tag_spans(s).as_slice(),
            [(r, TagKind::Project | TagKind::Person)] if *r == (0..s.len()))
    };
    match label.chars().next() {
        Some(sigil @ ('#' | '@')) if !whole(label) => format!("{sigil}\"{}\"", &label[1..]),
        _ => label.to_owned(),
    }
}

/// What goes to `capture`: the field's text with each chosen marking (`(where, name)`) written as
/// the core reads it.
pub fn note_text(text: &str, pills: &[(Range<usize>, String)]) -> String {
    let mut pills: Vec<_> = pills.iter().collect();
    pills.sort_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (r, label) in pills {
        if r.start < from || r.end > text.len() {
            continue;
        }
        out.push_str(&text[from..r.start]);
        out.push_str(&tag_for(label));
        from = r.end;
    }
    out.push_str(&text[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibid_core::tags::tag_name;

    fn t(text: &str, caret: usize, pills: &[Range<usize>]) -> Option<(usize, char, String)> {
        trigger(text, caret, pills).map(|t| (t.start, t.sigil, t.query))
    }

    #[test]
    fn a_trigger_starts_at_the_beginning_or_after_a_space() {
        assert_eq!(t("#", 1, &[]), Some((0, '#', String::new())));
        assert_eq!(t("ver #not", 8, &[]), Some((4, '#', "not".into())));
        assert_eq!(
            t("linha\n@jo", "linha\n@jo".len(), &[]),
            Some((6, '@', "jo".into()))
        );
        assert_eq!(t("e#1", 3, &[]), None, "after a letter it does not open");
        assert_eq!(t("a@b", 3, &[]), None);
    }

    #[test]
    fn the_query_is_what_lies_between_the_sign_and_the_caret() {
        let text = "ver #notas e mais";
        assert_eq!(t(text, 7, &[]), Some((4, '#', "no".into())));
        let text = "ação @joã";
        assert_eq!(t(text, text.len(), &[]), Some((7, '@', "joã".into())));
        assert_eq!(
            t(text, 3, &[]),
            None,
            "the cursor in the middle of a letter"
        );
    }

    #[test]
    fn a_space_or_a_new_line_ends_the_trigger() {
        let text = "#água viva";
        assert_eq!(t(text, text.len(), &[]), None);
        assert_eq!(t("#a\nb", 4, &[]), None);
    }

    #[test]
    fn a_quoted_query_may_have_spaces_until_the_closing_quote_or_a_line_break() {
        let text = "#\"água vi";
        assert_eq!(t(text, text.len(), &[]), Some((0, '#', "água vi".into())));
        let text = "ver @\"Maria Fer";
        assert_eq!(t(text, text.len(), &[]), Some((4, '@', "Maria Fer".into())));
        let text = "#\"água viva\"";
        assert_eq!(t(text, text.len(), &[]), None, "the closing quote ends it");
        let text = "#\"água\nvi";
        assert_eq!(t(text, text.len(), &[]), None, "the line break ends it");
        let text = "#\"água viva\" e #\"no";
        assert_eq!(t(text, text.len(), &[]), Some((16, '#', "no".into())));
        let text = "x#\"água vi";
        assert_eq!(
            t(text, text.len(), &[]),
            None,
            "after a letter it does not open"
        );
    }

    #[test]
    fn the_sign_is_the_first_of_the_word() {
        let text = "ver #acme/site#14";
        assert_eq!(
            t(text, text.len(), &[]),
            Some((4, '#', "acme/site#14".into()))
        );
        assert_eq!(
            t("(#a", 3, &[]),
            None,
            "after a parenthesis it does not open"
        );
    }

    #[test]
    fn only_names_a_tag_can_carry_whole_are_offered() {
        use ibid_core::mentions::{MentionSource, Offer, offers};
        let src = MentionSource {
            projects: [
                "água viva",
                "o \"site\"",
                "linha\nquebrada",
                "v2.",
                "2027",
                "c++",
                "notas",
            ]
            .into_iter()
            .map(|n| (n.to_owned(), 0, false))
            .collect(),
            items: Vec::new(),
            people: vec!["Maria Fernanda".into(), "Ana \"RH\"".into(), "João".into()],
            linked: Vec::new(),
        };
        let ok = offerable(&src);
        let mut seen = 0;
        for (sigil, kind) in [('#', TagKind::Project), ('@', TagKind::Person)] {
            let o = offers(sigil, "", &ok);
            for offer in o.projects.iter().chain(&o.people) {
                let name = match offer {
                    Offer::Project { name, .. } | Offer::Person { name } => name,
                    _ => unreachable!("only names"),
                };
                assert!(!name.contains(['"', '\n']), "{name:?} is not offered");
                let label = format!("{sigil}{name}");
                let note = note_text(&label, &[(0..label.len(), label.clone())]);
                let spans = tag_spans(&note);
                assert_eq!(spans, [(0..note.len(), kind)], "{note}");
                assert_eq!(tag_name(&note), name, "{note}");
                seen += 1;
            }
        }
        assert_eq!(seen, 7, "5 projects and 2 people that give a whole marking");
    }

    #[test]
    fn a_sign_inside_a_pill_opens_nothing() {
        let text = "ver #notas ";
        let pill = 4..10;
        assert_eq!(t(text, 10, &[pill]), None);
        assert_eq!(t(text, 10, &[]), Some((4, '#', "notas".into())));
    }

    /// The names the core reads in the text that goes to `capture`.
    fn read(text: &str) -> Vec<(TagKind, String)> {
        tag_spans(text)
            .into_iter()
            .map(|(r, k)| {
                let tag = &text[r];
                let name = match k {
                    TagKind::Project | TagKind::Person => tag_name(tag).to_owned(),
                    TagKind::Item | TagKind::BareItem => tag.to_owned(),
                };
                (k, name)
            })
            .collect()
    }

    #[test]
    fn note_text_writes_what_the_core_reads_back() {
        let text = "#notas e #água viva com @Maria Fernanda, ver acme/site#12 ";
        let at = |s: &str| {
            let i = text.find(s).unwrap();
            (i..i + s.len(), s.to_owned())
        };
        let pills = [
            at("#notas"),
            at("#água viva"),
            at("@Maria Fernanda"),
            at("acme/site#12"),
        ];
        let note = note_text(text, &pills);
        assert_eq!(
            note,
            r#"#notas e #"água viva" com @"Maria Fernanda", ver acme/site#12 "#
        );
        assert_eq!(
            read(&note),
            [
                (TagKind::Project, "notas".into()),
                (TagKind::Project, "água viva".into()),
                (TagKind::Person, "Maria Fernanda".into()),
                (TagKind::Item, "acme/site#12".into()),
            ]
        );
    }

    #[test]
    fn names_the_plain_reader_would_cut_go_between_quotes() {
        assert_eq!(
            tag_for("#site-institucional-da-cooperativa-2027"),
            "#site-institucional-da-cooperativa-2027"
        );
        assert_eq!(tag_for("#v2."), "#\"v2.\"");
        assert_eq!(tag_for("#2027"), "#\"2027\"");
        assert_eq!(tag_for("@joão.silva"), "@joão.silva");
        for label in ["#v2.", "#2027", "#c++", "@Ana (RH)"] {
            let note = tag_for(label);
            assert_eq!(read(&note).len(), 1, "{note}");
            assert_eq!(read(&note)[0].1, label[1..], "{note}");
        }
    }

    #[test]
    fn text_without_pills_goes_as_written() {
        assert_eq!(note_text("só #notas digitado", &[]), "só #notas digitado");
    }
}
