use std::path::{Path, PathBuf};

use rune::AppHandle;

use crate::compose::{DataDir, Deps, Env, OpenError, db_path, open};
use crate::i18n::{Lang, lang_from_env};

pub enum Screen {
    /// O banco não abriu: tela inteira, sem barra lateral.
    Fatal(OpenError),
    Chat(Chat),
}

/// O chat. Vazio nesta etapa; mensagens e projetos chegam com a barra lateral e o fluxo.
#[derive(Default)]
pub struct Chat {
    /// O banco aberto; `None` em telas montadas sem banco (testes e cenas).
    pub deps: Option<Deps>,
}

pub struct State {
    pub screen: Screen,
    pub lang: Lang,
    /// O arquivo do banco, quando se sabe qual é: "Tentar de novo" reabre este, "Abrir a pasta"
    /// abre a pasta dele.
    pub db: Option<PathBuf>,
    /// Abre uma pasta no gerenciador de arquivos e diz se conseguiu começar; os testes trocam
    /// por um que só anota.
    pub open_folder: fn(&Path) -> bool,
    /// A última tentativa de abrir a pasta não começou: a tela mostra onde ela fica.
    pub folder_failed: bool,
    /// Leitura do ambiente (`IBID_DB`, `HOME`…); os testes trocam por uma que não toca o real.
    pub env: Box<Env>,
    /// A pasta de dados do sistema (`dirs::data_dir`); os testes trocam por uma temporária ou nenhuma.
    pub data_dir: DataDir,
    pub handle: Option<AppHandle<State>>,
}

/// O estado do começo. Com uma opção de ferramenta do Rune (`--snap`, `--scene`, `--tree`…) não
/// abre banco nenhum: as cenas montam a tela que querem.
pub fn start(
    tooling: bool,
    env: Box<Env>,
    data_dir: DataDir,
    open_folder: fn(&Path) -> bool,
    handle: Option<AppHandle<State>>,
) -> State {
    let lang = lang_from_env(|k| env(k).and_then(|v| v.into_string().ok()));
    let mut db = None;
    let screen = if tooling {
        Screen::Chat(Chat::default())
    } else {
        open_screen(&mut db, &*env, data_dir)
    };
    State {
        screen,
        lang,
        db,
        open_folder,
        folder_failed: false,
        env,
        data_dir,
        handle,
    }
}

/// O gerenciador de arquivos do sistema; uma thread espera por ele para não deixar zumbi.
pub fn system_open_folder(dir: &Path) -> bool {
    match std::process::Command::new("xdg-open").arg(dir).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

/// Abre o banco `db` (ou o que `db_path` indicar, guardando-o em `db`) e diz que tela mostrar.
pub fn open_screen(db: &mut Option<PathBuf>, env: &Env, data_dir: DataDir) -> Screen {
    let path = match db {
        Some(p) => Ok(p.clone()),
        None => db_path(env, data_dir),
    };
    let opened = path.and_then(|p| {
        let opened = open(&p);
        *db = Some(p);
        opened
    });
    match opened {
        Ok(deps) => Screen::Chat(Chat { deps: Some(deps) }),
        Err(e) => Screen::Fatal(e),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn tooling_opens_no_database_and_reads_no_database_variable() {
        let asked = Rc::new(RefCell::new(Vec::<String>::new()));
        let a = asked.clone();
        let s = start(
            true,
            Box::new(move |k| {
                a.borrow_mut().push(k.to_owned());
                (k == "LANG").then(|| "pt_BR.UTF-8".into())
            }),
            || panic!("com ferramenta não procura a pasta de dados"),
            |_| true,
            None,
        );
        assert!(matches!(&s.screen, Screen::Chat(chat) if chat.deps.is_none()));
        assert!(s.db.is_none());
        assert_eq!(s.lang, Lang::Pt);
        let asked = asked.borrow();
        assert!(
            !asked
                .iter()
                .any(|k| ["IBID_DB", "HOME", "XDG_DATA_HOME"].contains(&k.as_str())),
            "{asked:?}"
        );
    }

    #[test]
    fn a_normal_start_opens_the_database_the_environment_names() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("notas de migração.db");
        let d = db.clone();
        let s = start(
            false,
            Box::new(move |k| (k == "IBID_DB").then(|| d.clone().into())),
            || None,
            |_| true,
            None,
        );
        assert!(matches!(&s.screen, Screen::Chat(chat) if chat.deps.is_some()));
        assert_eq!(s.db.as_deref(), Some(db.as_path()));
    }
}
