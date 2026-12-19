//! Comparação sem caixa e sem acento, a mesma para busca, ordenação e ofertas de `#` e `@`.

/// Minúsculas e sem os acentos do português.
// shortcut: só acentos pré-compostos; NFD (acento combinante) não é dobrado. Trocar por normalização Unicode se a entrada vier decomposta.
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
