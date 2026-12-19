//! O trabalhador: a nota é guardada na hora e organizada em segundo plano, fora da thread da
//! janela. Duas threads: uma faz, na ordem em que chegam, os trabalhos curtos (guardar, criar,
//! ler); a outra procura o modelo e organiza, uma mensagem por vez, e é a única que o chama.
//! Assim uma nota enviada enquanto o modelo pensa (ou enquanto ele é procurado) é guardada na
//! hora, e as organizações saem em ordem. Uma terceira thread lê o GitHub (só lê), quando a
//! janela pede: um `gh` lento não atrasa guardar nem organizar. Uma quarta busca o que a
//! paleta (`Ctrl K`) pede, só a consulta mais nova: digitar não espera busca nenhuma.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(test)]
use std::sync::mpsc::Receiver;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ibid_core::card::Card;
use ibid_core::host::{HostItem, RepoRef};
use ibid_core::ids::{ClaimId, EntityId, MessageId, QuestionId};
use ibid_core::item_page::{ItemAction, ItemPage};
use ibid_core::mentions::{MentionSource, Offer};
use ibid_core::palette::{Found, PaletteQuery};
use ibid_core::ports::{Cancel, Clock, CodeHost, HostError, Repos, Store, StoreError, Structurer};
use ibid_core::project_page::ProjectPage;
use ibid_core::usecases::{
    ImportError, ItemError, MoveError, NameError, PurgePreview, RepoRow, SidebarRow, UndoError,
};
use ibid_providers::Installed;

use crate::attach::Pending;
use crate::health::{HostHealth, ProviderHealth};
use crate::screens::settings::SettingsData;
use crate::state::{Chat, FirstRun};

mod detect;
mod host;
mod organizer;
mod pages;
mod quick;
pub(crate) mod search;
use host::reader;
use organizer::organizer;
use quick::Quick;

/// O que a janela pede.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    /// Guarda a nota com as imagens do campo.
    Send {
        text: String,
        images: Vec<Pending>,
    },
    /// "Tentar de novo": volta a mensagem para a fila e organiza.
    Retry(MessageId),
    Answer(QuestionId, String),
    Dismiss(QuestionId),
    Undo(MessageId),
    Redo(MessageId),
    Purge(MessageId),
    /// O que apagar a mensagem leva junto e o que volta a valer: o texto do diálogo.
    Preview(MessageId),
    CreateProject(String),
    CreatePerson(String),
    /// As mensagens anteriores a esta.
    LoadOlder(MessageId),
    /// As miniaturas das imagens guardadas com estes sha256.
    Thumbs(Vec<String>),
    /// O que a lista de `#` e `@` oferece, com os projetos já marcados no campo.
    LoadSource(Vec<String>),
    /// Procura o modelo, se ainda não achou, e tenta de novo as que ficaram sem resposta dele
    /// (indisponível ou demorou demais), no máximo `MAX_RETRIES` vezes cada uma por sessão. Roda
    /// ao começar; a janela pede a cada 60 s. Feito pela thread de organizar.
    RetryStalled,
    /// O chat inteiro: mensagens, barra lateral e lista de `#` e `@`. Procura o modelo de novo,
    /// se ainda não achou.
    Reload,
    /// "Tentar agora" da faixa sem rede: as que ficaram sem resposta do modelo voltam todas para
    /// a fila, mesmo as que já foram tentadas `MAX_RETRIES` vezes. `Done` quando a volta acaba.
    RetryNow,
    /// Lê issues e PRs dos repositórios ligados (só leitura), na thread de ler. Só a janela pede:
    /// ao abrir, a cada 15 minutos e no "Tentar" da linha de estado.
    ReadHost,
    /// A página deste projeto (`Event::Project`).
    Project(EntityId),
    /// A página de "Notas sem projeto"; sem página se o projeto reservado ainda não existe.
    Inbox,
    /// O que os ajustes mostram (`Event::Settings`).
    Settings,
    /// Procura os programas de modelo instalados (`Event::Installed`), numa tarefa à parte: um
    /// `--version` demorado não atrasa guardar uma nota.
    Detect,
    /// Guarda o programa de modelo; quem organiza troca antes da próxima nota.
    SaveProvider(String),
    /// Guarda o modelo; quem organiza troca antes da próxima nota.
    SaveModel(String),
    /// Guarda as orientações; `None` volta às do ibid.
    SaveGuidance(Option<String>),
    /// «Cancelar»: corta a chamada ao modelo se é esta a nota sendo organizada. Feito pela
    /// própria alça (`Worker::send`), sem esperar na fila.
    Cancel(MessageId),
    /// A primeira abertura: sem programa guardado, escolhe o Claude Code se estiver instalado
    /// (`Event::FirstRun`); com um guardado, nada.
    FirstRun,
    /// A busca da paleta (`Event::Found`), na thread de buscar: das que chegam durante uma
    /// busca, só a mais nova roda.
    Find(PaletteQuery),
    /// Move o item `claim` de `from` para `to` (`Event::Moved`); com `MoveTo::New`, cria o
    /// projeto antes. Um item que mudou desde que a lista abriu não é movido.
    Move {
        claim: ClaimId,
        from: EntityId,
        to: MoveTo,
    },
    /// «Desfazer» depois de mover: retrata a cópia movida, e o item volta a valer onde estava.
    UndoItem(ClaimId),
    /// Os repositórios que a conta lê, para «Novo projeto» ou para ligar a este projeto
    /// (`Event::Repos`), na thread de ler. Só quando a pessoa pede.
    Repos(Option<EntityId>),
    /// Um projeto por repositório, na ordem marcada, cada um lido (`Event::Imported`), na thread
    /// de ler.
    Import(Vec<RepoRef>),
    /// Liga os repositórios `repos` ao projeto e o lê, e desliga dele os `unlink` (uma linha no
    /// banco do ibid, nada no GitHub) (`Event::Linked`), na thread de ler.
    Link {
        project: EntityId,
        repos: Vec<RepoRef>,
        unlink: Vec<RepoRef>,
    },
    /// O painel do item (`Event::Item`).
    Item(ClaimId),
    /// Uma ação do painel do item, pelo caso de uso dela («Mover» vai pela lista de projetos).
    ItemAct(ClaimId, ItemAction),
}

/// Para onde «Mover» leva o item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveTo {
    Project(EntityId),
    /// "Notas sem projeto": o trabalhador acha o projeto reservado (a janela não sabe o id dele).
    Inbox,
    /// «Criar o projeto»: a pessoa cria o projeto com este nome, e o item vai para ele.
    New(String),
}

impl Job {
    /// Só lê o banco (ou só acorda quem organiza): ao fechar, não é feito.
    fn reads(&self) -> bool {
        matches!(
            self,
            Job::Reload
                | Job::LoadOlder(_)
                | Job::LoadSource(_)
                | Job::Thumbs(_)
                | Job::Preview(_)
                | Job::RetryStalled
                | Job::RetryNow
                | Job::ReadHost
                | Job::Project(_)
                | Job::Inbox
                | Job::Settings
                | Job::Detect
                | Job::FirstRun
                | Job::Find(_)
                | Job::Repos(_)
                | Job::Item(_)
        )
    }

    /// Pedido pela janela sozinha, não pela pessoa: terminar bem não tira a linha de erro.
    fn background(&self) -> bool {
        matches!(
            self,
            Job::LoadSource(_)
                | Job::RetryStalled
                | Job::RetryNow
                | Job::Reload
                | Job::LoadOlder(_)
                | Job::Thumbs(_)
                | Job::Project(_)
                | Job::Inbox
                | Job::Settings
                | Job::Detect
                | Job::FirstRun
                | Job::Item(_)
                // Os ajustes guardados respondem com `Saved`.
                | Job::SaveProvider(_)
                | Job::SaveModel(_)
                | Job::SaveGuidance(_)
        )
    }
}

/// Qual ajuste foi guardado, ou não.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Provider,
    Model,
    Guidance,
}

/// O número que a janela recebe ao pedir um trabalho; as respostas dizem a qual pedido respondem.
pub type Seq = u64;

/// O trabalhador já parou (o app está fechando): o pedido não foi feito.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone;

/// O que o trabalhador conta à janela.
pub enum Event {
    Loaded(Box<Chat>),
    /// Quem organiza: o programa (`claude`…) ou nenhum, e então as notas ficam "Na fila".
    Model(Option<String>),
    /// A nota do pedido foi guardada; vem antes de qualquer chamada ao modelo.
    Captured(Seq, Card),
    /// O modelo começou a organizar esta mensagem.
    Started(MessageId),
    /// A mensagem tem imagens e o modelo que a organizou não lê imagens: vem antes do `Finished`.
    ImagesNotRead(MessageId),
    /// A miniatura da imagem guardada com este sha256; `None` se não deu para desenhar.
    Thumb(String, Option<rune::Pixels>),
    /// Terminou (organizada ou não), e quanto levou.
    Finished(Card, Duration),
    /// A mensagem mudou por outro motivo (tentar de novo, resposta, desfazer).
    Changed(Card),
    Removed(MessageId),
    /// A prévia de apagar esta mensagem.
    Preview(MessageId, PurgePreview),
    Older(Vec<Card>),
    /// As abertas de "Notas sem projeto" e os projetos.
    Sidebar(usize, Vec<SidebarRow>),
    Source(MentionSource),
    /// O projeto ou a pessoa de "Criar" existe agora.
    Created(Offer),
    /// Um pedido da pessoa terminou bem (os de fundo, `Job::background`, não contam).
    Done(Seq),
    /// O pedido não deu; `None` quando não veio de um pedido (quem organiza parou).
    Failed(Option<Seq>, JobError),
    /// Como está quem organiza; contado quando muda.
    Provider(ProviderHealth),
    /// Como está a leitura do GitHub: `Reading` ao começar, e um dos outros ao terminar cada
    /// pedido `ReadHost`.
    Host(HostHealth),
    /// Itens que fecharam nesta leitura e as mensagens com itens vigentes que os citam e que
    /// talvez tenham vencido.
    Stale(Vec<(HostItem, Vec<MessageId>)>),
    /// A página do pedido; `None` se o projeto não existe (ou ainda não há "Notas sem projeto").
    Project(Seq, Option<Box<ProjectPage>>),
    /// O que os ajustes mostram, do pedido `Job::Settings`.
    Settings(Seq, Box<SettingsData>),
    /// Os programas de modelo: sempre os três, na ordem de `installed_in`.
    Installed(Vec<Installed>),
    /// O ajuste do pedido foi guardado.
    Saved(Seq, Setting),
    /// O que a primeira abertura decidiu.
    FirstRun(FirstRun),
    /// A primeira abertura não decidiu nada: um programa já estava guardado, ou o banco não
    /// respondeu ou não guardou.
    FirstRunSkipped,
    /// O que a busca do pedido achou.
    Found(Seq, Box<Found>),
    /// O item `was` foi movido; `now` é a cópia no projeto novo (o que «Desfazer» retrata).
    Moved {
        seq: Seq,
        was: ClaimId,
        now: ClaimId,
    },
    /// A lista de repositórios do pedido; sem `gh`, também a resposta de `Import` e `Link`.
    Repos(Seq, Result<Vec<RepoRow>, ReposError>),
    /// Os projetos criados (id e nome, na ordem marcada) e os repositórios que não viraram
    /// projeto, e por quê.
    Imported {
        seq: Seq,
        made: Vec<(EntityId, String)>,
        not_made: Vec<(RepoRef, ImportError)>,
    },
    /// Os repositórios que não foram ligados, e por quê (vazio: todos).
    Linked {
        seq: Seq,
        not_linked: Vec<(RepoRef, ImportError)>,
        /// O que a leitura do projeto leu; `failed`: ligados, mas não lidos (a ligação fica).
        read: crate::health::ProjectRead,
    },
    /// O painel do item do pedido; `None` se o item não existe mais (a nota foi apagada).
    Item(Seq, Option<Box<ItemPage>>),
}

/// Por que a lista de repositórios não veio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReposError {
    /// Sem o programa `gh`.
    NoGh,
    Host(HostError),
    Store,
}

/// Por que um trabalho não deu. O texto para a pessoa fica em `i18n`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobError {
    /// A nota não foi guardada (também se o trabalho quebrou antes): o texto volta ao campo.
    Note,
    /// Guardada, mas a leitura dela falhou.
    NotShown,
    Project(NameError),
    Person(NameError),
    /// As mensagens anteriores não vieram.
    Older,
    Undo(UndoError),
    Store(StoreError),
    /// Um erro do próprio ibid no meio do trabalho; o trabalhador segue.
    Panicked,
    /// O ajuste não foi guardado: o banco não respondeu, ou o programa (ou o modelo) não serve.
    Setting(Setting),
    /// O item não foi movido.
    Move(MoveError),
    /// «Desfazer» de um item (ou outra ação do painel do item) não foi feita.
    Item(ItemError),
}

/// Quantas mensagens recentes `RetryStalled` olha.
// shortcut: a Store não sabe listar por estado; olha só as últimas 200. Com uma consulta por
// estado na porta, olharia todas.
const RETRY_SCAN: usize = 200;

/// O que os trabalhos usam: `SqliteStore` e o modelo configurado no app, `MemStore` e um modelo
/// de mentira nos testes.
pub trait Backend: Send + Sync + 'static {
    type Store: Store + Repos;
    type Model: Structurer;
    type Clock: Clock;
    type Host: CodeHost;
    fn store(&self) -> &Self::Store;
    fn clock(&self) -> &Self::Clock;
    /// Procura o modelo configurado (pode rodar `--version`); só a thread de organizar chama.
    /// `None`: as notas ficam guardadas, "Na fila", e a próxima procura lê tudo de novo.
    /// `cancel` corta a chamada em curso do modelo achado.
    fn find_model(&self, cancel: &Cancel) -> Option<Self::Model>;
    /// O provedor nas configurações (`claude`): sem modelo achado, diz se falta configurar ou
    /// instalar, e qual.
    fn configured_provider(&self) -> Option<String>;
    /// O `gh` (só a thread de ler chama); `None` sem ele. `cancel` corta a leitura em curso.
    fn find_host(&self, cancel: &Cancel) -> Option<Self::Host>;
    /// Os programas de modelo: os três, achados ou não (pode rodar `--version`, até 10 s cada);
    /// nunca na thread de guardar nem na da janela.
    fn installed(&self) -> Vec<Installed>;
    /// O tamanho do arquivo de notas; `None` se não deu para ler.
    fn db_bytes(&self) -> Option<u64>;
}

type Report = Arc<dyn Fn(Event) + Send + Sync>;

/// A organização em curso: a nota que está com o modelo e a bandeira que corta a chamada.
#[derive(Default)]
struct Running {
    current: Mutex<Option<MessageId>>,
    model: Cancel,
}

/// Quanto o fechar espera, depois de cortar, o modelo e o `gh` saírem (o grupo de processos é
/// morto em até 10 ms). O fechar inteiro tem `QUIT_WAIT` como teto.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// Um trabalho curto inteiro, ou a escolha da próxima a organizar: a janela sempre ouve
/// `Captured` ou `Changed` de uma mensagem antes do `Started` dela.
type Turn = Arc<Mutex<()>>;

fn take(turn: &Mutex<()>) -> std::sync::MutexGuard<'_, ()> {
    turn.lock().unwrap_or_else(|e| e.into_inner())
}

/// O que acorda a thread de organizar.
enum Poke {
    /// Há o que organizar (ou o modelo a procurar de novo).
    Organize,
    /// Também tentar de novo as que ficaram sem resposta do modelo.
    Stalled,
    /// A pessoa pediu ("Tentar agora"): tenta todas de novo e conta `Done` deste pedido.
    Now(Seq),
}

pub struct Worker {
    jobs: Sender<(Seq, Job)>,
    /// A thread de ler o GitHub.
    reads: Sender<(Seq, Job)>,
    /// A thread de buscar.
    finds: Sender<(Seq, Job)>,
    next: AtomicU64,
    /// A thread de guardar: ao fechar, espera ela gravar as notas já pedidas.
    quick: Option<JoinHandle<()>>,
    /// Fechando: a thread de guardar só grava as notas, sem os outros trabalhos.
    closing: Arc<AtomicBool>,
    running: Arc<Running>,
    /// Corta a leitura do GitHub em curso; só ao fechar.
    host_cancel: Cancel,
    /// A thread de ler: ao fechar, espera ela sair (o `gh` morto junto).
    reader: Option<JoinHandle<()>>,
}

impl Worker {
    /// Começa as duas threads. Ao começar, quem organiza procura o modelo, tenta de novo as que
    /// ficaram sem resposta dele e organiza o que ficou na fila de uma execução anterior.
    pub fn spawn<D: Backend>(
        deps: D,
        report: impl Fn(Event) + Send + Sync + 'static,
    ) -> std::io::Result<Worker> {
        let deps = Arc::new(deps);
        let report: Report = Arc::new(report);
        let (wake, woken) = channel::<Poke>();
        let (jobs, inbox) = channel::<(Seq, Job)>();
        let (reads, to_read) = channel::<(Seq, Job)>();
        let (finds, to_find) = channel::<(Seq, Job)>();
        let turn: Turn = Arc::default();
        let closing = Arc::new(AtomicBool::new(false));
        let running = Arc::new(Running::default());
        let host_cancel = Cancel::default();
        // Um ajuste de modelo mudou: quem organiza esquece o modelo antes da próxima nota.
        let forget = Arc::new(AtomicBool::new(false));
        let _ = wake.send(Poke::Stalled);
        let reader = {
            let (deps, report, cancel) = (deps.clone(), report.clone(), host_cancel.clone());
            std::thread::Builder::new()
                .name("ibid-ler".into())
                .spawn(move || reader(&*deps, &report, to_read, &cancel))?
        };
        {
            let (deps, report) = (deps.clone(), report.clone());
            std::thread::Builder::new()
                .name("ibid-buscar".into())
                .spawn(move || search::lane(&*deps, &report, to_find))?;
        }
        {
            let (deps, report, turn) = (deps.clone(), report.clone(), turn.clone());
            let (forget, running, closing) = (forget.clone(), running.clone(), closing.clone());
            std::thread::Builder::new()
                .name("ibid-organizar".into())
                .spawn(move || {
                    let lanes = organizer::Lanes {
                        turn: &turn,
                        forget: &forget,
                        running: &running,
                        closing: &closing,
                    };
                    organizer(&*deps, &report, woken, &lanes)
                })?;
        }
        let shut = closing.clone();
        // Se esta não começar, `wake` cai junto e a de organizar termina.
        let quick = std::thread::Builder::new()
            .name("ibid-guardar".into())
            .spawn(move || {
                let quick = Quick {
                    deps: &deps,
                    report: &report,
                    turn: &turn,
                    wake,
                    closing: &shut,
                    forget: &forget,
                };
                for (seq, job) in inbox {
                    quick.run(seq, job);
                }
            })?;
        Ok(Worker {
            jobs,
            reads,
            finds,
            next: AtomicU64::new(1),
            quick: Some(quick),
            closing,
            running,
            host_cancel,
            reader: Some(reader),
        })
    }

    /// Pede o trabalho; devolve o número que as respostas a ele trazem.
    pub fn send(&self, job: Job) -> Result<Seq, Gone> {
        let seq = self.next.fetch_add(1, Ordering::Relaxed);
        let to = match job {
            Job::ReadHost | Job::Repos(_) | Job::Import(_) | Job::Link { .. } => &self.reads,
            Job::Cancel(id) => {
                self.cancel(id);
                return Ok(seq);
            }
            Job::Find(_) => &self.finds,
            _ => &self.jobs,
        };
        to.send((seq, job)).map(|_| seq).map_err(|_| Gone)
    }

    /// «Cancelar»: corta a chamada ao modelo só se `id` é a nota que ele está organizando
    /// agora; uma nota na fila, ou já organizada, não muda.
    pub fn cancel(&self, id: MessageId) {
        let current = self
            .running
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if *current == Some(id) {
            self.running.model.cancel();
        }
    }

    /// Ao fechar o app: corta o modelo e a leitura do GitHub (os grupos de processos morrem),
    /// não aceita mais pedidos, grava as notas já pedidas e espera a thread de guardar terminar.
    /// A nota cortada fica na fila e é organizada na próxima vez que o app abrir.
    pub fn close(self) {
        let Worker {
            jobs,
            reads,
            finds,
            quick,
            closing,
            running,
            host_cancel,
            reader,
            ..
        } = self;
        // Com a vez de quem organiza: ou a chamada já começou e é cortada, ou ela vê o fechar
        // e não começa.
        {
            let _current = running.current.lock().unwrap_or_else(|e| e.into_inner());
            closing.store(true, Ordering::SeqCst);
            running.model.cancel();
        }
        host_cancel.cancel();
        drop(jobs);
        drop(reads);
        drop(finds);
        if let Some(quick) = quick {
            let _ = quick.join();
        }
        // Nenhum programa fica para trás: espera a chamada cortada sair e a thread de ler acabar.
        let until = Instant::now() + STOP_WAIT;
        let busy = || {
            running
                .current
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some()
                || reader.as_ref().is_some_and(|r| !r.is_finished())
        };
        while busy() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
impl Worker {
    /// Sem threads: os pedidos ficam no canal devolvido, para o teste ler.
    pub fn idle() -> (Worker, Receiver<(Seq, Job)>) {
        let (jobs, inbox) = channel();
        let w = Worker {
            reads: jobs.clone(),
            finds: jobs.clone(),
            jobs,
            next: AtomicU64::new(1),
            quick: None,
            closing: Arc::default(),
            running: Arc::default(),
            host_cancel: Cancel::default(),
            reader: None,
        };
        (w, inbox)
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cancel;
#[cfg(test)]
mod tests_item;
#[cfg(test)]
mod tests_move;
#[cfg(test)]
mod tests_repos;
#[cfg(test)]
mod tests_settings;
