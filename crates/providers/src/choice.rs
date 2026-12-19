//! Qual programa de modelo e qual modelo a pessoa pode escolher, e quais estão instalados.

use crate::{ProviderKind, detect_kind_in, kind_named, models};
use std::path::PathBuf;

const KINDS: [ProviderKind; 3] = [
    ProviderKind::Claude,
    ProviderKind::OpenCode,
    ProviderKind::Cursor,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoiceError {
    /// Nenhum programa conhecido com esse nome.
    Unknown,
    /// Conhecido, mas sem como desligar as ferramentas (`ProviderKind::unsupported_reason`).
    Unsupported(ProviderKind),
    UnknownModel {
        valid: Vec<String>,
    },
}

/// O programa pelo nome da configuração (`claude`) ou do programa (`cursor-agent`), se pode ser usado.
pub fn provider_choice(name: &str) -> Result<ProviderKind, ChoiceError> {
    let kind = kind_named(name).ok_or(ChoiceError::Unknown)?;
    match kind.unsupported_reason() {
        Some(_) => Err(ChoiceError::Unsupported(kind)),
        None => Ok(kind),
    }
}

pub fn model_choice(kind: ProviderKind, model: &str) -> Result<(), ChoiceError> {
    let valid = models(kind).map_err(|_| ChoiceError::Unsupported(kind))?;
    if valid.iter().any(|m| m == model) {
        Ok(())
    } else {
        Err(ChoiceError::UnknownModel { valid })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub kind: ProviderKind,
    /// O programa está numa das pastas.
    pub found: bool,
    pub usable: bool,
    /// A resposta do `--version`; None se não foi rodado ou falhou.
    pub version: Option<String>,
}

/// Os três programas conhecidos, sempre três linhas, nesta ordem. Roda o `--version` só de um
/// programa que pode ser usado e foi achado.
pub fn installed_in(dirs: &[PathBuf]) -> Vec<Installed> {
    KINDS
        .into_iter()
        .map(|kind| {
            let found = dirs.iter().any(|d| d.join(kind.program()).is_file());
            let usable = kind.unsupported_reason().is_none();
            let version = (found && usable)
                .then(|| detect_kind_in(dirs, kind).map(|d| d.version))
                .flatten();
            Installed {
                kind,
                found,
                usable,
                version,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn only_a_usable_known_program_can_be_chosen() {
        assert_eq!(provider_choice("claude"), Ok(ProviderKind::Claude));
        assert_eq!(
            provider_choice("opencode"),
            Err(ChoiceError::Unsupported(ProviderKind::OpenCode))
        );
        assert_eq!(
            provider_choice("cursor-agent"),
            Err(ChoiceError::Unsupported(ProviderKind::Cursor))
        );
        assert_eq!(provider_choice("x"), Err(ChoiceError::Unknown));
    }

    #[test]
    fn a_model_must_be_one_the_program_offers() {
        assert_eq!(model_choice(ProviderKind::Claude, "opus"), Ok(()));
        assert_eq!(
            model_choice(ProviderKind::Claude, "gpt-água"),
            Err(ChoiceError::UnknownModel {
                valid: ["sonnet", "haiku", "opus"].map(String::from).to_vec()
            })
        );
        assert_eq!(
            model_choice(ProviderKind::OpenCode, "sonnet"),
            Err(ChoiceError::Unsupported(ProviderKind::OpenCode))
        );
    }

    #[test]
    fn installed_has_three_rows_and_runs_only_a_usable_program() {
        let _g = crate::tests::lock();
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("chamadas de migração.log");
        for name in ["claude", "opencode"] {
            let p = dir.path().join(name);
            fs::write(
                &p,
                format!(
                    "#!/bin/sh\necho \"{name} $*\" >> '{}'\necho '9.9 (não é o de verdade)'\n",
                    log.display()
                ),
            )
            .unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let rows = installed_in(&[dir.path().to_path_buf()]);
        let row = |kind, found, usable, version: Option<&str>| Installed {
            kind,
            found,
            usable,
            version: version.map(String::from),
        };
        assert_eq!(
            rows,
            [
                row(
                    ProviderKind::Claude,
                    true,
                    true,
                    Some("9.9 (não é o de verdade)")
                ),
                row(ProviderKind::OpenCode, true, false, None),
                row(ProviderKind::Cursor, false, false, None),
            ]
        );
        assert_eq!(fs::read_to_string(&log).unwrap(), "claude --version\n");
        let empty = tempfile::tempdir().unwrap();
        let rows = installed_in(&[empty.path().to_path_buf()]);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| !r.found && r.version.is_none()));
    }
}
