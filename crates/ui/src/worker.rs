//! O trabalhador: a nota é guardada na hora e organizada em segundo plano, fora da thread da
//! janela. Duas threads: uma faz, na ordem em que chegam, os trabalhos curtos (guardar, criar,
//! ler); a outra procura o modelo e organiza, uma mensagem por vez, e é a única que o chama.
//! Assim uma nota enviada enquanto o modelo pensa (ou enquanto ele é procurado) é guardada na
//! hora, e as organizações saem em ordem. Uma terceira thread lê o GitHub (só lê), quando a
//! janela pede: um `gh` lento não atrasa guardar nem organizar.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ibid_core::card::Card;
use ibid_core::host::HostItem;
use ibid_core::ids::{ClaimId, MessageId, QuestionId};
use ibid_core::mentions::{MentionSource, Offer};
use ibid_core::model::{MessageState, StructureFailure};
use ibid_core::ports::{Clock, CodeHost, Repos, Store, StoreError, Structurer};
use ibid_core::project_view::stale_notes;
use ibid_core::usecases::{
    NameError, PurgePreview, SidebarRow, StructureOutcome, UndoError, answer, capture, card_of,
    create_person, create_project, dismiss, mention_source, purge, purge_preview, redo_message,
    retry, sidebar, structure_message, undo_message,
};
use pollster::block_on;

use crate::attach::Pending;
use crate::health::{
    HostHealth, Plan, Poked, ProviderHealth, give_up, keep_draining, plan, recovered,
};
use crate::load::{PAGE, load_chat, load_older};
use crate::state::Chat;

mod host;
use host::{Health, reader};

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
        )
    }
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
    fn find_model(&self) -> Option<Self::Model>;
    /// O provedor nas configurações (`claude`): sem modelo achado, diz se falta configurar ou
    /// instalar, e qual.
    fn configured_provider(&self) -> Option<String>;
    /// O `gh` (só a thread de ler chama); `None` sem ele.
    fn find_host(&self) -> Option<Self::Host>;
}

type Report = Arc<dyn Fn(Event) + Send + Sync>;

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
    next: AtomicU64,
    /// A thread de guardar: ao fechar, espera ela gravar as notas já pedidas.
    quick: Option<JoinHandle<()>>,
    /// Fechando: a thread de guardar só grava as notas, sem os outros trabalhos.
    closing: Arc<AtomicBool>,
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
        let turn: Turn = Arc::default();
        let closing = Arc::new(AtomicBool::new(false));
        let _ = wake.send(Poke::Stalled);
        {
            let (deps, report) = (deps.clone(), report.clone());
            std::thread::Builder::new()
                .name("ibid-ler".into())
                .spawn(move || reader(&*deps, &report, to_read))?;
        }
        {
            let (deps, report, turn) = (deps.clone(), report.clone(), turn.clone());
            std::thread::Builder::new()
                .name("ibid-organizar".into())
                .spawn(move || organizer(&*deps, &report, &turn, woken))?;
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
                };
                for (seq, job) in inbox {
                    quick.run(seq, job);
                }
            })?;
        Ok(Worker {
            jobs,
            reads,
            next: AtomicU64::new(1),
            quick: Some(quick),
            closing,
        })
    }

    /// Pede o trabalho; devolve o número que as respostas a ele trazem.
    pub fn send(&self, job: Job) -> Result<Seq, Gone> {
        let seq = self.next.fetch_add(1, Ordering::Relaxed);
        let to = match job {
            Job::ReadHost => &self.reads,
            _ => &self.jobs,
        };
        to.send((seq, job)).map(|_| seq).map_err(|_| Gone)
    }

    /// Ao fechar o app: não aceita mais pedidos, grava as notas já pedidas e espera a thread de
    /// guardar terminar. Quem organiza não é esperado: o que ficou na fila é organizado na
    /// próxima vez que o app abrir.
    pub fn close(self) {
        let Worker {
            jobs,
            reads,
            quick,
            closing,
            ..
        } = self;
        closing.store(true, Ordering::SeqCst);
        drop(jobs);
        drop(reads);
        if let Some(quick) = quick {
            let _ = quick.join();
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
            jobs,
            next: AtomicU64::new(1),
            quick: None,
            closing: Arc::default(),
        };
        (w, inbox)
    }
}

/// A thread dos trabalhos curtos.
struct Quick<'a, D: Backend> {
    /// Compartilhado: as miniaturas leem o banco numa tarefa à parte.
    deps: &'a Arc<D>,
    report: &'a Report,
    turn: &'a Mutex<()>,
    /// Acorda a thread de organizar.
    wake: Sender<Poke>,
    closing: &'a AtomicBool,
}

impl<D: Backend> Quick<'_, D> {
    fn run(&self, seq: Seq, job: Job) {
        // Fechando: o que só lê não serve a mais ninguém; o que grava (a nota, a resposta,
        // desfazer, apagar…) a pessoa pediu e é feito.
        if self.closing.load(Ordering::SeqCst) && job.reads() {
            return;
        }
        // Quebrou no meio: a nota não foi guardada, as anteriores não vieram.
        let broke = match &job {
            Job::Send { .. } => JobError::Note,
            Job::LoadOlder(_) => JobError::Older,
            _ => JobError::Panicked,
        };
        let report = self.report;
        let background = job.background();
        let _turn = take(self.turn);
        match catch_unwind(AssertUnwindSafe(|| self.serve(seq, job))) {
            Ok(Ok(())) if background => {}
            Ok(Ok(())) => report(Event::Done(seq)),
            Ok(Err(e)) => report(Event::Failed(Some(seq), e)),
            Err(_) => report(Event::Failed(Some(seq), broke)),
        }
    }

    fn serve(&self, seq: Seq, job: Job) -> Result<(), JobError> {
        let (store, clock) = (self.deps.store(), self.deps.clock());
        let report = self.report;
        let card = |id| -> Result<Card, JobError> {
            block_on(card_of(store, id))
                .map_err(JobError::Store)?
                .ok_or(JobError::Store(StoreError::NotFound))
        };
        let sidebar_now = || -> Result<(), JobError> {
            let (inbox, rows) = block_on(sidebar(store)).map_err(JobError::Store)?;
            report(Event::Sidebar(inbox, rows));
            Ok(())
        };
        match job {
            Job::Send { text, images } => {
                // O campo ainda segura os bytes (para a nota voltar se não for guardada): a cópia
                // para o `capture` dura só até a gravação.
                let images = images
                    .into_iter()
                    .map(|p| (p.mime.to_owned(), Arc::unwrap_or_clone(p.bytes)))
                    .collect();
                let id =
                    block_on(capture(store, clock, &text, images)).map_err(|_| JobError::Note)?;
                // Guardada: daqui em diante, nada volta ao campo.
                let shown = catch_unwind(AssertUnwindSafe(|| card(id)))
                    .ok()
                    .and_then(Result::ok);
                let done = shown.is_some();
                if let Some(c) = shown {
                    report(Event::Captured(seq, c));
                }
                self.organize(Poke::Organize);
                done.then_some(()).ok_or(JobError::NotShown)
            }
            Job::Retry(id) => {
                block_on(retry(store, clock, id)).map_err(JobError::Store)?;
                report(Event::Changed(card(id)?));
                self.organize(Poke::Organize);
                Ok(())
            }
            Job::Answer(q, text) => {
                let message = block_on(store.question(q))
                    .map_err(JobError::Store)?
                    .message;
                block_on(answer(store, clock, q, &text)).map_err(JobError::Store)?;
                report(Event::Changed(card(message)?));
                self.organize(Poke::Organize);
                Ok(())
            }
            Job::Dismiss(q) => {
                let message = block_on(store.question(q))
                    .map_err(JobError::Store)?
                    .message;
                block_on(dismiss(store, clock, q)).map_err(JobError::Store)?;
                report(Event::Changed(card(message)?));
                sidebar_now()
            }
            Job::Undo(id) | Job::Redo(id) => {
                if matches!(job, Job::Undo(_)) {
                    block_on(undo_message(store, clock, id)).map_err(JobError::Undo)?;
                } else {
                    block_on(redo_message(store, clock, id)).map_err(JobError::Undo)?;
                }
                let changed = card(id)?;
                // As que ela substituía ou concluía mudam junto: voltam a valer, ou deixam.
                let touched: Vec<MessageId> = changed
                    .lines
                    .iter()
                    .chain(&changed.undone_lines)
                    .flat_map(|l| l.replaces.iter().chain(&l.concludes))
                    .map(|c| c.message)
                    .collect();
                report(Event::Changed(changed));
                self.redraw(touched, id)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::Purge(id) => {
                let back = block_on(purge_preview(store, id)).map_err(JobError::Store)?;
                // Os cartões que apontam para os itens dela (substituem ou concluem) também
                // mudam: sem isso, mostrariam o texto apagado até recarregar.
                let own: Vec<ClaimId> = block_on(store.claims_of_message(id))
                    .map_err(JobError::Store)?
                    .iter()
                    .map(|c| c.id)
                    .collect();
                let mut pointing: Vec<MessageId> = block_on(store.relations_touching(&own))
                    .map_err(JobError::Store)?
                    .into_iter()
                    .filter(|r| own.contains(&r.to))
                    .map(|r| r.message)
                    .collect();
                block_on(purge(store, clock, id)).map_err(JobError::Store)?;
                report(Event::Removed(id));
                // Era a nota que mostrava o modelo fora do ar? Quem organiza confere.
                self.organize(Poke::Organize);
                pointing.extend(back.comes_back.iter().map(|c| c.message));
                self.redraw(pointing, id)?;
                self.stale_again()?;
                sidebar_now()
            }
            Job::Preview(id) => {
                let p = block_on(purge_preview(store, id)).map_err(JobError::Store)?;
                report(Event::Preview(id, p));
                Ok(())
            }
            Job::CreateProject(name) => {
                block_on(create_project(store, clock, &name)).map_err(JobError::Project)?;
                report(Event::Created(Offer::CreateProject(name)));
                sidebar_now()
            }
            Job::CreatePerson(name) => {
                block_on(create_person(store, clock, &name)).map_err(JobError::Person)?;
                report(Event::Created(Offer::CreatePerson(name)));
                Ok(())
            }
            Job::LoadOlder(before) => {
                let older = load_older(store, before, PAGE).map_err(|_| JobError::Older)?;
                report(Event::Older(older));
                Ok(())
            }
            Job::LoadSource(tagged) => {
                // Sem resposta, a lista fica com o que já tinha.
                if let Ok(src) = block_on(mention_source(store, &tagged)) {
                    report(Event::Source(src));
                }
                Ok(())
            }
            Job::RetryStalled => {
                self.organize(Poke::Stalled);
                Ok(())
            }
            Job::RetryNow => {
                self.organize(Poke::Now(seq));
                Ok(())
            }
            // Vai direto para a thread de ler (`Worker::send`); aqui não chega.
            Job::ReadHost => Ok(()),
            Job::Thumbs(shas) => {
                // Ler e desenhar leva tempo: uma tarefa só lê e desenha todas, na ordem, fora
                // desta thread que guarda as notas e sem segurar a vez da janela.
                let (deps, report) = (self.deps.clone(), report.clone());
                let _ = rune::task::spawn("ibid-miniaturas", move || {
                    for sha in shas {
                        // Sem os bytes, fica o ícone no lugar da miniatura.
                        let bytes = block_on(deps.store().attachment(&sha)).ok();
                        let thumb = bytes.and_then(|b| crate::attach::thumb(&b));
                        report(Event::Thumb(sha, thumb));
                    }
                });
                Ok(())
            }
            Job::Reload => {
                let mut chat = load_chat(store, clock, PAGE).map_err(JobError::Store)?;
                chat.source = block_on(mention_source(store, &[])).unwrap_or_default();
                report(Event::Loaded(Box::new(chat)));
                self.organize(Poke::Organize);
                Ok(())
            }
        }
    }

    /// Conta de novo os cartões destas mensagens (sem repetir, e sem `except`).
    fn redraw(&self, mut ids: Vec<MessageId>, except: MessageId) -> Result<(), JobError> {
        ids.sort_by_key(|m| m.0);
        ids.dedup();
        for m in ids.into_iter().filter(|m| *m != except) {
            if let Some(c) = block_on(card_of(self.deps.store(), m)).map_err(JobError::Store)? {
                (self.report)(Event::Changed(c));
            }
        }
        Ok(())
    }

    /// Desfazer, refazer e apagar mudam o que vale: o aviso "possivelmente vencido" é refeito.
    fn stale_again(&self) -> Result<(), JobError> {
        let all = block_on(stale_notes(self.deps.store())).map_err(JobError::Store)?;
        (self.report)(Event::Stale(all));
        Ok(())
    }

    fn organize(&self, why: Poke) {
        let _ = self.wake.send(why);
    }
}

/// A thread de organizar: a cada aviso, procura o modelo se ainda não achou, decide (`plan`) o
/// que vai ao modelo e organiza a fila até ela acabar ou o modelo cair. Um erro do banco para a
/// volta; o próximo aviso (um trabalho ou o pedido de 60 s) começa outra.
fn organizer<D: Backend>(deps: &D, report: &Report, turn: &Mutex<()>, woken: Receiver<Poke>) {
    let mut model: Option<D::Model> = None;
    let mut told: Option<Option<String>> = None;
    let mut tries: HashMap<MessageId, u32> = HashMap::new();
    let mut errors: HashMap<MessageId, u32> = HashMap::new();
    let mut health = Health::default();
    while let Ok(first) = woken.recv() {
        // Vários avisos juntos valem um.
        let mut retry = false;
        let mut asked = Vec::new();
        for p in std::iter::once(first).chain(woken.try_iter()) {
            match p {
                Poke::Organize => {}
                Poke::Stalled => retry = true,
                Poke::Now(seq) => {
                    retry = true;
                    asked.push(seq);
                }
            }
        }
        if !asked.is_empty() {
            tries.clear();
        }
        if model.is_none() {
            model = catch_unwind(AssertUnwindSafe(|| deps.find_model()))
                .ok()
                .flatten();
            let provider = model.as_ref().map(|m| m.identity().0);
            if told.as_ref() != Some(&provider) {
                report(Event::Model(provider.clone()));
                told = Some(provider.clone());
            }
            health.configured = provider.or_else(|| {
                catch_unwind(AssertUnwindSafe(|| deps.configured_provider()))
                    .ok()
                    .flatten()
            });
        }
        health.tell(report, model.is_some());
        if let Some(m) = &model {
            let round = catch_unwind(AssertUnwindSafe(|| -> Result<(), StoreError> {
                // Nenhuma nota parada por falta de resposta (apagadas): a faixa não teria o que
                // mostrar.
                // (Fora do ar por outra causa, as que demoraram não contam.)
                let st = stalled(deps)?;
                let only_down = !health.slow();
                if health.down() && st.iter().all(|(_, slow)| only_down && *slow) {
                    health.answered();
                    health.tell(report, true);
                }
                let parked: Vec<MessageId> = st.into_iter().map(|(id, _)| id).collect();
                let now = deps.clock().now();
                let poked = Poked {
                    down: health.down(),
                    waiting: block_on(deps.store().oldest_waiting())?.is_some(),
                    stalled: &parked,
                    retry,
                    // Fora do ar, a pessoa pede na hora; o pedido de 60 s espera 1, 2, 5 e
                    // depois 15 minutos.
                    probe: retry && health.down() && health.try_one(!asked.is_empty(), now),
                };
                let mut probe = false;
                match plan(&poked, &mut tries) {
                    Plan::Stop => return Ok(()),
                    Plan::Requeue(ids) => back_to_queue(deps, report, turn, &ids)?,
                    Plan::Probe(id) => {
                        probe = true;
                        back_to_queue(deps, report, turn, id.as_slice())?;
                    }
                }
                loop {
                    let was_down = health.down();
                    while keep_draining(health.down(), probe)
                        && organize_one(deps, m, report, turn, &mut health, &mut errors)?
                    {
                        probe = false;
                    }
                    // Voltou: as que desistiram são organizadas agora, sem esperar.
                    if !(was_down && !health.down()) {
                        break;
                    }
                    let back = recovered(&stalled(deps)?, &mut tries);
                    if back.is_empty() {
                        break;
                    }
                    back_to_queue(deps, report, turn, &back)?;
                }
                Ok(())
            }));
            match round {
                Ok(Ok(())) => {}
                Ok(Err(e)) => report(Event::Failed(None, JobError::Store(e))),
                Err(_) => report(Event::Failed(None, JobError::Panicked)),
            }
            // Indisponível: o programa pode ter sido desinstalado ou trocado pela CLI; o próximo
            // aviso procura de novo (e, sem ele, a faixa diz que falta).
            if health.unavailable() {
                model = None;
            }
        }
        for seq in asked {
            report(Event::Done(seq));
        }
    }
}

/// As recentes que ficaram sem resposta do modelo, da mais antiga para a mais nova, e se a falha
/// mais recente de cada uma foi demorar demais.
fn stalled<D: Backend>(deps: &D) -> Result<Vec<(MessageId, bool)>, StoreError> {
    let store = deps.store();
    let mut out = Vec::new();
    for m in block_on(store.messages_before(None, RETRY_SCAN))? {
        let MessageState::Unstructured(why) = block_on(store.message_state(m.id))? else {
            continue;
        };
        match why {
            StructureFailure::ProviderUnavailable
            | StructureFailure::ProviderLoggedOut
            | StructureFailure::ProviderOffline => out.push((m.id, false)),
            StructureFailure::Timeout => out.push((m.id, true)),
            StructureFailure::InvalidResponse | StructureFailure::Internal => {}
        }
    }
    Ok(out)
}

/// Estas voltam para a fila, e os cartões delas dizem isso (na vez da janela, para ela ouvir o
/// `Changed` antes do `Started`).
fn back_to_queue<D: Backend>(
    deps: &D,
    report: &Report,
    turn: &Mutex<()>,
    ids: &[MessageId],
) -> Result<(), StoreError> {
    let (store, clock) = (deps.store(), deps.clock());
    for &id in ids {
        let _turn = take(turn);
        block_on(retry(store, clock, id))?;
        if let Some(card) = block_on(card_of(store, id))? {
            report(Event::Changed(card));
        }
    }
    Ok(())
}

/// Organiza a mais antiga na fila; `false` se não havia nenhuma. Se a organização quebra, ou o
/// banco falha duas vezes ao guardar a resposta (`give_up`), a mensagem fica "Não organizada"
/// por um erro do ibid e sai da fila.
fn organize_one<D: Backend>(
    deps: &D,
    model: &D::Model,
    report: &Report,
    turn: &Mutex<()>,
    health: &mut Health,
    errors: &mut HashMap<MessageId, u32>,
) -> Result<bool, StoreError> {
    let (store, clock) = (deps.store(), deps.clock());
    let next = {
        let _turn = take(turn);
        let next = block_on(store.oldest_waiting())?;
        if let Some(m) = &next {
            report(Event::Started(m.id));
        }
        next
    };
    let Some(next) = next else {
        return Ok(false);
    };
    let id = next.id;
    if !next.attachments.is_empty() && !model.accepts_images() {
        report(Event::ImagesNotRead(id));
    }
    let began = Instant::now();
    let done = catch_unwind(AssertUnwindSafe(|| {
        block_on(structure_message(store, model, clock, next))
    }));
    let took = began.elapsed();
    let broke = MessageState::Unstructured(StructureFailure::Internal);
    match done {
        // Apagada enquanto o modelo pensava: não é erro, a fila segue.
        Ok(Err(StoreError::NotFound))
            if matches!(block_on(store.message(id)), Err(StoreError::NotFound)) =>
        {
            return Ok(true);
        }
        Ok(Err(e)) => {
            if !give_up(errors, id) {
                return Err(e);
            }
            block_on(store.set_message_state(id, broke, clock.now()))?;
        }
        Ok(Ok(outcome)) => match outcome {
            StructureOutcome::Failed { why, .. } => health.failed(why, clock.now()),
            StructureOutcome::Stored { .. } => health.answered(),
            StructureOutcome::Nothing => {}
        },
        Err(_) => {
            block_on(store.set_message_state(id, broke, clock.now()))?;
        }
    }
    errors.remove(&id);
    {
        let _turn = take(turn);
        if let Some(card) = block_on(card_of(store, id))? {
            report(Event::Finished(card, took));
        }
    }
    // Os itens novos podem citar um item que já fechou.
    report(Event::Stale(block_on(stale_notes(store))?));
    health.tell(report, true);
    let (inbox, rows) = block_on(sidebar(store))?;
    report(Event::Sidebar(inbox, rows));
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::Duration;

    use ibid_core::card::Card;
    use ibid_core::ids::{DeviceId, MessageId};
    use ibid_core::mentions::Offer;
    use ibid_core::model::{MessageState, StructureFailure};
    use ibid_core::ports::{Clock, Store, StructurerError};
    use ibid_core::testing::{FixedClock, MemStore};
    use ibid_core::usecases::{NameError, capture};
    use pollster::block_on;

    use super::{Event, Job, JobError, Worker};
    use crate::sample::{item, reply};
    use crate::testing::{Reply, Scripted, TestBackend};

    pub(super) const AT: &str = "2026-12-18T14:02:00Z";

    pub(super) struct Rig {
        pub(super) worker: Worker,
        pub(super) events: Receiver<Event>,
        model: Sender<Reply>,
        pub(super) calls: Arc<std::sync::atomic::AtomicUsize>,
        pub(super) store: Arc<MemStore>,
        /// O relógio do trabalhador: o teste anda com ele.
        pub(super) clock: Arc<FixedClock>,
    }

    /// Um trabalhador sobre `store` com o modelo de mentira, contando o que acontece num canal.
    pub(super) fn rig_on(store: Arc<MemStore>) -> Rig {
        let (model, replies, calls) = Scripted::new();
        let (tx, events) = channel();
        let backend = TestBackend::new(store.clone(), FixedClock::at(AT), Some(model));
        let clock = backend.clock.clone();
        let (worker, events) = spawned(backend, tx, events);
        Rig {
            worker,
            events,
            model: replies,
            calls,
            store,
            clock,
        }
    }

    /// O trabalhador sobre `backend`, contando o que acontece no canal `tx`.
    pub(super) fn spawned(
        backend: TestBackend<MemStore>,
        tx: Sender<Event>,
        events: Receiver<Event>,
    ) -> (Worker, Receiver<Event>) {
        let tx = std::sync::Mutex::new(tx);
        let worker = Worker::spawn(backend, move |ev| {
            let _ = tx.lock().unwrap().send(ev);
        })
        .expect("as threads do trabalhador");
        (worker, events)
    }

    pub(super) fn store() -> Arc<MemStore> {
        Arc::new(MemStore::new(DeviceId::new(FixedClock::at(AT).now())))
    }

    pub(super) fn rig() -> Rig {
        rig_on(store())
    }

    impl Rig {
        pub(super) fn send(&self, text: &str) {
            send(&self.worker, text);
        }

        pub(super) fn next(&self) -> Event {
            next(&self.events)
        }

        pub(super) fn quiet(&self, ms: u64) {
            quiet(&self.events, ms)
        }

        pub(super) fn captured(&self) -> Card {
            match self.next() {
                Event::Captured(_, c) => c,
                ev => panic!("esperava Captured, veio {}", name(&ev)),
            }
        }

        pub(super) fn started(&self) -> MessageId {
            match self.next() {
                Event::Started(id) => id,
                ev => panic!("esperava Started, veio {}", name(&ev)),
            }
        }

        pub(super) fn finished(&self) -> Card {
            match self.next() {
                Event::Finished(c, _) => c,
                ev => panic!("esperava Finished, veio {}", name(&ev)),
            }
        }

        pub(super) fn changed(&self) -> Card {
            match self.next() {
                Event::Changed(c) => c,
                ev => panic!("esperava Changed, veio {}", name(&ev)),
            }
        }

        pub(super) fn answer(&self, r: Reply) {
            self.model.send(r).unwrap();
        }

        fn state(&self, id: MessageId) -> MessageState {
            block_on(self.store.message_state(id)).unwrap()
        }
    }

    pub(super) fn send(worker: &Worker, text: &str) {
        worker
            .send(Job::Send {
                text: text.into(),
                images: vec![],
            })
            .unwrap();
    }

    /// O próximo evento que não seja da barra lateral, da lista de `#` e `@`, de quem organiza
    /// nem um "terminou bem".
    pub(super) fn next(events: &Receiver<Event>) -> Event {
        loop {
            match events.recv_timeout(Duration::from_secs(5)) {
                Ok(
                    Event::Sidebar(..)
                    | Event::Source(_)
                    | Event::Model(_)
                    | Event::Done(_)
                    | Event::Provider(_)
                    | Event::Host(_)
                    | Event::Stale(_),
                ) => {}
                Ok(ev) => return ev,
                Err(_) => panic!("nenhum evento em 5 s"),
            }
        }
    }

    /// Nada além disso nesse tempo.
    fn quiet(events: &Receiver<Event>, ms: u64) {
        let until = std::time::Instant::now() + Duration::from_millis(ms);
        while let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
            match events.recv_timeout(left) {
                Ok(
                    Event::Sidebar(..)
                    | Event::Source(_)
                    | Event::Model(_)
                    | Event::Done(_)
                    | Event::Provider(_)
                    | Event::Host(_)
                    | Event::Stale(_),
                ) => {}
                Ok(ev) => panic!("evento inesperado: {}", name(&ev)),
                Err(_) => return,
            }
        }
    }

    pub(super) fn name(ev: &Event) -> &'static str {
        match ev {
            Event::Loaded(_) => "Loaded",
            Event::Model(_) => "Model",
            Event::Captured(..) => "Captured",
            Event::Done(_) => "Done",
            Event::Started(_) => "Started",
            Event::ImagesNotRead(_) => "ImagesNotRead",
            Event::Thumb(..) => "Thumb",
            Event::Finished(..) => "Finished",
            Event::Changed(_) => "Changed",
            Event::Removed(_) => "Removed",
            Event::Older(_) => "Older",
            Event::Sidebar(..) => "Sidebar",
            Event::Source(_) => "Source",
            Event::Created(_) => "Created",
            Event::Failed(..) => "Failed",
            Event::Preview(..) => "Preview",
            Event::Provider(_) => "Provider",
            Event::Host(_) => "Host",
            Event::Stale(_) => "Stale",
        }
    }

    pub(super) fn task(text: &str) -> Reply {
        Reply::Ok(reply(&[item("task", text, &[])], &[], None))
    }

    #[test]
    fn send_reports_captured_before_the_model_is_released() {
        let r = rig();
        r.send("migração do banco não é só trocar");
        let card = r.captured();
        assert_eq!(card.message.text, "migração do banco não é só trocar");
        assert_eq!(card.state, MessageState::Waiting);
        assert_eq!(r.started(), card.message.id);
        r.quiet(100);
        assert_eq!(r.state(card.message.id), MessageState::Waiting, "guardada");
        r.answer(task("Rever a migração"));
        let done = r.finished();
        assert_eq!(done.message.id, card.message.id);
        assert_eq!(done.state, MessageState::Structured);
        assert_eq!(done.lines[0].claim.text, "Rever a migração");
    }

    #[test]
    fn two_sends_during_one_call_are_stored_before_it_ends_and_organized_in_order() {
        let r = rig();
        r.send("primeira: ação");
        let a = r.captured().message.id;
        assert_eq!(r.started(), a);
        r.send("segunda: migração");
        let b = r.captured().message.id;
        r.send("terceira: água viva");
        let c = r.captured().message.id;
        assert!(
            r.calls.load(Ordering::SeqCst) <= 1,
            "o modelo ainda na primeira"
        );
        assert_eq!(r.state(b), MessageState::Waiting);
        assert_eq!(r.state(c), MessageState::Waiting);
        for (id, text) in [(a, "Ação"), (b, "Migração"), (c, "Água viva")] {
            if id != a {
                assert_eq!(r.started(), id);
            }
            r.answer(task(text));
            let done = r.finished();
            assert_eq!(done.message.id, id, "em ordem");
            assert_eq!(done.lines[0].claim.text, text);
        }
    }

    /// O banco não guarda o que o modelo respondeu: na segunda vez a nota fica "Não organizada"
    /// por um erro do ibid, e a fila segue.
    #[test]
    fn a_store_that_fails_twice_after_the_answer_stops_calling_the_model_for_that_note() {
        let store = store();
        store.fail_commits(2);
        let r = rig_on(store);
        r.send("migração do banco");
        let a = r.captured().message.id;
        assert_eq!(r.started(), a);
        r.send("ação seguinte");
        let b = r.captured().message.id;
        r.answer(task("Migrar o banco"));
        assert!(matches!(r.next(), Event::Failed(None, JobError::Store(_))));
        // O próximo aviso começa outra volta (o envio de `b` pode já ter avisado).
        r.worker.send(Job::RetryStalled).unwrap();
        assert_eq!(r.started(), a, "a primeira ainda espera");
        r.answer(task("Migrar o banco"));
        let failed = r.finished();
        assert_eq!(failed.message.id, a);
        assert_eq!(
            failed.state,
            MessageState::Unstructured(StructureFailure::Internal)
        );
        assert_eq!(r.started(), b, "a fila segue");
        r.answer(task("Ação seguinte"));
        assert_eq!(r.finished().state, MessageState::Structured);
        assert_eq!(
            r.calls.load(Ordering::SeqCst),
            3,
            "2 chamadas para a primeira"
        );
    }

    /// Uma nota organizada pode citar um item que já fechou: o aviso é refeito.
    #[test]
    fn organizing_a_note_redoes_the_stale_warning() {
        let r = rig();
        r.send("revisar acme/site#14 na migração");
        r.captured();
        r.started();
        r.answer(task("Revisar a migração"));
        r.finished();
        let until = std::time::Instant::now() + Duration::from_secs(2);
        let mut stale = false;
        while !stale && let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
            stale = matches!(r.events.recv_timeout(left), Ok(Event::Stale(_)));
        }
        assert!(stale, "o aviso de possivelmente vencido refeito");
    }

    #[test]
    fn a_model_error_finishes_unorganized_and_the_next_job_runs() {
        let r = rig();
        r.send("deploy na Fly falhou");
        let a = r.captured().message.id;
        r.started();
        // Uma resposta que não se lê é uma resposta: não começa queda nenhuma.
        r.answer(Reply::Err(StructurerError::Failed("quebrou".into())));
        let done = r.finished();
        assert_eq!(done.message.id, a);
        assert_eq!(
            done.state,
            MessageState::Unstructured(StructureFailure::InvalidResponse)
        );
        r.send("ação seguinte");
        let b = r.captured().message.id;
        assert_eq!(r.started(), b);
        r.answer(task("Ação seguinte"));
        assert_eq!(r.finished().state, MessageState::Structured);
    }

    #[test]
    fn a_note_whose_organizing_panics_is_left_not_organized_and_the_next_one_is_organized() {
        let r = rig();
        r.send("nota que quebra o modelo");
        let a = r.captured().message.id;
        assert_eq!(r.started(), a);
        r.send("nota depois do pânico: migração");
        let b = r.captured().message.id;
        r.answer(Reply::Panic);
        let done = r.finished();
        assert_eq!(done.message.id, a);
        let internal = MessageState::Unstructured(StructureFailure::Internal);
        assert_eq!(done.state, internal, "sai da fila: Não organizada");
        assert_eq!(r.started(), b);
        r.answer(task("Migração"));
        let done = r.finished();
        assert_eq!(done.message.id, b);
        assert_eq!(done.state, MessageState::Structured);
        // Um erro do ibid não é tentado de novo sozinho.
        r.worker.send(Job::RetryStalled).unwrap();
        r.quiet(150);
        assert_eq!(r.calls.load(Ordering::SeqCst), 2);
        assert_eq!(r.state(a), internal);
    }

    #[test]
    fn a_store_error_stops_organizing_until_the_next_tick() {
        let store = store();
        let clock = FixedClock::at(AT);
        let id = block_on(capture(&*store, &clock, "ficou na fila: ação", vec![])).unwrap();
        store.fail_queue(1);
        let r = rig_on(store);
        assert!(matches!(r.next(), Event::Failed(None, JobError::Store(_))));
        r.quiet(150);
        assert_eq!(r.state(id), MessageState::Waiting);
        // O pedido de 60 s acorda quem organiza.
        r.worker.send(Job::RetryStalled).unwrap();
        assert_eq!(r.started(), id);
        r.answer(task("Ação"));
        assert_eq!(r.finished().state, MessageState::Structured);
    }

    #[test]
    fn retry_of_a_failed_message_organizes_it() {
        let r = rig();
        r.send("o cache do build quebrou de novo");
        let a = r.captured().message.id;
        r.started();
        r.answer(Reply::Err(StructurerError::Timeout));
        r.finished();
        r.worker.send(Job::Retry(a)).unwrap();
        assert_eq!(r.changed().state, MessageState::Waiting);
        assert_eq!(r.started(), a);
        r.answer(task("Limpar o cache do build"));
        assert_eq!(r.finished().state, MessageState::Structured);
    }

    #[test]
    fn start_organizes_a_message_left_waiting() {
        let store = store();
        let clock = FixedClock::at(AT);
        let id = block_on(capture(&*store, &clock, "ficou na fila: migração", vec![])).unwrap();
        let r = rig_on(store);
        assert_eq!(r.started(), id);
        r.answer(task("Migração"));
        assert_eq!(r.finished().state, MessageState::Structured);
    }

    #[test]
    fn stalled_messages_are_retried_at_start_and_on_request_at_most_five_times() {
        let store = store();
        let clock = FixedClock::at(AT);
        let stalled = block_on(capture(&*store, &clock, "sem resposta: ação", vec![])).unwrap();
        let unreadable = block_on(capture(&*store, &clock, "resposta ruim", vec![])).unwrap();
        let unavailable = MessageState::Unstructured(StructureFailure::ProviderUnavailable);
        block_on(store.set_message_state(stalled, unavailable, clock.now())).unwrap();
        let bad = MessageState::Unstructured(StructureFailure::InvalidResponse);
        block_on(store.set_message_state(unreadable, bad, clock.now())).unwrap();
        let r = rig_on(store);
        for round in 0..5 {
            if round > 0 {
                r.worker.send(Job::RetryStalled).unwrap();
            }
            assert_eq!(r.changed().message.id, stalled, "rodada {round}");
            assert_eq!(r.started(), stalled);
            // Demorou demais uma vez só: outra nota recebe resposta logo depois, então não é
            // queda (duas seguidas seriam).
            r.answer(Reply::Err(StructurerError::Timeout));
            assert_eq!(
                r.finished().state,
                MessageState::Unstructured(StructureFailure::Timeout)
            );
            r.send("o modelo respondeu esta");
            r.captured();
            r.started();
            r.answer(task("Responder"));
            assert_eq!(r.finished().state, MessageState::Structured);
        }
        r.worker.send(Job::RetryStalled).unwrap();
        r.quiet(150);
        assert_eq!(
            r.calls.load(Ordering::SeqCst),
            10,
            "cinco tentativas da parada, nenhuma sexta (e as cinco que responderam)"
        );
        assert_eq!(
            r.state(unreadable),
            bad,
            "resposta ilegível não volta sozinha"
        );
    }

    #[test]
    fn without_a_model_notes_are_stored_and_wait_queued() {
        let (tx, events) = channel();
        let backend = TestBackend::new(store(), FixedClock::at(AT), None);
        let (worker, events) = spawned(backend, tx, events);
        send(&worker, "sem modelo: ação");
        worker.send(Job::Reload).unwrap();
        let mut got = Vec::new();
        while let Ok(ev) = events.recv_timeout(Duration::from_millis(300)) {
            got.push(ev);
        }
        assert!(
            got.iter()
                .any(|e| matches!(e, Event::Captured(_, c) if c.state == MessageState::Waiting))
        );
        assert!(got.iter().any(|e| matches!(e, Event::Loaded(_))));
        assert!(got.iter().any(|e| matches!(e, Event::Model(None))));
        assert!(!got.iter().any(|e| matches!(e, Event::Started(_))));
    }

    #[test]
    fn a_model_configured_with_the_window_open_is_found_on_the_tick_and_on_reload() {
        for job in [Job::RetryStalled, Job::Reload] {
            // Na fila de antes: nenhum trabalho acorda quem organiza além do pedido testado.
            let store = store();
            let clock = FixedClock::at(AT);
            block_on(capture(
                &*store,
                &clock,
                "na fila até haver modelo: ação",
                vec![],
            ))
            .unwrap();
            let (tx, events) = channel();
            let backend = TestBackend::new(store, clock, None);
            let slot = backend.model.clone();
            let (worker, events) = spawned(backend, tx, events);
            loop {
                match events.recv_timeout(Duration::from_secs(5)) {
                    Ok(Event::Model(None)) => break,
                    Ok(_) => {}
                    Err(_) => panic!("sem Model(None)"),
                }
            }
            let (model, replies, _) = Scripted::new();
            *slot.lock().unwrap() = Some(model);
            let what = format!("{job:?}");
            worker.send(job).unwrap();
            let found = loop {
                match events.recv_timeout(Duration::from_secs(5)) {
                    Ok(Event::Model(p)) => break p,
                    Ok(_) => {}
                    Err(_) => panic!("{what}: sem Model"),
                }
            };
            assert_eq!(found.as_deref(), Some("claude"), "{what}");
            let ev = next(&events);
            assert!(matches!(ev, Event::Started(_)), "{what}: {}", name(&ev));
            replies.send(task("Ação")).unwrap();
            assert!(matches!(next(&events), Event::Finished(..)), "{what}");
        }
    }

    #[test]
    fn while_closing_reads_are_skipped_and_writes_are_carried_out() {
        let store = store();
        let backend = TestBackend::new(store.clone(), FixedClock::at(AT), None);
        let (wake, _woken) = channel();
        let (tx, events) = channel();
        let tx = std::sync::Mutex::new(tx);
        let report: super::Report = Arc::new(move |ev| {
            let _ = tx.lock().unwrap().send(ev);
        });
        let closing = std::sync::atomic::AtomicBool::new(true);
        let backend = Arc::new(backend);
        let quick = super::Quick {
            deps: &backend,
            report: &report,
            turn: &std::sync::Mutex::new(()),
            wake,
            closing: &closing,
        };
        quick.run(1, Job::Reload);
        quick.run(2, Job::LoadSource(vec![]));
        quick.run(3, Job::CreateProject("água viva".into()));
        quick.run(
            4,
            Job::Send {
                text: "ao fechar: ação".into(),
                images: vec![],
            },
        );
        let got: Vec<&str> = events.try_iter().map(|e| name(&e)).collect();
        assert_eq!(
            got,
            ["Created", "Sidebar", "Done", "Captured", "Done"],
            "sem ler o chat nem a lista; o projeto e a nota, sim"
        );
        assert_eq!(block_on(store.messages_before(None, 10)).unwrap().len(), 1);
    }

    #[test]
    fn only_jobs_the_person_asked_for_report_done() {
        let r = rig();
        r.send("nota da migração");
        let first = r.captured().message.id;
        while r.events.recv_timeout(Duration::from_millis(300)).is_ok() {}
        r.worker.send(Job::LoadSource(vec![])).unwrap();
        r.worker.send(Job::RetryStalled).unwrap();
        r.worker.send(Job::Thumbs(vec!["0".repeat(64)])).unwrap();
        r.worker.send(Job::Reload).unwrap();
        r.worker.send(Job::LoadOlder(first)).unwrap();
        let asked = r.worker.send(Job::CreatePerson("João".into())).unwrap();
        let mut done = Vec::new();
        let mut older = false;
        while let Ok(ev) = r.events.recv_timeout(Duration::from_millis(300)) {
            match ev {
                Event::Done(seq) => done.push(seq),
                Event::Older(_) => older = true,
                _ => {}
            }
        }
        assert!(older, "as mais antigas foram lidas, sem erro");
        assert_eq!(
            done,
            [asked],
            "a lista de # e @, o pedido de 60 s, as miniaturas e recarregar não contam"
        );
    }

    #[test]
    fn the_model_found_is_reported_by_its_own_event() {
        let r = rig();
        loop {
            match r.events.recv_timeout(Duration::from_secs(5)) {
                Ok(Event::Model(p)) => {
                    assert_eq!(p.as_deref(), Some("claude"));
                    break;
                }
                Ok(_) => {}
                Err(_) => panic!("sem Model"),
            }
        }
    }

    /// Um trabalhador cuja procura do modelo (um `--version` demorado) espera o sinal `release`.
    fn slow_detection() -> (
        Worker,
        Receiver<Event>,
        Sender<()>,
        Sender<Reply>,
        Arc<MemStore>,
    ) {
        let (model, replies, _) = Scripted::new();
        let (release, gate) = channel();
        let store = store();
        let mut backend = TestBackend::new(store.clone(), FixedClock::at(AT), Some(model));
        backend.gate = Some(std::sync::Mutex::new(gate));
        let (tx, events) = channel();
        let (worker, events) = spawned(backend, tx, events);
        (worker, events, release, replies, store)
    }

    #[test]
    fn loading_and_storing_do_not_wait_for_the_model_to_be_found() {
        let (worker, events, release, replies, _store) = slow_detection();
        worker.send(Job::Reload).unwrap();
        assert!(matches!(next(&events), Event::Loaded(_)), "o chat primeiro");
        send(&worker, "guardada antes de achar o modelo: ação");
        let a = match next(&events) {
            Event::Captured(_, c) => c.message.id,
            ev => panic!("esperava Captured, veio {}", name(&ev)),
        };
        release.send(()).unwrap();
        assert!(matches!(next(&events), Event::Started(id) if id == a));
        replies.send(task("Ação")).unwrap();
        assert!(matches!(next(&events), Event::Finished(..)));
    }

    #[test]
    fn closing_writes_the_queued_notes_in_order() {
        let (worker, _events, release, _replies, store) = slow_detection();
        for text in ["primeira: ação", "segunda: migração", "terceira: água viva"] {
            send(&worker, text);
        }
        worker.close();
        let stored: Vec<String> = block_on(store.messages_before(None, 10))
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert_eq!(
            stored,
            ["primeira: ação", "segunda: migração", "terceira: água viva"]
        );
        drop(release);
    }

    #[test]
    fn answer_dismiss_undo_redo_and_purge_change_the_card() {
        let r = rig();
        r.send("no #api vamos trocar a auth");
        let a = r.captured().message.id;
        r.started();
        r.answer(Reply::Ok(reply(
            &[item("decision", "Auth via device flow", &[])],
            &[],
            Some(("Vale para notas também?", &["Sim", "Não"])),
        )));
        let asked = r.finished();
        assert_eq!(asked.state, MessageState::AwaitingAnswer);
        let q = asked.question.unwrap().id;
        r.worker
            .send(Job::Answer(q, "muda só em api".into()))
            .unwrap();
        assert_eq!(r.changed().state, MessageState::Waiting);
        r.started();
        r.answer(task("Auth via device flow em api"));
        assert_eq!(r.finished().state, MessageState::Structured);

        r.worker.send(Job::Undo(a)).unwrap();
        assert!(r.changed().undone);
        r.worker.send(Job::Redo(a)).unwrap();
        assert!(!r.changed().undone);
        r.worker.send(Job::Undo(a)).unwrap();
        r.changed();
        r.worker.send(Job::Undo(a)).unwrap();
        assert!(matches!(
            r.next(),
            Event::Failed(Some(_), JobError::Undo(_))
        ));

        r.send("outra pergunta");
        let b = r.captured().message.id;
        r.started();
        r.answer(Reply::Ok(reply(
            &[],
            &[],
            Some(("Em que projeto?", &["notas", "api"])),
        )));
        let q = r.finished().question.unwrap().id;
        r.worker.send(Job::Dismiss(q)).unwrap();
        assert_eq!(r.changed().state, MessageState::Structured);

        r.worker.send(Job::Purge(b)).unwrap();
        assert!(matches!(r.next(), Event::Removed(id) if id == b));
        assert!(block_on(r.store.message(b)).is_err());
    }

    #[test]
    fn undo_redo_and_purge_also_redraw_the_card_whose_decision_comes_back() {
        use ibid_core::state::Standing;
        let notes = crate::sample::Notes::new();
        notes.project("notas");
        let old = notes.note(
            "banco vai ser postgres #notas",
            Some(Ok(reply(
                &[item("decision", "Banco: Postgres", &["notas"])],
                &[],
                None,
            ))),
        );
        let new = notes.note(
            "mudamos pra sqlite #notas",
            Some(Ok(reply(
                &[item("decision", "Banco: SQLite", &["notas"])],
                &[("supersedes", 0, "k1")],
                None,
            ))),
        );
        let r = rig_on(notes.shared());
        let standing = |c: Card| (c.message.id, c.lines[0].standing);
        r.worker.send(Job::Undo(new)).unwrap();
        assert!(r.changed().undone);
        assert_eq!(standing(r.changed()), (old, Standing::Current));
        r.worker.send(Job::Redo(new)).unwrap();
        r.changed();
        assert!(matches!(standing(r.changed()), (id, Standing::SupersededBy(_)) if id == old));

        r.worker.send(Job::Preview(new)).unwrap();
        match r.next() {
            Event::Preview(id, p) => {
                assert_eq!(id, new);
                assert_eq!((p.items, p.images), (1, 0));
                assert_eq!(p.comes_back[0].text, "Banco: Postgres");
            }
            ev => panic!("esperava Preview, veio {}", name(&ev)),
        }
        r.worker.send(Job::Purge(new)).unwrap();
        assert!(matches!(r.next(), Event::Removed(id) if id == new));
        assert_eq!(standing(r.changed()), (old, Standing::Current));
    }

    #[test]
    fn purging_a_note_while_it_is_organized_is_not_an_error_and_the_queue_moves_on() {
        let r = rig();
        r.send("vai ser apagada enquanto organiza");
        let a = r.captured().message.id;
        assert_eq!(r.started(), a);
        r.send("a seguinte: migração");
        let b = r.captured().message.id;
        r.worker.send(Job::Purge(a)).unwrap();
        assert!(matches!(r.next(), Event::Removed(id) if id == a));
        r.answer(task("Apagada"));
        assert_eq!(r.started(), b, "sem Failed, a fila segue");
        r.answer(task("Migração"));
        let done = r.finished();
        assert_eq!(done.message.id, b);
        assert_eq!(done.state, MessageState::Structured);
        r.quiet(100);
    }

    #[test]
    fn create_project_and_person_report_created_or_why_not() {
        let r = rig();
        r.worker
            .send(Job::CreateProject("água viva".into()))
            .unwrap();
        assert!(matches!(r.next(), Event::Created(Offer::CreateProject(n)) if n == "água viva"));
        let taken = r
            .worker
            .send(Job::CreateProject("Água Viva".into()))
            .unwrap();
        assert!(matches!(
            r.next(),
            Event::Failed(Some(seq), JobError::Project(NameError::Taken)) if seq == taken
        ));
        r.worker.send(Job::CreatePerson("João".into())).unwrap();
        assert!(matches!(r.next(), Event::Created(Offer::CreatePerson(n)) if n == "João"));
        r.worker.send(Job::CreatePerson(" ".into())).unwrap();
        assert!(matches!(
            r.next(),
            Event::Failed(Some(_), JobError::Person(NameError::Empty))
        ));
    }

    #[test]
    fn load_older_brings_the_previous_page() {
        let store = store();
        let clock = FixedClock::at(AT);
        let ids: Vec<_> = (0..60)
            .map(|i| {
                clock.advance(1);
                block_on(capture(&*store, &clock, &format!("nota {i}: ação"), vec![])).unwrap()
            })
            .collect();
        // Organizadas antes: o trabalhador não tem nada a organizar ao começar.
        for id in &ids {
            block_on(store.set_message_state(*id, MessageState::Structured, clock.now())).unwrap();
        }
        let r = rig_on(store);
        r.worker.send(Job::LoadOlder(ids[10])).unwrap();
        match r.next() {
            Event::Older(cards) => {
                let got: Vec<_> = cards.iter().map(|c| c.message.id).collect();
                assert_eq!(got, ids[..10]);
            }
            ev => panic!("esperava Older, veio {}", name(&ev)),
        }
    }
}
