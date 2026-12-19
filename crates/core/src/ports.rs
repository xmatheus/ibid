#![allow(async_fn_in_trait)]

use crate::host::{HostItem, ItemRef, RepoRef};
use crate::ids::{ClaimId, DeviceId, EntityId, MessageId, QuestionId};
use crate::model::{
    AttachmentRef, Claim, Entity, EntityKind, Message, MessageState, Question, Relation, Retraction,
};
use crate::state::Standing;
use chrono::{DateTime, NaiveDate, Utc};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    #[error("not found")]
    NotFound,
    #[error("conflict")]
    Conflict,
    /// O banco foi criado por uma versão mais nova do programa.
    #[error("database made by a newer version ({found} > {supported})")]
    NewerVersion { found: u32, supported: u32 },
    /// O arquivo existe, não está vazio e não é um banco SQLite: nada foi tocado.
    #[error("not a database")]
    NotADatabase,
    #[error("backend: {0}")]
    Backend(String),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StructurerError {
    /// O programa respondeu que está sem login.
    #[error("logged out")]
    LoggedOut,
    /// O programa não conseguiu falar com o modelo pela rede.
    #[error("offline")]
    Offline,
    /// O programa não pôde ser rodado, ou não disse por que não respondeu.
    #[error("unavailable")]
    Unavailable,
    #[error("timeout")]
    Timeout,
    /// A chamada foi cortada por um `Cancel`: a pessoa cancelou ou a janela fechou.
    #[error("cancelled")]
    Cancelled,
    #[error("failed: {0}")]
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HostError {
    /// O `gh` está sem login (ou o token não vale mais).
    #[error("unavailable")]
    Unavailable,
    /// O `gh` foi achado, mas não pôde ser rodado.
    #[error("cannot run")]
    CannotRun,
    /// O repositório ou item não existe, ou a conta não tem acesso.
    #[error("not found")]
    NotFound,
    #[error("timeout")]
    Timeout,
    /// Não deu para falar com o GitHub (rede).
    #[error("offline")]
    Offline,
    #[error("rate limited")]
    RateLimited,
    /// A resposta é de outro repositório: o pedido mudou de nome. `now`: "dono/nome", minúsculas.
    #[error("renamed to {now}")]
    Renamed { now: String },
    /// O `gh` respondeu algo que não é o JSON esperado (ou grande demais).
    #[error("bad response")]
    BadResponse,
    /// A leitura foi cortada por um `Cancel` (a janela fechou).
    #[error("cancelled")]
    Cancelled,
    /// O próprio erro do `gh` (primeira linha do stderr, sem controles); pode ser vazio.
    #[error("failed: {0}")]
    Failed(String),
}

/// Aviso para cortar a chamada em curso de um adaptador (modelo ou `gh`). Só a bandeira: quem
/// roda o programa olha para ela enquanto espera e mata o grupo de processos que criou.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
    pub fn clear(&self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Tudo que uma estruturação grava, numa transação só.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructureBatch {
    pub message: MessageId,
    pub claims: Vec<Claim>,
    pub new_entities: Vec<Entity>,
    pub relations: Vec<Relation>,
    pub question: Option<Question>,
    /// Gravadas junto; só no lote com `answers` (os itens pendentes que a resposta substitui).
    pub retractions: Vec<Retraction>,
    /// Este lote completa a pergunta respondida: única forma de gravar de novo numa mensagem já organizada.
    pub answers: Option<QuestionId>,
    /// Próximo estado da mensagem, gravado (com `at`) na mesma transação.
    pub next: MessageState,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// `followed_up`: um lote com `answers` já completou esta pergunta. `at`: o instante gravado
    /// com a resolução.
    Answered {
        text: String,
        followed_up: bool,
        at: DateTime<Utc>,
    },
    Dismissed {
        at: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskedQuestion {
    pub question: Question,
    /// None = aberta.
    pub resolution: Option<Resolution>,
}

/// Quantas palavras da consulta um item precisa ter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    /// Alguma (candidatas para o modelo).
    Any,
    /// Todas (busca da pessoa).
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub claim: Claim,
    pub standing: Standing,
}

pub trait Clock {
    fn now(&self) -> DateTime<Utc>;
    /// A data no fuso do usuário naquele instante ("sexta" é a sexta dele, não a do UTC).
    fn local_date(&self, at: DateTime<Utc>) -> NaiveDate;
}

pub trait Structurer {
    async fn complete(&self, prompt: &str, images: &[Vec<u8>]) -> Result<String, StructurerError>;
    /// (provedor, modelo)
    fn identity(&self) -> (String, String);
    fn accepts_images(&self) -> bool;
}

pub trait Store {
    fn device(&self) -> DeviceId;
    async fn add_message(
        &self,
        m: &Message,
        attachments: &[(AttachmentRef, Vec<u8>)],
    ) -> Result<(), StoreError>;
    /// Bytes de um anexo; NotFound se nenhuma mensagem o guarda.
    async fn attachment(&self, sha256: &str) -> Result<Vec<u8>, StoreError>;
    async fn message(&self, id: MessageId) -> Result<Message, StoreError>;
    async fn message_state(&self, id: MessageId) -> Result<MessageState, StoreError>;
    /// Insere em message_status; vale o último registro gravado (ordem de gravação, não `at`):
    /// num aparelho, o último gravado é a verdade.
    async fn set_message_state(
        &self,
        id: MessageId,
        s: MessageState,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    async fn oldest_waiting(&self) -> Result<Option<Message>, StoreError>;
    /// As `limit` mensagens mais recentes por `sent_at`, da mais antiga para a mais nova (empate: ordem de gravação).
    async fn messages(&self, limit: usize) -> Result<Vec<Message>, StoreError> {
        self.messages_before(None, limit).await
    }
    /// As `limit` mensagens mais recentes anteriores a `before` (na ordem de `messages`; `None` = sem
    /// limite superior), da mais antiga para a mais nova. NotFound se `before` não existe.
    async fn messages_before(
        &self,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<Vec<Message>, StoreError>;
    /// Uma transação: grava tudo ou nada. Alvos desconhecidos (relação, entidade, retratação,
    /// pergunta de `answers`) dão NotFound. Conflict se: a mensagem já tem itens ou perguntas
    /// (salvo `answers` = pergunta dela, respondida e ainda não completada); um item ou a
    /// pergunta é de outra mensagem; uma entidade nova já existe (id ou nome) ou nenhum item do
    /// lote a cita; um id de
    /// retratação já existe ou se repete; o lote traz retratações sem `answers`. Alvo de
    /// retratação: gravado ou criado no mesmo lote. Com sucesso, `next` passa a ser o estado
    /// da mensagem; com erro, nada muda (nem o estado).
    async fn commit_batch(&self, b: &StructureBatch) -> Result<(), StoreError>;
    async fn add_entity(&self, e: &Entity) -> Result<(), StoreError>;
    /// Segue fusões, ignora maiúsculas.
    async fn entity_by_name(
        &self,
        kind: EntityKind,
        name: &str,
    ) -> Result<Option<Entity>, StoreError>;
    async fn entities(&self, kind: EntityKind) -> Result<Vec<Entity>, StoreError>;
    /// Por id; devolve a entidade mesmo fundida em outra, sem seguir a fusão. None se não existe.
    async fn entity(&self, id: EntityId) -> Result<Option<Entity>, StoreError>;
    async fn merge_entities(
        &self,
        from: EntityId,
        into: EntityId,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    /// Já resolvendo fusões.
    async fn claims_of_entity(&self, e: EntityId) -> Result<Vec<Claim>, StoreError>;
    /// Por id; None se não existe.
    async fn claim(&self, id: ClaimId) -> Result<Option<Claim>, StoreError>;
    async fn claims_of_message(&self, m: MessageId) -> Result<Vec<Claim>, StoreError>;
    async fn relations_touching(&self, claims: &[ClaimId]) -> Result<Vec<Relation>, StoreError>;
    async fn retractions(&self) -> Result<Vec<Retraction>, StoreError>;
    /// Uma transação: Conflict, sem gravar nada, se algum id já existe ou se repete na lista;
    /// NotFound se algum alvo não está gravado.
    async fn add_retractions(&self, rs: &[Retraction]) -> Result<(), StoreError>;
    /// Uma transação: grava o item novo e a relação. Fora de lote do modelo: a mensagem
    /// de `new` pode já estar organizada. NotFound se `relation.to`, `new.message` ou uma
    /// entidade de `new` não existe. Conflict se o id de `new` ou da relação já existe,
    /// `relation.from != new.id` ou `relation.kind` não é Supersedes. Se uma causa de NotFound
    /// coincide com uma de Conflict, vale NotFound. Erro: nada muda.
    async fn supersede_claim(&self, new: &Claim, relation: &Relation) -> Result<(), StoreError>;
    /// Conclusão à mão: uma relação `Concludes` do item para ele mesmo. NotFound se o item não
    /// existe; Conflict se `kind != Concludes`, `from != to` ou o id da relação já existe. Se uma
    /// causa de NotFound coincide com uma de Conflict, vale NotFound. Só inserção.
    async fn conclude_claim(&self, relation: &Relation) -> Result<(), StoreError>;
    /// Itens cujo texto tem as palavras da consulta (trechos de letras e dígitos) como prefixo
    /// de alguma palavra, sem caixa e sem acento: `Any` = basta uma, `All` = todas. Do gravado
    /// por último para o primeiro; no máximo `limit`. Consulta sem palavra: vazio.
    async fn search_text(
        &self,
        query: &str,
        mode: SearchMode,
        limit: usize,
    ) -> Result<Vec<Claim>, StoreError>;
    async fn question(&self, id: QuestionId) -> Result<Question, StoreError>;
    /// Perguntas sem resolução, da mensagem mais antiga para a mais nova.
    async fn open_questions(&self) -> Result<Vec<Question>, StoreError>;
    /// Todas as perguntas da mensagem, resolvidas ou não; vazio se não há (ou a mensagem não existe).
    async fn questions_of_message(&self, m: MessageId) -> Result<Vec<AskedQuestion>, StoreError>;
    /// Uma transação: grava a resolução (None = descartada), as retratações e o próximo estado
    /// da mensagem da pergunta. NotFound se a pergunta ou um alvo de retratação não existe;
    /// Conflict se já foi resolvida ou um id de retratação já existe ou se repete. Erro: nada muda.
    async fn resolve_question(
        &self,
        id: QuestionId,
        answer: Option<&str>,
        retractions: &[Retraction],
        next: MessageState,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    async fn setting(&self, key: &str) -> Result<Option<String>, StoreError>;
    async fn set_setting(
        &self,
        key: &str,
        value: &str,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    /// Única operação que apaga. Leva a mensagem, seus itens, relações, retratações e perguntas,
    /// e as pessoas e tópicos que só os itens dela citavam; projetos ficam. Fusões entre as
    /// entidades que ficam não se desfazem: se a apagada E estava fundida em T, quem apontava
    /// para E passa a apontar para T; se E era raiz, a fonte da fusão mais antiga em E vira a
    /// raiz e as outras fontes apontam para ela. O nome de E não fica em lugar nenhum. A própria Store apaga os bytes dos anexos que ficaram órfãos; os sha256
    /// deles voltam só como informação.
    async fn purge_message(
        &self,
        id: MessageId,
        at: DateTime<Utc>,
    ) -> Result<Vec<String>, StoreError>;
}

/// Leitura do GitHub (só leitura).
pub trait CodeHost {
    /// Repositórios a que a conta tem acesso (dela e das organizações), por atividade recente.
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError>;
    /// Issues e PRs abertos do repositório. NotFound se o repositório não existe ou não é visível.
    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError>;
    /// Um item, aberto ou não.
    async fn item(&self, at: &ItemRef) -> Result<HostItem, HostError>;
}

/// Ligações projeto↔repositório e cache de issues e PRs.
///
/// Regras:
/// - Nomes de repositório têm uma forma só, em minúsculas (`RepoRef` normaliza ao ler): o
///   que se grava e o que se devolve é sempre essa forma.
/// - "Última linha" é a última GRAVADA (ordem de inserção), nunca a de maior `at`.
/// - `repos_of_project`: sem repetição, na ordem da linha que hoje liga cada repositório (ligar
///   de novo após desligar leva o repositório ao fim; ligar o já ligado não grava e mantém o
///   lugar). Com o id de um projeto fundido, dá a mesma resposta que o projeto que sobrou;
///   `set_repo_link` com esse id age sobre o projeto que sobrou. Depois de uma fusão, vale a
///   última linha gravada entre as dos dois projetos para o repositório (o fundido ligou por
///   último: ligado; o que sobrou desligou por último: desligado).
/// - `linked_repos`: sem repetição, entre todos os projetos, na ordem da linha que hoje liga
///   cada par (projeto, repositório); um repositório ligado por vários projetos fica no lugar
///   do primeiro desses pares.
/// - `host_items`: `updated_at` decrescente; empate, número decrescente.
/// - `last_read`: vale a última gravação, mesmo com instante anterior.
pub trait Repos {
    /// Registro só de inserção; vale a última linha por (projeto, repositório). NotFound se o
    /// projeto não existe ou não é do tipo Project (ligar ou desligar). Ligar o já ligado (ou
    /// desligar o não ligado) é Ok e não grava.
    async fn set_repo_link(
        &self,
        project: EntityId,
        repo: &RepoRef,
        linked: bool,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    /// Repositórios ligados ao projeto (seguindo fusões de projeto), em ordem de ligação.
    async fn repos_of_project(&self, project: EntityId) -> Result<Vec<RepoRef>, StoreError>;
    /// Todos os repositórios ligados a algum projeto, sem repetição.
    async fn linked_repos(&self) -> Result<Vec<RepoRef>, StoreError>;
    /// Cache: grava ou sobrescreve por (repo, número). Uma transação.
    async fn put_host_items(&self, items: &[HostItem]) -> Result<(), StoreError>;
    /// Itens do repositório no cache, do atualizado por último para o primeiro.
    async fn host_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, StoreError>;
    async fn host_item(&self, at: &ItemRef) -> Result<Option<HostItem>, StoreError>;
    /// Quando o repositório foi lido pela última vez com sucesso; None = nunca.
    async fn last_read(&self, repo: &RepoRef) -> Result<Option<DateTime<Utc>>, StoreError>;
    async fn set_last_read(&self, repo: &RepoRef, at: DateTime<Utc>) -> Result<(), StoreError>;
}
