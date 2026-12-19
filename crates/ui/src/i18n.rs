//! Todo texto visível na janela, em português do Brasil e em inglês. Nenhum outro arquivo do
//! crate escreve texto para a pessoa.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Pt,
    En,
}

/// `LC_ALL`, depois `LC_MESSAGES`, depois `LANG`: o primeiro não vazio decide. `pt*` é
/// português; qualquer outro valor, ou nenhum, é inglês.
pub fn lang_from_env(get: impl Fn(&str) -> Option<String>) -> Lang {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(&get)
        .find(|v| !v.is_empty());
    match locale {
        Some(v) if is_pt(&v) => Lang::Pt,
        _ => Lang::En,
    }
}

/// `pt` seguido do fim ou de `_`, `-`, `.` ou `@`, sem olhar maiúsculas: `ptx` não é português.
fn is_pt(locale: &str) -> bool {
    locale
        .to_ascii_lowercase()
        .strip_prefix("pt")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['_', '-', '.', '@']))
}

pub struct T(pub Lang);

impl T {
    /// A pasta não abriu no gerenciador de arquivos: onde ela fica, para copiar.
    pub fn folder_not_opened(&self, dir: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Não foi possível abrir a pasta. Ela fica em {dir}"),
            Lang::En => format!("The folder could not be opened. It is at {dir}"),
        }
    }
}

macro_rules! strings {
    ($($name:ident: $pt:literal, $en:literal;)*) => {
        impl T {
            $(pub fn $name(&self) -> &'static str {
                match self.0 { Lang::Pt => $pt, Lang::En => $en }
            })*
        }

        #[cfg(test)]
        const ALL: &[(&str, &str, &str)] = &[$((stringify!($name), $pt, $en)),*];
    };
}

strings! {
    // barra lateral
    brand: "ibid", "ibid";
    chat: "Chat", "Chat";
    inbox: "Notas sem projeto", "Notes without a project";
    projects: "Projetos", "Projects";
    open_count: "abertas", "open";
    // campo de escrever
    placeholder: "Escreva uma nota", "Write a note";
    attach: "Anexar", "Attach";
    hash: "#", "#";
    at: "@", "@";
    hint_project: "projeto", "project";
    hint_person: "pessoa", "person";
    shift_enter: "Shift ↵", "Shift ↵";
    hint_newline: "nova linha", "new line";
    send: "Enviar", "Send";
    enter: "↵", "↵";
    // chat vazio
    empty_title: "Escreva como você escreveria no Slack", "Write the way you would in Slack";
    empty_body:
        "O ibid guarda a mensagem e organiza o que ela diz em decisões, tarefas, dúvidas e fatos. Quando uma nota contradiz outra, ele mostra o que mudou.",
        "ibid keeps the message and organizes what it says into decisions, tasks, questions and facts. When a note contradicts another, it shows what changed.";
    example_before: "mudamos pra sqlite, o ", "we moved to sqlite, ";
    example_person: "@João", "@João";
    example_middle: " revê até sexta ", " reviews it by Friday ";
    example_project: "#notas", "#notas";
    tag_project: " marca um projeto, issue ou PR. ", " tags a project, issue or PR. ";
    tag_person: " marca uma pessoa. Sem marcar nada também funciona.", " tags a person. Tagging nothing works too.";
    // banco que não abre
    error_tag: "Erro", "Error";
    fatal_title: "Não foi possível abrir o banco de notas", "The notes database could not be opened";
    fatal_not_a_database:
        "O arquivo existe, mas o SQLite não conseguiu lê-lo. O ibid não alterou nem apagou nada.",
        "The file exists, but SQLite could not read it. ibid did not change or delete anything.";
    fatal_other:
        "O SQLite não conseguiu abrir o arquivo. Confira se a pasta existe e se é possível escrever nela.",
        "SQLite could not open the file. Check that the folder exists and that it can be written to.";
    fatal_newer:
        "O banco foi criado por uma versão mais nova do ibid. Instale essa versão para abri-lo. O ibid não alterou nada.",
        "The database was created by a newer version of ibid. Install that version to open it. ibid did not change anything.";
    fatal_no_data_dir:
        "O ibid não encontrou onde guardar o banco de notas neste computador. Defina a variável de ambiente IBID_DB com o caminho de um arquivo e abra o ibid de novo.",
        "ibid found no place to keep the notes database on this computer. Set the IBID_DB environment variable to the path of a file and open ibid again.";
    try_again: "Tentar de novo", "Try again";
    open_folder: "Abrir a pasta", "Open the folder";
    copy_error: "Copiar o erro", "Copy the error";
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Textos iguais nos dois idiomas de propósito: nomes, teclas e símbolos.
    const SAME: &[&str] = &[
        "brand",
        "chat",
        "hash",
        "at",
        "shift_enter",
        "enter",
        "example_person",
        "example_project",
    ];

    const FORBIDDEN: &[&str] = &[
        "atualiz",
        "sincroniz",
        "afirmaç",
        "estrutur",
        "caixa de entrada",
    ];

    fn env(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect();
        move |k| {
            vars.iter()
                .find(|(name, _)| name == k)
                .map(|(_, v)| v.clone())
        }
    }

    #[test]
    fn language_comes_from_the_locale() {
        assert_eq!(lang_from_env(env(&[("LANG", "pt_BR.UTF-8")])), Lang::Pt);
        assert_eq!(lang_from_env(env(&[("LANG", "en_US.UTF-8")])), Lang::En);
        assert_eq!(lang_from_env(env(&[])), Lang::En);
        assert_eq!(lang_from_env(env(&[("LANG", "ptx")])), Lang::En);
        assert_eq!(lang_from_env(env(&[("LANG", "PT_BR.UTF-8")])), Lang::Pt);
        assert_eq!(lang_from_env(env(&[("LANG", "pt")])), Lang::Pt);
        assert_eq!(lang_from_env(env(&[("LANG", "pt@euro")])), Lang::Pt);
        assert_eq!(lang_from_env(env(&[("LANG", "C")])), Lang::En);
        assert_eq!(
            lang_from_env(env(&[("LC_ALL", "en_US.UTF-8"), ("LANG", "pt_BR.UTF-8")])),
            Lang::En
        );
        assert_eq!(
            lang_from_env(env(&[("LC_ALL", "pt_PT.UTF-8"), ("LANG", "en_US.UTF-8")])),
            Lang::Pt
        );
        assert_eq!(
            lang_from_env(env(&[
                ("LC_MESSAGES", "pt_BR.UTF-8"),
                ("LANG", "en_US.UTF-8")
            ])),
            Lang::Pt
        );
        assert_eq!(
            lang_from_env(env(&[("LC_ALL", ""), ("LANG", "pt_BR.UTF-8")])),
            Lang::Pt
        );
    }

    #[test]
    fn every_text_exists_in_both_languages_and_differs_unless_listed() {
        for (name, pt, en) in ALL {
            assert!(
                !pt.trim().is_empty() && !en.trim().is_empty(),
                "{name} vazio"
            );
            assert_eq!(pt == en, SAME.contains(name), "{name}: «{pt}» / «{en}»");
        }
        let (pt, en) = (
            T(Lang::Pt).folder_not_opened("/tmp/ação"),
            T(Lang::En).folder_not_opened("/tmp/ação"),
        );
        assert!(pt.ends_with("/tmp/ação") && en.ends_with("/tmp/ação") && pt != en);
        for name in SAME {
            assert!(
                ALL.iter().any(|(n, _, _)| n == name),
                "SAME cita {name}, que não existe"
            );
        }
    }

    #[test]
    fn texts_follow_the_wording_rules() {
        for (name, pt, en) in ALL {
            let lower = pt.to_lowercase();
            for word in FORBIDDEN {
                assert!(!lower.contains(word), "{name}: «{pt}» usa «{word}»");
            }
            for text in [pt, en] {
                assert!(!text.contains('!'), "{name}: sem exclamação: «{text}»");
            }
        }
    }

    #[test]
    fn no_other_source_file_uses_the_forbidden_words() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![src];
        let mut seen = 0;
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("i18n.rs")
                {
                    seen += 1;
                    let text = std::fs::read_to_string(&path).unwrap().to_lowercase();
                    for word in FORBIDDEN {
                        assert!(!text.contains(word), "{} usa «{word}»", path.display());
                    }
                }
            }
        }
        assert!(seen > 3, "leu os arquivos de src: {seen}");
    }
}
