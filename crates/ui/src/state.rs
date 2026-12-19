use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, FixedOffset, Utc};
use ibid_core::card::Card;
use ibid_core::host::HostItem;
use ibid_core::ids::MessageId;
use ibid_core::mentions::{MentionSource, Offers};
use ibid_core::usecases::NameError;
use ibid_core::usecases::{PurgePreview, SidebarRow};
use rune::{AppHandle, TextEdit};

use crate::attach::{Attached, Refused};
use crate::compose::{AppBackend, DataDir, Env, OpenError, db_path, open};
use crate::compose_text::Trigger;
use crate::health::{HostHealth, ProviderHealth};
use crate::i18n::{Lang, lang_from_env};
use crate::worker::{Job, JobError, Seq, Worker};

pub enum Screen {
    /// O banco não abriu: tela inteira, sem barra lateral.
    Fatal(OpenError),
    /// Numa caixa: o chat (com o campo de escrever) é grande perto do erro.
    Chat(Box<Chat>),
}

/// O chat: as mensagens carregadas, a barra lateral e o que a pessoa abriu.
pub struct Chat {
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
    /// A hora de agora para "Hoje" e "Ontem": a da leitura, trocada pela do relógio de parede
    /// quando muda o dia.
    pub now: DateTime<Utc>,
    /// O relógio dos quadros no último `poll`: conta os segundos de "Organizando".
    pub clock: f64,
    /// O fuso da pessoa: horas e dias do fluxo.
    pub tz: FixedOffset,
    /// O fluxo está longe do fim: aparece "Ir para a última".
    pub far_from_bottom: bool,
    /// Chegou ao topo e pediu as mensagens anteriores; quem as busca é o trabalhador.
    pub loading_older: bool,
    /// O programa que organiza (`claude`…), quando se sabe: nomeia a falta de resposta.
    pub provider: Option<String>,
    /// Sem programa que organize: as notas ficam guardadas, "Na fila".
    pub queued: bool,
    /// As que o modelo está organizando, e quando (relógio dos quadros) começou.
    pub started: HashMap<MessageId, f64>,
    /// Quanto o modelo levou com as organizadas nesta sessão: o rodapé diz "· 4 s".
    pub took: HashMap<MessageId, Duration>,
    /// O campo de cada nota enviada e ainda não guardada, com o número do pedido e as imagens,
    /// na ordem: volta ao campo se não deu.
    pub sending: Vec<(Seq, TextEdit, Vec<Attached>)>,
    /// Onde terminam, no começo do campo, as notas que voltaram (bytes): a próxima que voltar
    /// vem depois delas e antes do que se escreveu.
    pub restored: usize,
    /// O campo de escrever: o texto, o cursor e as marcações escolhidas.
    pub field: TextEdit,
    /// A lista de `#` e `@` do `#` ou `@` que o cursor está escrevendo.
    pub popup: Option<PopupState>,
    /// O que a lista oferece: projetos, issues e PRs do cache e pessoas.
    pub source: MentionSource,
    /// O campo não conseguiu gravar; o texto continua nele.
    pub send_error: Option<SendError>,
    /// As imagens que vão com a nota, na ordem em que entraram.
    pub attached: Vec<Attached>,
    /// O número da última imagem pedida (colada, solta ou escolhida): a ordem e a chave dela.
    pub next_attached: u64,
    /// Quantas vezes se colou, soltou ou escolheu: as recusas de uma mesma vez se juntam.
    pub batch: u64,
    /// O último arquivo que não entrou, e por quê.
    pub refused: Option<Refused>,
    /// Um arquivo está sendo arrastado sobre a janela.
    pub dropping: bool,
    /// Arquivos ou imagens coladas ainda sendo lidos: Enviar espera.
    pub reading: usize,
    /// Desde quando (relógio dos quadros) há leitura: passados 20 s, dá para cancelar.
    pub reading_since: Option<f64>,
    /// As leituras canceladas: as de número até este, quando chegarem, não entram.
    pub dropped_reads: u64,
    /// O seletor de arquivos de "Anexar" está aberto.
    pub choosing: bool,
    /// As miniaturas das imagens das mensagens, pelo sha256; `None` enquanto o trabalhador lê,
    /// ou se não deu para desenhar.
    pub thumbs: HashMap<String, Option<rune::Pixels>>,
    /// Mensagens com imagem organizadas nesta sessão por um modelo que não lê imagens.
    pub images_not_read: HashSet<MessageId>,
    /// Os pedidos feitos de um cartão (responder, descartar, desfazer, refazer, apagar), pelo
    /// número: um por mensagem de cada vez, e o erro de cada um aparece sob o cartão dele.
    pub acting: HashMap<Seq, (MessageId, Job)>,
    /// O último pedido de cada cartão que não deu, qual era e por quê.
    pub card_errors: HashMap<MessageId, (Job, JobError)>,
    /// As respostas em texto dos cartões de pergunta, uma por mensagem: cada uma fica até a
    /// resposta dela ser guardada (ou a mensagem apagada), mesmo com o campo fechado (Esc).
    pub drafts: BTreeMap<MessageId, Answering>,
    /// O menu "mais" aberto, de qual mensagem.
    pub menu: Option<MessageId>,
    /// O diálogo de apagar para sempre, aberto.
    pub purge: Option<PurgeDialog>,
    /// Na janela estreita, a barra lateral aberta por cima do chat.
    pub drawer: bool,
    /// Muda a cada mudança no que o fluxo mostra: o fluxo só é montado de novo quando ela muda,
    /// não a cada tecla do campo.
    pub stream_rev: u64,
    /// Quem organiza: decide a faixa do topo e o "Na fila" das notas sem resposta.
    pub health: ProviderHealth,
    /// A leitura do GitHub: a linha de estado da barra lateral e a nota da lista de `#`.
    pub host: HostHealth,
    /// Uma leitura foi pedida e ainda não terminou: o pedido de 15 minutos espera e "Tentar" fica
    /// desligado.
    pub host_asked: bool,
    /// A altura da frase do rodapé do GitHub, medida na última vez que foi desenhada: passando
    /// de três linhas, a caixa rola e entra no Tab.
    pub host_detail_h: f32,
    /// A altura da nota do GitHub na lista de `#`: passando do teto, Page Up e Page Down a rolam.
    pub popup_note_h: f32,
    /// Itens que fecharam nas leituras desta sessão e as mensagens que talvez tenham vencido.
    pub stale: Vec<(HostItem, Vec<MessageId>)>,
    /// "Tentar agora" pedido e ainda sem resposta: o botão fica desligado.
    pub retrying: Option<Seq>,
    /// Quando "Tentar agora" terminou, se a rede continuou fora.
    pub retried_at: Option<DateTime<Utc>>,
    /// A hora do relógio de parede, trocada a cada minuto: "lidos há 2 min".
    pub wall: DateTime<Utc>,
    /// A pessoa fechou a janela com notas ainda sendo guardadas: ela fecha quando acabarem.
    pub closing: bool,
    /// O chat já foi lido do banco: antes disso não há tela de primeiro uso.
    pub loaded: bool,
    /// O pedido da leitura do chat ainda sem resposta (o pedido de 60 s pede de novo até ler).
    pub reloading: Option<Seq>,
    /// A primeira leitura do chat falhou.
    pub load_failed: bool,
    /// A última falha de quem organiza já dita na linha de erro.
    pub organizer_error: Option<JobError>,
}

/// A resposta em texto de uma pergunta.
#[derive(Debug, Clone)]
pub struct Answering {
    pub field: TextEdit,
    /// O campo está à mostra, no lugar das opções.
    pub open: bool,
}

/// O diálogo de apagar uma mensagem para sempre (board 07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgeDialog {
    pub id: MessageId,
    /// O que sai junto e o que volta a valer; `None` enquanto o trabalhador lê.
    pub preview: Option<PurgePreview>,
    /// O último pedido (ler ou apagar) não deu, qual era e por quê; a mensagem continua.
    pub error: Option<(Job, JobError)>,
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
    /// Guardada, mas a leitura dela falhou: o fluxo ainda não mostra a nota.
    NotShown,
    /// "Criar o projeto" não criou.
    Project(NameError),
    /// "Criar a pessoa" não criou.
    Person(NameError),
    /// Outro trabalho não foi feito: o banco de notas não respondeu.
    Store,
    /// Um erro do próprio ibid interrompeu o trabalho.
    Internal,
}

impl Default for Chat {
    fn default() -> Self {
        Self {
            cards: Vec::new(),
            more_above: false,
            inbox_open: 0,
            projects: Vec::new(),
            expanded: HashSet::new(),
            full_text: HashSet::new(),
            all_items: HashSet::new(),
            now: DateTime::UNIX_EPOCH,
            clock: 0.0,
            tz: FixedOffset::east_opt(0).expect("UTC"),
            far_from_bottom: false,
            loading_older: false,
            provider: None,
            queued: false,
            started: HashMap::new(),
            took: HashMap::new(),
            sending: Vec::new(),
            restored: 0,
            // Board 02: o campo já está em foco quando o chat abre.
            field: {
                let mut f = TextEdit::new("").rich();
                f.focused = true;
                f
            },
            popup: None,
            source: MentionSource::default(),
            send_error: None,
            attached: Vec::new(),
            next_attached: 0,
            batch: 0,
            refused: None,
            dropping: false,
            reading: 0,
            reading_since: None,
            dropped_reads: 0,
            choosing: false,
            thumbs: HashMap::new(),
            images_not_read: HashSet::new(),
            acting: HashMap::new(),
            card_errors: HashMap::new(),
            drafts: BTreeMap::new(),
            menu: None,
            purge: None,
            drawer: false,
            stream_rev: 0,
            health: ProviderHealth::Ready,
            host: HostHealth::NotYet,
            host_asked: false,
            host_detail_h: 0.0,
            popup_note_h: 0.0,
            stale: Vec::new(),
            retrying: None,
            retried_at: None,
            wall: DateTime::UNIX_EPOCH,
            closing: false,
            loaded: false,
            reloading: None,
            load_failed: false,
            organizer_error: None,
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
    /// Quem guarda e organiza, fora da thread da janela; `None` sem banco (cenas e testes de tela).
    pub worker: Option<Worker>,
    /// Quando (relógio dos quadros) pedir de novo as que ficaram sem resposta do modelo.
    pub retry_at: Option<f64>,
    /// Quando (relógio dos quadros) ler o GitHub de novo; o primeiro quadro lê.
    pub host_at: Option<f64>,
    /// A hora do relógio de parede, para "Hoje" e "Ontem" depois de suspender; `None` nas
    /// ferramentas e testes de tela, que ficam no dia do chat.
    pub now: Option<Box<dyn Fn() -> DateTime<Utc>>>,
}

/// Depois de tantos segundos, "Organizando" vira "Ainda organizando".
pub const STILL_AFTER: f64 = 10.0;

/// O estado do começo. Com uma opção de ferramenta do Rune (`--snap`, `--scene`, `--tree`…) não
/// abre banco nenhum nem começa o trabalhador: as cenas montam a tela que querem.
pub fn start(
    tooling: bool,
    env: Box<Env>,
    data_dir: DataDir,
    open_folder: fn(&Path) -> bool,
    handle: Option<AppHandle<State>>,
) -> State {
    let lang = lang_from_env(|k| env(k).and_then(|v| v.into_string().ok()));
    let mut s = State {
        screen: Screen::Chat(Box::default()),
        lang,
        db: None,
        open_folder,
        folder_failed: false,
        env,
        data_dir,
        handle,
        worker: None,
        retry_at: None,
        host_at: None,
        now: (!tooling).then(|| Box::new(Utc::now) as Box<dyn Fn() -> DateTime<Utc>>),
    };
    if !tooling {
        open_chat(&mut s);
    }
    s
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

/// Abre o banco `s.db` (ou o que `db_path` indicar, guardando-o em `s.db`) e mostra o chat ou o
/// erro. Com a janela, começa o trabalhador e pede a ele o chat; sem as threads dele, a tela de
/// erro. A única leitura do banco na thread da janela: abrir o arquivo.
pub fn open_chat(s: &mut State) {
    let path = match &s.db {
        Some(p) => Ok(p.clone()),
        None => db_path(&*s.env, s.data_dir),
    };
    let opened = path.and_then(|p| {
        let opened = open(&p);
        s.db = Some(p);
        opened
    });
    match opened {
        Ok(deps) => {
            s.screen = Screen::Chat(Box::default());
            if let Some(h) = &s.handle {
                match Worker::spawn(
                    AppBackend::new(deps, &*s.env),
                    crate::events::report_to(h.clone()),
                ) {
                    Ok(worker) => {
                        let reloading = worker.send(Job::Reload).ok();
                        if let Screen::Chat(c) = &mut s.screen {
                            c.reloading = reloading;
                        }
                        s.worker = Some(worker);
                    }
                    Err(e) => {
                        s.screen = Screen::Fatal(OpenError::Other {
                            path: s.db.clone().unwrap_or_default(),
                            detail: e.to_string(),
                        })
                    }
                }
            }
        }
        Err(e) => s.screen = Screen::Fatal(e),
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
        assert!(matches!(&s.screen, Screen::Chat(_)));
        assert!(s.worker.is_none(), "nem trabalhador");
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
        assert!(matches!(&s.screen, Screen::Chat(_)));
        assert_eq!(s.db.as_deref(), Some(db.as_path()));
        assert!(db.exists(), "o banco foi aberto e criado");
    }
}
