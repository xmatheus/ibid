//! The ibid window in Rune. `main.rs` only wires the pieces together and opens the window.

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
pub(crate) mod tests {
    /// The text of a source file before its first inline test module (`#[cfg(test)]` then
    /// `[pub(..)] mod name {`). A `#[cfg(test)] mod name;` line only declares a file, so the code after it is
    /// still the window's and still checked.
    pub(crate) fn code_outside_tests(text: &str) -> &str {
        let inline = text.match_indices("#[cfg(test)]\n").find(|(i, m)| {
            let rest = &text[i + m.len()..];
            let line = rest[..rest.find('\n').unwrap_or(rest.len())].trim_end();
            line.contains("mod ") && line.ends_with('{')
        });
        inline.map_or(text, |(i, _)| &text[..i])
    }

    /// The guard of the guards: a violation after a file-module declaration is still seen; the
    /// inline test module is not.
    #[test]
    fn the_guards_read_past_a_test_file_declaration() {
        let planted = "#[cfg(test)]\nmod tests;\n\nfn b() { row().role(\"button\") }\n\
                       #[cfg(test)]\nmod tests {\n    fn t() { row().role(\"link\") }\n}\n";
        let code = code_outside_tests(planted);
        assert!(code.contains(r#".role("button")"#), "{code}");
        assert!(!code.contains(r#".role("link")"#), "{code}");
        assert_eq!(code_outside_tests("fn a() {}\n"), "fn a() {}\n");
    }

    /// The code outside the tests of each `src` file, with the relative path, except the modules
    /// that exist only in tests or scenes.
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
                    files.push((rel, code_outside_tests(&text).to_owned()));
                }
            }
        }
        assert!(files.len() > 3, "read the src files: {}", files.len());
        files
    }

    /// The Store's rules are core use cases: outside the tests, the window does not call these port
    /// methods directly.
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
                assert!(
                    !code.contains(rule),
                    "{rel} calls «{rule}» outside the tests"
                );
            }
        }
    }

    /// Only `nav.rs` changes the screen (and `state.rs`, when opening the database).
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
            assert!(!assigns, "{rel} changes the screen");
        }
    }

    /// Buttons and links come from `view/parts.rs` (and `view/button.rs`): no other view builds
    /// them by hand.
    #[test]
    fn buttons_and_links_come_from_parts() {
        for (rel, code) in window_code() {
            if rel == "view/parts.rs" || rel == "view/button.rs" {
                continue;
            }
            for role in [r#".role("button")"#, r#".role("link")"#] {
                assert!(!code.contains(role), "{rel} builds «{role}» by hand");
            }
        }
    }
}
