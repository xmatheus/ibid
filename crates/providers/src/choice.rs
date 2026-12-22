//! Which model program and which model the person can choose, and which are installed.

use crate::{ProviderKind, agents, detect_kind_in, kind_named, known_models};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoiceError {
    /// No known program with that name.
    Unknown,
    /// `valid`: the models known without asking the program; empty when it has to be asked.
    UnknownModel { valid: Vec<String> },
}

/// The program by its configuration name (`claude`) or program name (`cursor-agent`).
pub fn provider_choice(name: &str) -> Result<ProviderKind, ChoiceError> {
    kind_named(name).ok_or(ChoiceError::Unknown)
}

/// Runs nothing: a program whose models depend on the account only has the name's shape checked.
pub fn model_choice(kind: ProviderKind, model: &str) -> Result<(), ChoiceError> {
    let valid = known_models(kind);
    let ok = match &valid {
        Some(v) => v.iter().any(|m| m == model),
        None => agents::is_model_id(model),
    };
    ok.then_some(()).ok_or(ChoiceError::UnknownModel {
        valid: valid.unwrap_or_default(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub kind: ProviderKind,
    /// The program is in one of the folders.
    pub found: bool,
    /// The answer to `--version`; None if it was not run or failed.
    pub version: Option<String>,
    /// What it offers, in its own order; empty if not found or not asked (`list_models`).
    pub models: Vec<String>,
}

/// The known programs, always one row each, in the order of `ProviderKind::ALL`. Runs `--version`
/// only for a program that was found.
pub fn installed_in(dirs: &[PathBuf]) -> Vec<Installed> {
    ProviderKind::ALL
        .into_iter()
        .map(|kind| Installed {
            kind,
            found: dirs.iter().any(|d| d.join(kind.program()).is_file()),
            version: detect_kind_in(dirs, kind).map(|d| d.version),
            models: vec![],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_program_is_chosen_by_either_name() {
        for kind in ProviderKind::ALL {
            assert_eq!(provider_choice(kind.name()), Ok(kind));
            assert_eq!(provider_choice(kind.program()), Ok(kind));
        }
        assert_eq!(provider_choice("x"), Err(ChoiceError::Unknown));
    }

    #[test]
    fn a_model_must_be_one_the_program_offers() {
        assert_eq!(model_choice(ProviderKind::Claude, "opus"), Ok(()));
        assert_eq!(
            model_choice(ProviderKind::Claude, "gpt-água"),
            Err(ChoiceError::UnknownModel {
                valid: ["haiku", "sonnet", "opus"].map(String::from).to_vec()
            })
        );
        let open = |m| model_choice(ProviderKind::OpenCode, m).is_ok();
        assert!(open("auto") && open("opencode-go/glm-5.3-flash"));
        // Never something the program would read as another option, or as two words.
        assert!(!open("") && !open("--auto") && !open("a b") && !open("a\nb"));
    }

    #[test]
    fn installed_has_a_row_for_each_program_and_runs_only_what_it_found() {
        let _g = crate::tests::lock();
        let dir = tempfile::tempdir().unwrap();
        for name in ["claude", "agy"] {
            let p = dir.path().join(name);
            fs::write(&p, "#!/bin/sh\necho \"9.9 $*\"\n").unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let rows = installed_in(&[dir.path().to_path_buf()]);
        let got: Vec<_> = rows
            .iter()
            .map(|r| (r.kind, r.found, r.version.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                (ProviderKind::Claude, true, Some("9.9 --version")),
                (ProviderKind::OpenCode, false, None),
                (ProviderKind::Cursor, false, None),
                (ProviderKind::Antigravity, true, Some("9.9 --version")),
            ]
        );
    }
}
