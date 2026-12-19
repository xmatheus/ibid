//! Case- and accent-insensitive comparison, shared by search, sorting and the `#` and `@` offers.

/// Lowercase and without Portuguese accents.
// shortcut: precomposed accents only; NFD (combining accents) is not folded. Switch to Unicode normalization if input arrives decomposed.
pub fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn folds_case_and_accents() {
        assert_eq!(fold("Água Viva, AÇÃO"), "agua viva, acao");
    }
}
