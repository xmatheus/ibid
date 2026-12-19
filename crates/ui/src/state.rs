use std::path::{Path, PathBuf};

use rune::AppHandle;

use crate::compose::{Deps, OpenError, db_path, open};
use crate::i18n::Lang;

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
    /// Abre uma pasta no gerenciador de arquivos; os testes trocam por um que só anota.
    pub open_folder: fn(&Path),
    pub handle: Option<AppHandle<State>>,
}

/// O gerenciador de arquivos do sistema, sem esperar por ele.
pub fn system_open_folder(dir: &Path) {
    // Sem gerenciador de arquivos não há o que fazer: o caminho já está na tela.
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}

/// Abre o banco `db` (ou o que `db_path` indicar, guardando-o em `db`) e diz que tela mostrar.
pub fn open_screen(db: &mut Option<PathBuf>) -> Screen {
    let path = match db {
        Some(p) => Ok(p.clone()),
        None => db_path(|k| std::env::var_os(k)),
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
