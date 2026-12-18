use crate::ids::{ClaimId, DeviceId, EntityId, MessageId, QuestionId, RetractionId};
use crate::model::{
    AttachmentRef, Claim, Entity, EntityKind, Message, MessageState, Question, Relation,
    Retraction, RetractionTarget,
};
use crate::ports::{Store, StoreError, StructureBatch};
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};

/// `Store` em memória, para testes. Só acrescenta, exceto em `purge_message`.
#[derive(Debug)]
pub struct MemStore {
    device: DeviceId,
    db: Mutex<Db>,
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
    settings: Vec<(String, String, DateTime<Utc>)>,
}

impl MemStore {
    pub fn new(device: DeviceId) -> Self {
        Self {
            device,
            db: Mutex::new(Db::default()),
        }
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

    /// Último registro vale; empate no instante, o inserido por último.
    fn state(&self, id: MessageId) -> MessageState {
        self.status
            .iter()
            .filter(|(m, ..)| *m == id)
            .max_by_key(|(.., at)| *at)
            .map_or(MessageState::Waiting, |(_, s, _)| *s)
    }

    /// Segue fusões até o fim; para ao revisitar (ciclo).
    fn resolve(&self, mut id: EntityId) -> EntityId {
        let mut seen = HashSet::from([id]);
        while let Some(&(_, into)) = self.merges.iter().rev().find(|(from, _)| *from == id) {
            if !seen.insert(into) {
                break;
            }
            id = into;
        }
        id
    }
}

/// Minúsculas e sem acento; palavras = trechos alfanuméricos.
fn words(s: &str) -> Vec<String> {
    let folded: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect();
    folded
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
        let mut db = self.db();
        if db.message(m.id).is_ok() {
            return Err(StoreError::Conflict);
        }
        for (a, bytes) in attachments {
            db.blobs.insert(a.sha256.clone(), bytes.clone());
        }
        db.messages.push(m.clone());
        Ok(())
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
        let db = self.db();
        // min_by_key devolve o primeiro no empate: ordem de inserção.
        Ok(db
            .messages
            .iter()
            .filter(|m| db.state(m.id) == MessageState::Waiting)
            .min_by_key(|m| m.sent_at)
            .cloned())
    }

    async fn commit_batch(&self, b: &StructureBatch) -> Result<(), StoreError> {
        let mut db = self.db();
        db.message(b.message)?;
        if db.claims.iter().any(|c| c.message == b.message) {
            return Err(StoreError::Conflict);
        }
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
        db.entities.extend(b.new_entities.iter().cloned());
        db.claims.extend(b.claims.iter().cloned());
        db.relations.extend(b.relations.iter().cloned());
        db.questions.extend(b.question.iter().cloned());
        Ok(())
    }

    async fn add_entity(&self, e: &Entity) -> Result<(), StoreError> {
        let mut db = self.db();
        if db.entities.iter().any(|x| x.id == e.id) {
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

    async fn add_retraction(&self, r: &Retraction) -> Result<(), StoreError> {
        self.db().retractions.push(r.clone());
        Ok(())
    }

    async fn search_text(&self, query: &str, limit: usize) -> Result<Vec<Claim>, StoreError> {
        let terms = words(query);
        if terms.is_empty() {
            return Ok(vec![]);
        }
        Ok(self
            .db()
            .claims
            .iter()
            .filter(|c| {
                let ws = words(&c.text);
                terms.iter().any(|t| ws.iter().any(|w| w.starts_with(t)))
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

    async fn resolve_question(
        &self,
        id: QuestionId,
        answer: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let mut db = self.db();
        if !db.questions.iter().any(|q| q.id == id) {
            return Err(StoreError::NotFound);
        }
        db.answers.push((id, answer.map(str::to_owned), at));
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
        db.claims.retain(|c| c.message != id);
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
