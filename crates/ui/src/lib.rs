//! A janela do ibid em Rune. `main.rs` só liga as peças e abre a janela.

pub mod app;
pub mod attach;
#[cfg(test)]
mod boards_test;
pub mod clip;
pub mod compose;
pub mod compose_text;
pub mod events;
pub mod health;
pub mod i18n;
#[path = "../assets/icons.rs"]
pub mod icons;
pub mod load;
pub mod nav;
#[cfg(any(test, feature = "scenes"))]
pub mod sample;
mod scenes;
pub mod screens;
pub mod state;
#[cfg(test)]
mod testing;
pub mod theme;
pub mod view;
pub mod worker;

#[cfg(test)]
mod tests {
    /// O código fora dos testes de cada arquivo de `src`, com o caminho relativo, menos os
    /// módulos que só existem nos testes ou nas cenas.
    fn window_code() -> Vec<(String, String)> {
        const SKIP: &[&str] = &[
            "sample.rs",
            "testing.rs",
            "boards_test.rs",
            "worker/tests.rs",
            "worker/tests_settings.rs",
            "worker/tests_cancel.rs",
            "worker/tests_move.rs",
            "worker/tests_item.rs",
            "view/item/tests.rs",
        ];
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![src.clone()];
        let mut files = Vec::new();
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let rel = path
                    .strip_prefix(&src)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                if path.is_dir() {
                    stack.push(path);
                } else if rel.ends_with(".rs") && !SKIP.contains(&rel.as_str()) {
                    let text = std::fs::read_to_string(&path).unwrap();
                    let code = text.split("#[cfg(test)]\nmod tests").next().unwrap();
                    files.push((rel, code.to_owned()));
                }
            }
        }
        assert!(files.len() > 3, "leu os arquivos de src: {}", files.len());
        files
    }

    /// As regras da Store são casos de uso do core: fora dos testes, a janela não chama estes
    /// métodos da porta direto.
    #[test]
    fn the_window_applies_no_store_rule_of_its_own() {
        const RULES: &[&str] = &[
            "set_message_state(",
            "relations_touching(",
            "claims_of_message(",
            ".question(",
            "last_read(",
            "message_state(",
        ];
        for (rel, code) in window_code() {
            for rule in RULES {
                assert!(!code.contains(rule), "{rel} chama «{rule}» fora dos testes");
            }
        }
    }

    /// Só `nav.rs` troca a tela (e `state.rs`, ao abrir o banco).
    #[test]
    fn only_nav_changes_the_screen() {
        for (rel, code) in window_code() {
            if rel == "nav.rs" || rel == "state.rs" || rel.starts_with("scenes") {
                continue;
            }
            let squeezed: String = code.split_whitespace().collect();
            let assigns = squeezed
                .match_indices(".screen=")
                .any(|(i, m)| !squeezed[i + m.len()..].starts_with('='));
            assert!(!assigns, "{rel} troca a tela");
        }
    }

    /// Botões e links saem de `view/parts.rs` (e `view/button.rs`): nenhuma outra vista os monta à
    /// mão.
    #[test]
    fn buttons_and_links_come_from_parts() {
        for (rel, code) in window_code() {
            if rel == "view/parts.rs" || rel == "view/button.rs" {
                continue;
            }
            for role in [r#".role("button")"#, r#".role("link")"#] {
                assert!(!code.contains(role), "{rel} monta «{role}» à mão");
            }
        }
    }
}
