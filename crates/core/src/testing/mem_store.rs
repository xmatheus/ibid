use crate::host::{HostItem, ItemRef, RepoRef};
use crate::ids::{ClaimId, DeviceId, EntityId, MessageId, QuestionId, RetractionId};
use crate::model::{
    AttachmentRef, Claim, Entity, EntityKind, Message, MessageState, Question, Relation,
    RelationKind, Retraction, RetractionTarget,
};
use crate::ports::{
    AskedQuestion, Repos, Resolution, SearchMode, Store, StoreError, StructureBatch,
};
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

/// `Store` em memória, para testes. Só acrescenta, exceto em `purge_message`.
#[derive(Debug)]
pub struct MemStore {
    device: DeviceId,
    db: Mutex<Db>,
    /// Quantas das próximas `oldest_waiting` falham: um banco que não respondeu.
    queue_failures: AtomicUsize,
    /// Quantos dos próximos `commit_batch` falham: o banco não guardou o que o modelo respondeu.
    commit_failures: AtomicUsize,
    /// Quantos dos próximos `add_message` falham: a nota não foi guardada.
    message_failures: AtomicUsize,
    /// Quantas vezes `repos_of_project` foi chamada.
    repo_reads: AtomicUsize,
    /// Quantos dos próximos `set_setting` falham: o banco não guardou um ajuste.
    setting_failures: AtomicUsize,
}

#[derive(Debug, Default)]
struct Db {
    messages: Vec<Message>,
    blobs: HashMap<String, Vec<u8>>,
    status: Vec<(MessageId, MessageState, DateTime<Utc>)>,
    claims: Vec<Claim>,
    entities: Vec<Entity>,
    merges: Vec<(EntityId, EntityId)>,
    relations: Vec<Relation>,
    retractions: Vec<Retraction>,
    questions: Vec<Question>,
    answers: Vec<(QuestionId, Option<String>, DateTime<Utc>)>,
    /// Perguntas já completadas por um lote com `answers`.
    followups: Vec<QuestionId>,
    settings: Vec<(String, String, DateTime<Utc>)>,
    /// Registro só de inserção: (projeto, repositório, ligado?).
    repo_links: Vec<(EntityId, RepoRef, bool)>,
    host_items: HashMap<ItemRef, HostItem>,
    last_reads: HashMap<RepoRef, DateTime<Utc>>,
}

impl MemStore {
    pub fn new(device: DeviceId) -> Self {
        Self {
            device,
            db: Mutex::new(Db::default()),
            queue_failures: AtomicUsize::new(0),
            commit_failures: AtomicUsize::new(0),
            message_failures: AtomicUsize::new(0),
            repo_reads: AtomicUsize::new(0),
            setting_failures: AtomicUsize::new(0),
        }
    }

    /// As próximas `times` leituras da fila (`oldest_waiting`) devolvem `StoreError::Backend`.
    pub fn fail_queue(&self, times: usize) {
        self.queue_failures.store(times, Ordering::SeqCst);
    }

    /// Os próximos `times` `commit_batch` devolvem `StoreError::Backend`.
    pub fn fail_commits(&self, times: usize) {
        self.commit_failures.store(times, Ordering::SeqCst);
    }

    /// Os próximos `times` `add_message` devolvem `StoreError::Backend`, sem gravar.
    pub fn fail_messages(&self, times: usize) {
        self.message_failures.store(times, Ordering::SeqCst);
    }

    /// Os próximos `times` `set_setting` devolvem `StoreError::Backend`, sem gravar.
    pub fn fail_settings(&self, times: usize) {
        self.setting_failures.store(times, Ordering::SeqCst);
    }

    /// Quantas vezes `repos_of_project` foi chamada até agora.
    pub fn repo_reads(&self) -> usize {
        self.repo_reads.load(Ordering::SeqCst)
    }

    fn db(&self) -> MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Db {
    fn message(&self, id: MessageId) -> Result<&Message, StoreError> {
        self.messages
            .iter()
            .find(|m| m.id == id)
            .ok_or(StoreError::NotFound)
    }

    /// O último registro gravado vale (ordem de inserção, não `at`).
    fn state(&self, id: MessageId) -> MessageState {
        self.status
            .iter()
            .rfind(|(m, ..)| *m == id)
            .map_or(MessageState::Waiting, |(_, s, _)| *s)
    }

    /// Mesmo id, ou mesmo tipo e nome sem caixa.
    fn entity_taken(&self, e: &Entity) -> bool {
        let name = e.name.to_lowercase();
        self.entities
            .iter()
            .any(|x| x.id == e.id || (x.kind == e.kind && x.name.to_lowercase() == name))
    }

    /// A cadeia de fusões a partir de `id`, ele incluso; para ao revisitar (defesa contra ciclo).
    fn chain(&self, mut id: EntityId) -> Vec<EntityId> {
        let mut seen = vec![id];
        while let Some(&(_, into)) = self.merges.iter().rev().find(|(from, _)| *from == id) {
            if seen.contains(&into) {
                break;
            }
            seen.push(into);
            id = into;
        }
        seen
    }

    /// Regra única das retratações: Conflict se um id já existe ou se repete na lista;
    /// NotFound se um alvo não está gravado nem é criado no mesmo `batch`.
    fn check_retractions(
        &self,
        rs: &[Retraction],
        batch: Option<&StructureBatch>,
    ) -> Result<(), StoreError> {
        let taken = rs.iter().enumerate().any(|(i, r)| {
            rs[..i].iter().any(|x| x.id == r.id) || self.retractions.iter().any(|x| x.id == r.id)
        });
        if taken {
            return Err(StoreError::Conflict);
        }
        let in_batch = |f: &dyn Fn(&StructureBatch) -> bool| batch.is_some_and(f);
        let known = |t: RetractionTarget| match t {
            RetractionTarget::Claim(id) => {
                self.claims.iter().any(|c| c.id == id)
                    || in_batch(&|b| b.claims.iter().any(|c| c.id == id))
            }
            RetractionTarget::Relation(id) => {
                self.relations.iter().any(|r| r.id == id)
                    || in_batch(&|b| b.relations.iter().any(|r| r.id == id))
            }
            RetractionTarget::Retraction(id) => {
                self.retractions.iter().any(|r| r.id == id)
                    || in_batch(&|b| b.retractions.iter().any(|r| r.id == id))
            }
        };
        if rs.iter().all(|r| known(r.target)) {
            Ok(())
        } else {
            Err(StoreError::NotFound)
        }
    }

    /// Apaga a entidade sem desfazer fusões entre as que ficam: se ela estava fundida em T,
    /// quem apontava para ela passa a apontar para T; se era raiz, a fonte da fusão mais
    /// antiga vira a raiz e as outras fontes apontam para ela.
    fn drop_entity(&mut self, e: EntityId) {
        // Só a última fusão de cada um vale.
        let last = |from: EntityId| self.merges.iter().rposition(|(f, _)| *f == from);
        let target = last(e).map(|i| self.merges[i].1);
        let sources: Vec<EntityId> = self
            .merges
            .iter()
            .enumerate()
            .filter(|&(i, &(f, into))| into == e && last(f) == Some(i))
            .map(|(_, &(f, _))| f)
            .collect();
        self.merges.retain(|&(f, into)| f != e && into != e);
        let (root, rest) = match (target, sources.split_first()) {
            (Some(t), _) => (t, &sources[..]),
            (None, Some((&first, rest))) => {
                // A nova raiz não aponta para ninguém (nem por fusões antigas, já vencidas).
                self.merges.retain(|&(f, _)| f != first);
                (first, rest)
            }
            (None, None) => (e, &[][..]),
        };
        for &x in rest {
            self.merges.push((x, root));
        }
        self.entities.retain(|x| x.id != e);
    }

    /// Repositórios hoje ligados, em ordem da linha que os ligou; vale a última linha por
    /// (projeto fundido, repositório). `only` limita a um projeto (já resolvido).
    fn linked(&self, only: Option<EntityId>) -> Vec<RepoRef> {
        let mut out: Vec<(EntityId, RepoRef, bool)> = Vec::new();
        for (p, repo, on) in &self.repo_links {
            let p = self.resolve(*p);
            if only.is_some_and(|o| o != p) {
                continue;
            }
            // A posição é a da última linha do par.
            out.retain(|(q, r, _)| !(*q == p && r == repo));
            out.push((p, repo.clone(), *on));
        }
        let mut seen = HashSet::new();
        out.into_iter()
            .filter(|(.., on)| *on)
            .filter_map(|(_, r, _)| seen.insert(r.clone()).then_some(r))
            .collect()
    }

    fn resolve(&self, id: EntityId) -> EntityId {
        *self.chain(id).last().unwrap_or(&id)
    }
}

/// Palavras = trechos alfanuméricos do texto dobrado.
fn words(s: &str) -> Vec<String> {
    crate::fold::fold(s)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

impl Store for MemStore {
    fn device(&self) -> DeviceId {
        self.device
    }

    async fn add_message(
        &self,
        m: &Message,
        attachments: &[(AttachmentRef, Vec<u8>)],
    ) -> Result<(), StoreError> {
        let left = self.message_failures.load(Ordering::SeqCst);
        if left > 0 {
            self.message_failures.store(left - 1, Ordering::SeqCst);
            return Err(StoreError::Backend("banco de teste fora do ar".into()));
        }
        let mut db = self.db();
        if db.message(m.id).is_ok() {
            return Err(StoreError::Conflict);
        }
        // Anexo citado precisa dos bytes: agora ou de uma mensagem anterior.
        let has_bytes = |sha: &str| {
            db.blobs.contains_key(sha) || attachments.iter().any(|(a, _)| a.sha256 == sha)
        };
        if !m.attachments.iter().all(|a| has_bytes(&a.sha256)) {
            return Err(StoreError::NotFound);
        }
        for (a, bytes) in attachments {
            db.blobs.insert(a.sha256.clone(), bytes.clone());
        }
        db.messages.push(m.clone());
        Ok(())
    }

    async fn attachment(&self, sha256: &str) -> Result<Vec<u8>, StoreError> {
        self.db()
            .blobs
            .get(sha256)
            .cloned()
            .ok_or(StoreError::NotFound)
    }

    async fn open_questions(&self) -> Result<Vec<Question>, StoreError> {
        let db = self.db();
        let mut open: Vec<Question> = db
            .questions
            .iter()
            .filter(|q| !db.answers.iter().any(|(a, ..)| *a == q.id))
            .cloned()
            .collect();
        // Estável: no empate de envio, fica a ordem de gravação.
        open.sort_by_key(|q| db.message(q.message).map(|m| m.sent_at).ok());
        Ok(open)
    }

    async fn message(&self, id: MessageId) -> Result<Message, StoreError> {
        self.db().message(id).cloned()
    }

    async fn message_state(&self, id: MessageId) -> Result<MessageState, StoreError> {
        let db = self.db();
        db.message(id)?;
        Ok(db.state(id))
    }

    async fn set_message_state(
        &self,
        id: MessageId,
        s: MessageState,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let mut db = self.db();
        db.message(id)?;
        db.status.push((id, s, at));
        Ok(())
    }

    async fn oldest_waiting(&self) -> Result<Option<Message>, StoreError> {
        let left = self.queue_failures.load(Ordering::SeqCst);
        if left > 0 {
            self.queue_failures.store(left - 1, Ordering::SeqCst);
            return Err(StoreError::Backend("banco de teste fora do ar".into()));
        }
        let db = self.db();
        // min_by_key devolve o primeiro no empate: ordem de inserção.
        Ok(db
            .messages
            .iter()
            .filter(|m| db.state(m.id) == MessageState::Waiting)
            .min_by_key(|m| m.sent_at)
            .cloned())
    }

    async fn messages_before(
        &self,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<Vec<Message>, StoreError> {
        let mut all = self.db().messages.clone();
        all.sort_by_key(|m| m.sent_at); // estável: empate fica na ordem de gravação
        if let Some(b) = before {
            let at = all
                .iter()
                .position(|m| m.id == b)
                .ok_or(StoreError::NotFound)?;
            all.truncate(at);
        }
        let skip = all.len().saturating_sub(limit);
        Ok(all.split_off(skip))
    }

    async fn commit_batch(&self, b: &StructureBatch) -> Result<(), StoreError> {
        let left = self.commit_failures.load(Ordering::SeqCst);
        if left > 0 {
            self.commit_failures.store(left - 1, Ordering::SeqCst);
            return Err(StoreError::Backend("banco de teste fora do ar".into()));
        }
        let mut db = self.db();
        db.message(b.message)?;
        let structured = db.claims.iter().any(|c| c.message == b.message)
            || db.questions.iter().any(|q| q.message == b.message);
        let allowed = match b.answers {
            // Lote comum não retrata: retratações só no complemento de uma resposta.
            None => !structured && b.retractions.is_empty(),
            Some(q) => {
                let asked = db
                    .questions
                    .iter()
                    .find(|x| x.id == q)
                    .ok_or(StoreError::NotFound)?;
                asked.message == b.message
                    && db
                        .answers
                        .iter()
                        .any(|(a, text, _)| *a == q && text.is_some())
                    && !db.followups.contains(&q)
            }
        };
        let foreign = b.claims.iter().any(|c| c.message != b.message)
            || b.question.iter().any(|q| q.message != b.message);
        // Entidade nova que nenhum item do lote cita não tem razão de existir.
        let uncited = b
            .new_entities
            .iter()
            .any(|e| !b.claims.iter().any(|c| c.entities.contains(&e.id)));
        if !allowed || foreign || uncited || b.new_entities.iter().any(|e| db.entity_taken(e)) {
            return Err(StoreError::Conflict);
        }
        db.check_retractions(&b.retractions, Some(b))?;
        let known_claim = |id: ClaimId| {
            b.claims.iter().any(|c| c.id == id) || db.claims.iter().any(|c| c.id == id)
        };
        let known_entity = |id: EntityId| {
            b.new_entities.iter().any(|e| e.id == id) || db.entities.iter().any(|e| e.id == id)
        };
        // Valida tudo antes de gravar qualquer coisa: tudo ou nada.
        if !b
            .relations
            .iter()
            .all(|r| known_claim(r.from) && known_claim(r.to))
            || !b
                .claims
                .iter()
                .flat_map(|c| &c.entities)
                .all(|&e| known_entity(e))
        {
            return Err(StoreError::NotFound);
        }
        // Id de item ou de relação repetido no lote, ou já gravado.
        let repeated = b.claims.iter().enumerate().any(|(i, c)| {
            b.claims[..i].iter().any(|x| x.id == c.id) || db.claims.iter().any(|x| x.id == c.id)
        }) || b.relations.iter().enumerate().any(|(i, r)| {
            b.relations[..i].iter().any(|x| x.id == r.id)
                || db.relations.iter().any(|x| x.id == r.id)
        });
        if repeated {
            return Err(StoreError::Conflict);
        }
        db.entities.extend(b.new_entities.iter().cloned());
        db.claims.extend(b.claims.iter().cloned());
        db.relations.extend(b.relations.iter().cloned());
        db.questions.extend(b.question.iter().cloned());
        db.retractions.extend(b.retractions.iter().cloned());
        db.followups.extend(b.answers);
        db.status.push((b.message, b.next, b.at));
        Ok(())
    }

    async fn add_entity(&self, e: &Entity) -> Result<(), StoreError> {
        let mut db = self.db();
        if db.entity_taken(e) {
            return Err(StoreError::Conflict);
        }
        db.entities.push(e.clone());
        Ok(())
    }

    async fn entity_by_name(
        &self,
        kind: EntityKind,
        name: &str,
    ) -> Result<Option<Entity>, StoreError> {
        let db = self.db();
        let name = name.to_lowercase();
        let Some(found) = db
            .entities
            .iter()
            .find(|e| e.kind == kind && e.name.to_lowercase() == name)
        else {
            return Ok(None);
        };
        let id = db.resolve(found.id);
        Ok(db.entities.iter().find(|e| e.id == id).cloned())
    }

    /// Sem as que foram fundidas em outra.
    async fn entities(&self, kind: EntityKind) -> Result<Vec<Entity>, StoreError> {
        let db = self.db();
        Ok(db
            .entities
            .iter()
            .filter(|e| e.kind == kind && db.resolve(e.id) == e.id)
            .cloned()
            .collect())
    }

    async fn entity(&self, id: EntityId) -> Result<Option<Entity>, StoreError> {
        Ok(self.db().entities.iter().find(|e| e.id == id).cloned())
    }

    async fn claim(&self, id: ClaimId) -> Result<Option<Claim>, StoreError> {
        Ok(self.db().claims.iter().find(|c| c.id == id).cloned())
    }

    async fn supersede_claim(&self, new: &Claim, relation: &Relation) -> Result<(), StoreError> {
        let mut db = self.db();
        let known = db.claims.iter().any(|c| c.id == relation.to)
            && db.message(new.message).is_ok()
            && new
                .entities
                .iter()
                .all(|e| db.entities.iter().any(|x| x.id == *e));
        if !known {
            return Err(StoreError::NotFound);
        }
        if db.claims.iter().any(|c| c.id == new.id)
            || db.relations.iter().any(|r| r.id == relation.id)
            || relation.from != new.id
            || relation.kind != RelationKind::Supersedes
        {
            return Err(StoreError::Conflict);
        }
        db.claims.push(new.clone());
        db.relations.push(relation.clone());
        Ok(())
    }

    async fn conclude_claim(&self, relation: &Relation) -> Result<(), StoreError> {
        let mut db = self.db();
        if !db.claims.iter().any(|c| c.id == relation.to) || db.message(relation.message).is_err() {
            return Err(StoreError::NotFound);
        }
        if relation.kind != RelationKind::Concludes
            || relation.from != relation.to
            || db.relations.iter().any(|r| r.id == relation.id)
        {
            return Err(StoreError::Conflict);
        }
        db.relations.push(relation.clone());
        Ok(())
    }

    async fn merge_entities(
        &self,
        from: EntityId,
        into: EntityId,
        _at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let mut db = self.db();
        for id in [from, into] {
            if !db.entities.iter().any(|e| e.id == id) {
                return Err(StoreError::NotFound);
            }
        }
        // Ciclo: a cadeia a partir de `into` já chega em `from` (inclui from == into).
        if db.chain(into).contains(&from) {
            return Err(StoreError::Conflict);
        }
        db.merges.push((from, into));
        Ok(())
    }

    async fn claims_of_entity(&self, e: EntityId) -> Result<Vec<Claim>, StoreError> {
        let db = self.db();
        let target = db.resolve(e);
        Ok(db
            .claims
            .iter()
            .filter(|c| c.entities.iter().any(|&x| db.resolve(x) == target))
            .cloned()
            .collect())
    }

    async fn claims_of_message(&self, m: MessageId) -> Result<Vec<Claim>, StoreError> {
        Ok(self
            .db()
            .claims
            .iter()
            .filter(|c| c.message == m)
            .cloned()
            .collect())
    }

    async fn relations_touching(&self, claims: &[ClaimId]) -> Result<Vec<Relation>, StoreError> {
        Ok(self
            .db()
            .relations
            .iter()
            .filter(|r| claims.contains(&r.from) || claims.contains(&r.to))
            .cloned()
            .collect())
    }

    async fn retractions(&self) -> Result<Vec<Retraction>, StoreError> {
        Ok(self.db().retractions.clone())
    }

    async fn add_retractions(&self, rs: &[Retraction]) -> Result<(), StoreError> {
        let mut db = self.db();
        db.check_retractions(rs, None)?;
        db.retractions.extend(rs.iter().cloned());
        Ok(())
    }

    async fn search_text(
        &self,
        query: &str,
        mode: SearchMode,
        limit: usize,
    ) -> Result<Vec<Claim>, StoreError> {
        let terms = words(query);
        if terms.is_empty() {
            return Ok(vec![]);
        }
        Ok(self
            .db()
            .claims
            .iter()
            .rev()
            .filter(|c| {
                let ws = words(&c.text);
                let has = |t: &String| ws.iter().any(|w| w.starts_with(t.as_str()));
                match mode {
                    SearchMode::Any => terms.iter().any(has),
                    SearchMode::All => terms.iter().all(has),
                }
            })
            .take(limit)
            .cloned()
            .collect())
    }

    async fn question(&self, id: QuestionId) -> Result<Question, StoreError> {
        self.db()
            .questions
            .iter()
            .find(|q| q.id == id)
            .cloned()
            .ok_or(StoreError::NotFound)
    }

    async fn questions_of_message(&self, m: MessageId) -> Result<Vec<AskedQuestion>, StoreError> {
        let db = self.db();
        Ok(db
            .questions
            .iter()
            .filter(|q| q.message == m)
            .map(|q| AskedQuestion {
                question: q.clone(),
                resolution: db
                    .answers
                    .iter()
                    .find(|(a, ..)| *a == q.id)
                    .map(|(_, text, at)| match text {
                        Some(text) => Resolution::Answered {
                            text: text.clone(),
                            followed_up: db.followups.contains(&q.id),
                            at: *at,
                        },
                        None => Resolution::Dismissed { at: *at },
                    }),
            })
            .collect())
    }

    async fn resolve_question(
        &self,
        id: QuestionId,
        answer: Option<&str>,
        retractions: &[Retraction],
        next: MessageState,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let mut db = self.db();
        let message = db
            .questions
            .iter()
            .find(|q| q.id == id)
            .ok_or(StoreError::NotFound)?
            .message;
        if db.answers.iter().any(|(q, ..)| *q == id) {
            return Err(StoreError::Conflict);
        }
        db.check_retractions(retractions, None)?;
        db.answers.push((id, answer.map(str::to_owned), at));
        db.retractions.extend(retractions.iter().cloned());
        db.status.push((message, next, at));
        Ok(())
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .db()
            .settings
            .iter()
            .filter(|(k, ..)| k == key)
            .max_by_key(|(.., at)| *at)
            .map(|(_, v, _)| v.clone()))
    }

    async fn set_setting(
        &self,
        key: &str,
        value: &str,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let left = self.setting_failures.load(Ordering::SeqCst);
        if left > 0 {
            self.setting_failures.store(left - 1, Ordering::SeqCst);
            return Err(StoreError::Backend("o banco não guardou o ajuste".into()));
        }
        self.db()
            .settings
            .push((key.to_owned(), value.to_owned(), at));
        Ok(())
    }

    async fn purge_message(
        &self,
        id: MessageId,
        _at: DateTime<Utc>,
    ) -> Result<Vec<String>, StoreError> {
        let mut db = self.db();
        let gone = db.message(id)?.clone();
        db.messages.retain(|m| m.id != id);
        db.status.retain(|(m, ..)| *m != id);

        let claims: HashSet<ClaimId> = db
            .claims
            .iter()
            .filter(|c| c.message == id)
            .map(|c| c.id)
            .collect();
        let cited: HashSet<EntityId> = db
            .claims
            .iter()
            .filter(|c| c.message == id)
            .flat_map(|c| c.entities.iter().copied())
            .collect();
        db.claims.retain(|c| c.message != id);
        // Pessoas, tópicos, issues e PRs citados só pelos itens apagados vão junto; projetos nunca.
        let mut alone: Vec<EntityId> = db
            .entities
            .iter()
            .filter(|e| {
                cited.contains(&e.id)
                    && e.kind != EntityKind::Project
                    && !db.claims.iter().any(|c| c.entities.contains(&e.id))
            })
            .map(|e| e.id)
            .collect();
        alone.sort();
        for e in alone {
            db.drop_entity(e);
        }
        let mut relations = HashSet::new();
        db.relations.retain(|r| {
            let touches = r.message == id || claims.contains(&r.from) || claims.contains(&r.to);
            if touches {
                relations.insert(r.id);
            }
            !touches
        });
        // Em cascata: some também a retratação que mirava outra retratação apagada.
        let mut retractions: HashSet<RetractionId> = HashSet::new();
        loop {
            let before = retractions.len();
            for r in &db.retractions {
                let dangling = match r.target {
                    RetractionTarget::Claim(c) => claims.contains(&c),
                    RetractionTarget::Relation(x) => relations.contains(&x),
                    RetractionTarget::Retraction(x) => retractions.contains(&x),
                };
                if dangling {
                    retractions.insert(r.id);
                }
            }
            if retractions.len() == before {
                break;
            }
        }
        db.retractions.retain(|r| !retractions.contains(&r.id));

        let questions: HashSet<QuestionId> = db
            .questions
            .iter()
            .filter(|q| q.message == id)
            .map(|q| q.id)
            .collect();
        db.questions.retain(|q| q.message != id);
        db.answers.retain(|(q, ..)| !questions.contains(q));
        db.followups.retain(|q| !questions.contains(q));

        let mut orphans: Vec<String> = Vec::new();
        for a in &gone.attachments {
            let used = db
                .messages
                .iter()
                .any(|m| m.attachments.iter().any(|x| x.sha256 == a.sha256));
            if !used && !orphans.contains(&a.sha256) {
                orphans.push(a.sha256.clone());
            }
        }
        for h in &orphans {
            db.blobs.remove(h);
        }
        Ok(orphans)
    }
}

impl Repos for MemStore {
    async fn set_repo_link(
        &self,
        project: EntityId,
        repo: &RepoRef,
        linked: bool,
        _at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let mut db = self.db();
        if !db
            .entities
            .iter()
            .any(|e| e.id == project && e.kind == EntityKind::Project)
        {
            return Err(StoreError::NotFound);
        }
        let target = db.resolve(project);
        if db.linked(Some(target)).contains(repo) != linked {
            db.repo_links.push((project, repo.clone(), linked));
        }
        Ok(())
    }

    async fn repos_of_project(&self, project: EntityId) -> Result<Vec<RepoRef>, StoreError> {
        self.repo_reads.fetch_add(1, Ordering::SeqCst);
        let db = self.db();
        Ok(db.linked(Some(db.resolve(project))))
    }

    async fn linked_repos(&self) -> Result<Vec<RepoRef>, StoreError> {
        Ok(self.db().linked(None))
    }

    async fn put_host_items(&self, items: &[HostItem]) -> Result<(), StoreError> {
        let mut db = self.db();
        for i in items {
            db.host_items.insert(i.at.clone(), i.clone());
        }
        Ok(())
    }

    async fn host_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, StoreError> {
        let mut v: Vec<HostItem> = self
            .db()
            .host_items
            .values()
            .filter(|i| i.at.repo == *repo)
            .cloned()
            .collect();
        v.sort_by_key(|a| std::cmp::Reverse((a.updated_at, a.at.number)));
        Ok(v)
    }

    async fn host_item(&self, at: &ItemRef) -> Result<Option<HostItem>, StoreError> {
        Ok(self.db().host_items.get(at).cloned())
    }

    async fn last_read(&self, repo: &RepoRef) -> Result<Option<DateTime<Utc>>, StoreError> {
        Ok(self.db().last_reads.get(repo).copied())
    }

    async fn set_last_read(&self, repo: &RepoRef, at: DateTime<Utc>) -> Result<(), StoreError> {
        self.db().last_reads.insert(repo.clone(), at);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store_contract;

    #[test]
    fn mem_store_passes_contract() {
        store_contract(|| MemStore::new(DeviceId::new(Utc::now())));
    }

    #[test]
    fn mem_store_is_send_and_sync() {
        fn check<T: Send + Sync>() {}
        check::<MemStore>();
    }

    #[test]
    fn words_fold_accents_and_split_on_symbols() {
        assert_eq!(
            words("Ação, NÃO é só #migração!"),
            ["acao", "nao", "e", "so", "migracao"]
        );
        assert!(words("\"*  ++").is_empty());
    }
}
