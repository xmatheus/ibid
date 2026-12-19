use std::collections::HashSet;
use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset, Utc};
use ibid_core::card::Card;
use ibid_core::ids::MessageId;
use ibid_core::mentions::{MentionSource, Offers};
use ibid_core::usecases::NameError;
use ibid_core::usecases::SidebarRow;
use rune::{AppHandle, TextEdit};

use crate::compose::{DataDir, Deps, Env, OpenError, db_path, open};
use crate::compose_text::Trigger;
use crate::i18n::{Lang, lang_from_env};

pub enum Screen {
    /// O banco não abriu: tela inteira, sem barra lateral.
    Fatal(OpenError),
    /// Numa caixa: o chat (com o campo de escrever) é grande perto do erro.
    Chat(Box<Chat>),
}

/// O chat: as mensagens carregadas, a barra lateral e o que a pessoa abriu.
pub struct Chat {
    /// O banco aberto; `None` em telas montadas sem banco (testes e cenas).
    pub deps: Option<Deps>,
    /// Do mais antigo para o mais novo.
    pub cards: Vec<Card>,
    /// Há mensagens mais antigas que `cards[0]` no banco.
    pub more_above: bool,
    /// Tarefas e perguntas abertas em "Notas sem projeto".
    pub inbox_open: usize,
    pub projects: Vec<SidebarRow>,
    /// Cartões antigos abertos com um clique na linha compacta.
    pub expanded: HashSet<MessageId>,
    /// Mensagens longas mostradas inteiras ("Mostrar tudo").
    pub full_text: HashSet<MessageId>,
    /// Cartões com todos os itens à mostra ("Mostrar mais").
    pub all_items: HashSet<MessageId>,
    /// Quando o chat foi carregado: decide "Hoje" e "Ontem".
    pub now: DateTime<Utc>,
    /// O fuso da pessoa: horas e dias do fluxo.
    pub tz: FixedOffset,
    /// O fluxo está longe do fim: aparece "Ir para a última".
    pub far_from_bottom: bool,
    /// Chegou ao topo e pediu as mensagens anteriores; quem as busca é o trabalhador (etapa 6).
    pub loading_older: bool,
    /// O programa que organiza (`claude`…), quando se sabe: nomeia a falta de resposta.
    pub provider: Option<String>,
    /// O campo de escrever: o texto, o cursor e as marcações escolhidas.
    pub field: TextEdit,
    /// A lista de `#` e `@` do `#` ou `@` que o cursor está escrevendo.
    pub popup: Option<PopupState>,
    /// O que a lista oferece: projetos, issues e PRs do cache e pessoas.
    pub source: MentionSource,
    /// O campo não conseguiu gravar; o texto continua nele.
    pub send_error: Option<SendError>,
    /// Muda a cada mudança no que o fluxo mostra: o fluxo só é montado de novo quando ela muda,
    /// não a cada tecla do campo.
    pub stream_rev: u64,
}

/// A lista aberta: para qual `#` ou `@`, o que ela oferece e qual opção está escolhida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopupState {
    pub at: Trigger,
    pub offers: Offers,
    pub selected: usize,
    /// A consulta em que Escape a fechou: fica fechada até a consulta mudar.
    pub closed_at: Option<String>,
}

/// O que o campo não conseguiu gravar, e por quê. O texto para a pessoa fica em `i18n`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendError {
    /// A nota não foi guardada.
    Note,
    /// Guardada, mas a releitura falhou: o fluxo ainda não mostra a nota.
    Reload,
    /// "Criar o projeto" não criou.
    Project(NameError),
    /// "Criar a pessoa" não criou.
    Person(NameError),
}

impl Default for Chat {
    fn default() -> Self {
        Self {
            deps: None,
            cards: Vec::new(),
            more_above: false,
            inbox_open: 0,
            projects: Vec::new(),
            expanded: HashSet::new(),
            full_text: HashSet::new(),
            all_items: HashSet::new(),
            now: DateTime::UNIX_EPOCH,
            tz: FixedOffset::east_opt(0).expect("UTC"),
            far_from_bottom: false,
            loading_older: false,
            provider: None,
            // Board 02: o campo já está em foco quando o chat abre.
            field: {
                let mut f = TextEdit::new("").rich();
                f.focused = true;
                f
            },
            popup: None,
            source: MentionSource::default(),
            send_error: None,
            stream_rev: 0,
        }
    }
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
        Screen::Chat(Box::default())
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
        Ok(deps) => Screen::Chat(Box::new(Chat {
            deps: Some(deps),
            ..Chat::default()
        })),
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
