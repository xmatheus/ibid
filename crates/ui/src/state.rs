use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, FixedOffset, Utc};
use ibid_core::card::Card;
use ibid_core::host::HostItem;
use ibid_core::ids::{EntityId, MessageId};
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

/// A primeira abertura, sem programa escolhido: o que ficou decidido (o cartão acima do chat
/// vazio diz).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FirstRun {
    /// O Claude Code estava instalado: ficou escolhido, com este modelo.
    Chosen { provider: String, model: String },
    /// Nenhum programa que o ibid usa foi achado.
    NoneInstalled,
}

pub enum Screen {
    /// O banco não abriu: tela inteira, sem barra lateral.
    Fatal(OpenError),
    /// O chat (`State::chat`).
    Chat,
    /// A página de um projeto, ou a de "Notas sem projeto".
    Project(Box<crate::screens::project::ProjectScreen>),
    /// Os ajustes: modelo, orientações, GitHub e dados.
    Settings(Box<crate::screens::settings::SettingsScreen>),
}

/// As orientações que a pessoa escreve: o texto vale mais que a tela (sair dos ajustes com uma
/// mudança não a perde); não passa de fechar a janela.
#[derive(Default)]
pub struct Guidance {
    pub field: TextEdit,
    /// O texto guardado; `None`: as do ibid (`DEFAULT_GUIDANCE`).
    pub saved: Option<String>,
    pub status: GuidanceStatus,
    /// O texto guardado já chegou do banco: antes disso, o campo vazio não é o que está guardado.
    pub loaded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GuidanceStatus {
    /// Igual ao guardado.
    #[default]
    Same,
    /// Mudou; ainda não guardado.
    Changed,
    /// O pedido de guardar ainda sem resposta, com o texto enviado.
    Saving(Seq, String),
    /// Acabou de ser guardado.
    SavedNow,
    /// O banco não guardou; o texto continua no campo.
    NotSaved,
}

impl Screen {
    /// Uma tela com barra lateral e campo de escrever: o chat continua valendo nela (notas sendo
    /// guardadas, relógios, faixa, anexos). Só a tela de erro do banco é inerte.
    pub fn live(&self) -> bool {
        !matches!(self, Screen::Fatal(_))
    }
}

/// O chat: vale a sessão inteira, qualquer que seja a tela.
#[derive(Default)]
pub struct Chat {
    pub shell: Shell,
    pub stream: Stream,
    pub composer: Composer,
}

/// O que toda tela mostra: barra lateral, faixa, relógios, fechar.
pub struct Shell {
    /// Tarefas e perguntas abertas em "Notas sem projeto".
    pub inbox_open: usize,
    pub projects: Vec<SidebarRow>,
    /// A hora de agora para "Hoje" e "Ontem": a da leitura, trocada pela do relógio de parede
    /// quando muda o dia.
    pub now: DateTime<Utc>,
    /// O relógio dos quadros no último `poll`: conta os segundos de "Organizando".
    pub clock: f64,
    /// O fuso da pessoa: horas e dias do fluxo.
    pub tz: FixedOffset,
    /// O programa que organiza (`claude`…), quando se sabe: nomeia a falta de resposta.
    pub provider: Option<String>,
    /// Sem programa que organize: as notas ficam guardadas, "Na fila".
    pub queued: bool,
    /// Na janela estreita, a barra lateral aberta por cima do chat.
    pub drawer: bool,
    /// Quem organiza: decide a faixa do topo e o "Na fila" das notas sem resposta.
    pub health: ProviderHealth,
    /// A leitura do GitHub: a linha de estado da barra lateral e a nota da lista de `#`.
    pub host: HostHealth,
    /// Uma leitura foi pedida e ainda não terminou: o pedido de 15 minutos espera e "Tentar" fica
    /// desligado.
    pub host_asked: bool,
    /// Quando chegou a última leitura do GitHub que não deu (relógio de parede): «não respondeu
    /// às 14h20» nos ajustes.
    pub host_failed_at: Option<DateTime<Utc>>,
    /// A altura da frase do rodapé do GitHub, medida na última vez que foi desenhada: passando
    /// de três linhas, a caixa rola e entra no Tab.
    pub host_detail_h: f32,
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

/// As mensagens e o que a pessoa abriu nelas.
#[derive(Default)]
pub struct Stream {
    /// Do mais antigo para o mais novo.
    pub cards: Vec<Card>,
    /// Há mensagens mais antigas que `cards[0]` no banco.
    pub more_above: bool,
    /// Cartões antigos abertos com um clique na linha compacta.
    pub expanded: HashSet<MessageId>,
    /// Mensagens longas mostradas inteiras ("Mostrar tudo").
    pub full_text: HashSet<MessageId>,
    /// Cartões com todos os itens à mostra ("Mostrar mais").
    pub all_items: HashSet<MessageId>,
    /// O cartão mais novo, que abre sozinho, fechado pela pessoa (Enter na mensagem).
    pub collapsed: HashSet<MessageId>,
    /// A mensagem com o foco (ela ou um controle dela): só os controles dela entram no Tab.
    pub focused: Option<MessageId>,
    /// A mensagem que tem o foco ela mesma (não um controle dela): Enter abre ou fecha o cartão.
    pub on_message: Option<MessageId>,
    /// O fluxo está longe do fim: aparece "Ir para a última".
    pub far_from_bottom: bool,
    /// Chegou ao topo e pediu as mensagens anteriores; quem as busca é o trabalhador.
    pub loading_older: bool,
    /// As que o modelo está organizando, e quando (relógio dos quadros) começou.
    pub started: HashMap<MessageId, f64>,
    /// As que a pessoa mandou cancelar e cujo fim o trabalhador ainda não contou.
    pub cancelling: HashSet<MessageId>,
    /// Quanto o modelo levou com as organizadas nesta sessão: o rodapé diz "· 4 s".
    pub took: HashMap<MessageId, Duration>,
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
    /// Muda a cada mudança no que o fluxo mostra: o fluxo só é montado de novo quando ela muda,
    /// não a cada tecla do campo.
    pub stream_rev: u64,
    /// «Ver no chat» de uma nota mais antiga que as carregadas: as anteriores são pedidas até
    /// ela chegar, e então ela recebe o foco.
    pub seeking: Option<MessageId>,
}

/// O campo de escrever e tudo o que espera para ser enviado.
pub struct Composer {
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
    /// A altura da nota do GitHub na lista de `#`: passando do teto, Page Up e Page Down a rolam.
    pub popup_note_h: f32,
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

impl Default for Shell {
    fn default() -> Self {
        Self {
            inbox_open: 0,
            projects: Vec::new(),
            now: DateTime::UNIX_EPOCH,
            clock: 0.0,
            tz: FixedOffset::east_opt(0).expect("UTC"),
            provider: None,
            queued: false,
            drawer: false,
            health: ProviderHealth::Ready,
            host: HostHealth::NotYet,
            host_asked: false,
            host_failed_at: None,
            host_detail_h: 0.0,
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

impl Default for Composer {
    fn default() -> Self {
        Self {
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
            popup_note_h: 0.0,
        }
    }
}

pub struct State {
    pub screen: Screen,
    pub chat: Chat,
    pub lang: Lang,
    /// O arquivo do banco, quando se sabe qual é: "Tentar de novo" reabre este, "Abrir a pasta"
    /// abre a pasta dele.
    pub db: Option<PathBuf>,
    /// Abre uma pasta no gerenciador de arquivos e diz se conseguiu começar; os testes trocam
    /// por um que só anota.
    pub open_folder: fn(&Path) -> bool,
    /// Abre um endereço no navegador (`xdg-open`) e diz se conseguiu começar; os testes e as
    /// cenas trocam por um que só anota.
    pub open_url: fn(&str) -> bool,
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
    /// Os pedidos de página ainda sem resposta: a falha de um deles nunca vira erro no campo.
    pub page_asks: std::collections::BTreeSet<crate::worker::Seq>,
    /// Quando (relógio dos quadros) ler o GitHub de novo; o primeiro quadro lê.
    pub host_at: Option<f64>,
    /// A hora do relógio de parede, para "Hoje" e "Ontem" depois de suspender; `None` nas
    /// ferramentas e testes de tela, que ficam no dia do chat.
    pub now: Option<Box<dyn Fn() -> DateTime<Utc>>>,
    /// Os ajustes lidos e o que a pessoa faz com eles, valendo em qualquer tela.
    pub settings: crate::screens::settings::Settings,
    /// Põe um texto (do bloco de chave dada) na área de transferência. Diz na hora se ela
    /// aceitou, ou `None` se a resposta chega depois (`clip::done`); os testes e as cenas trocam
    /// por um que só anota.
    pub copy: fn(&mut rune::Tx, &str, &str) -> Option<bool>,
    /// O bloco de comando copiado agora.
    pub copied: Option<crate::clip::Copied>,
    /// A busca (`Ctrl K`) aberta por cima da tela.
    pub palette: Option<crate::screens::palette::Palette>,
    /// O que foi aberto pela busca nesta sessão, o mais novo primeiro, no máximo 5.
    pub recent: Vec<Recent>,
    /// As buscas pedidas ainda sem resposta: a falha de uma delas nunca vira erro no campo.
    pub finds: std::collections::BTreeSet<Seq>,
    /// A lista de projetos aberta sobre um item («escolher projeto» / «Mover»).
    pub picker: Option<crate::screens::picker::Picker>,
    /// Os 8 s depois de mover um item: o «Desfazer» no lugar do link.
    pub moved: Option<crate::screens::picker::Moved>,
    /// «Novo projeto» ou «Ligar repositórios», aberto por cima da tela.
    pub new_project: Option<crate::screens::new_project::NewProject>,
    /// Os pedidos do diálogo ainda sem resposta (mesmo com ele fechado): a resposta de um deles
    /// nunca vira erro no campo.
    pub new_project_asks: std::collections::BTreeSet<Seq>,
    /// O painel do item aberto ao lado da tela (ou por cima, na janela estreita).
    pub panel: Option<crate::screens::item::ItemPanel>,
}

/// Algo aberto pela busca: volta na seção «Recentes».
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recent {
    Project(EntityId, String),
    Person(EntityId, String),
    /// O item como a busca o achou: o texto, o tipo, os projetos e a mensagem dele.
    Item(Box<ibid_core::card::CardLine>),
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
    open_url: fn(&str) -> bool,
    handle: Option<AppHandle<State>>,
) -> State {
    let lang = lang_from_env(|k| env(k).and_then(|v| v.into_string().ok()));
    let mut s = State {
        screen: Screen::Chat,
        chat: Chat::default(),
        lang,
        db: None,
        open_folder,
        open_url,
        folder_failed: false,
        env,
        data_dir,
        handle,
        worker: None,
        retry_at: None,
        page_asks: Default::default(),
        host_at: None,
        now: (!tooling).then(|| Box::new(Utc::now) as Box<dyn Fn() -> DateTime<Utc>>),
        settings: Default::default(),
        // Nas ferramentas (fotos, cenas), nada vai para a área de transferência.
        copy: if tooling {
            |_, _, _| None
        } else {
            crate::clip::system
        },
        copied: None,
        palette: None,
        recent: Vec::new(),
        finds: Default::default(),
        picker: None,
        moved: None,
        new_project: None,
        new_project_asks: Default::default(),
        panel: None,
    };
    if !tooling {
        open_chat(&mut s);
    }
    s
}

/// O gerenciador de arquivos do sistema; uma thread espera por ele para não deixar zumbi.
pub fn system_open_folder(dir: &Path) -> bool {
    xdg_open(dir.as_os_str())
}

/// O navegador do sistema, com o endereço de uma página do GitHub (abrir não escreve nada lá).
pub fn system_open_url(url: &str) -> bool {
    xdg_open(std::ffi::OsStr::new(url))
}

fn xdg_open(arg: &std::ffi::OsStr) -> bool {
    match std::process::Command::new("xdg-open").arg(arg).spawn() {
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
            s.screen = Screen::Chat;
            s.chat = Chat::default();
            if let Some(h) = &s.handle {
                match Worker::spawn(
                    AppBackend::new(deps, &*s.env),
                    crate::events::report_to(h.clone()),
                ) {
                    Ok(worker) => {
                        s.chat.shell.reloading = worker.send(Job::Reload).ok();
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
            |_| true,
            None,
        );
        assert!(matches!(&s.screen, Screen::Chat));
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
            |_| true,
            None,
        );
        assert!(matches!(&s.screen, Screen::Chat));
        assert_eq!(s.db.as_deref(), Some(db.as_path()));
        assert!(db.exists(), "o banco foi aberto e criado");
    }
}
