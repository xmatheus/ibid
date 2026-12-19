//! Onde o texto de uma nota marca algo: `#projeto`, `@pessoa`, `dono/repo#12` e `#12`. Uma
//! função só, usada pelo organizar (que lê os nomes) e pela janela (que desenha as marcações).

use std::ops::Range;

use crate::host::ItemRef;

/// O que uma marcação cita.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagKind {
    /// `#notas`.
    Project,
    /// `@joão.silva`.
    Person,
    /// `dono/repo#12`, que lê como `ItemRef`.
    Item,
    /// `#12` sozinho: depende de um projeto com um repositório só.
    BareItem,
}

/// Letras, dígitos, `_`, `.` e `-`: o que cabe num nome depois de `#` ou `@`.
fn name_end(after: &str) -> usize {
    after
        .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '-')))
        .unwrap_or(after.len())
}

/// As marcações do texto, em bytes, na ordem em que começam.
///
/// `#projeto` e `@pessoa`: letras, dígitos, `_`, `.`, `-`, sem `.`/`-` no fim; só no início do
/// texto ou depois de algo que não é letra nem dígito (`a@b.com` não vale); só dígitos ficam de
/// fora. `dono/repo#12`: o mesmo limite antes do dono, número sem zero à esquerda que lê como
/// `ItemRef` (endereços como `…/issues/12` não valem). `#12` sozinho com as mesmas regras do
/// número. Um `#a/b#12` dá duas marcações que se sobrepõem; quem desenha escolhe.
pub fn tag_spans(text: &str) -> Vec<(Range<usize>, TagKind)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(off) = text[from..].find(['#', '@']) {
        let at = from + off;
        let after = &text[at + 1..];
        let end = name_end(after);
        from = at + 1 + end;
        if text[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
        {
            continue;
        }
        let name = after[..end].trim_end_matches(['.', '-']);
        if name.is_empty() || name.chars().all(char::is_numeric) {
            continue;
        }
        let kind = if text[at..].starts_with('#') {
            TagKind::Project
        } else {
            TagKind::Person
        };
        out.push((at..at + 1 + name.len(), kind));
    }
    let repo_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/');
    for (at, _) in text.match_indices('#') {
        let after = &text[at + 1..];
        let number = after[..name_end(after)].trim_end_matches(['.', '-']);
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let before = &text[..at];
        let start = before
            .char_indices()
            .rev()
            .find(|(_, c)| !repo_char(*c))
            .map_or(0, |(i, c)| i + c.len_utf8());
        if before[..start]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
        {
            continue;
        }
        let span = start..at + 1 + number.len();
        let ok = if start == at {
            !number.starts_with('0') && number.parse::<u64>().is_ok()
        } else {
            text[span.clone()].parse::<ItemRef>().is_ok()
        };
        if ok {
            out.push((
                span,
                if start == at {
                    TagKind::BareItem
                } else {
                    TagKind::Item
                },
            ));
        }
    }
    out.sort_by_key(|(r, _)| r.start);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(text: &str) -> Vec<(&str, TagKind)> {
        tag_spans(text)
            .into_iter()
            .map(|(r, k)| (&text[r], k))
            .collect()
    }

    #[test]
    fn each_kind_of_tag_with_its_span() {
        use TagKind::*;
        assert_eq!(
            spans("#notas, fala com @joão.silva. e-mail a@b.com, issue #123, (#ação-2) x#y"),
            [
                ("#notas", Project),
                ("@joão.silva", Person),
                ("#123", BareItem),
                ("#ação-2", Project)
            ]
        );
        assert_eq!(spans("ver acme/site#12."), [("acme/site#12", Item)]);
        assert_eq!(
            spans("\"#notas\" e (@Maria)"),
            [("#notas", Project), ("@Maria", Person)]
        );
        assert_eq!(
            spans("fim de frase #notas. @joão,"),
            [("#notas", Project), ("@joão", Person)]
        );
    }

    #[test]
    fn what_is_not_a_tag() {
        for text in [
            "acme/site#012",
            "./site#12",
            "acme/..#12",
            "acme/site#99999999999999999999999",
            "#٣٤",
            "#012",
            "a@b.com",
            "https://exemplo.com/pagina#intro",
            "https://github.com/acme/site/issues/12",
            "# e @ sozinhos",
            "e#1 -#12",
            "@123",
        ] {
            assert!(spans(text).is_empty(), "{text}: {:?}", spans(text));
        }
    }
}
