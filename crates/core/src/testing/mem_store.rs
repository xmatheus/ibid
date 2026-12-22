use crate::history::DayCount;
use crate::host::{Capped, HostItem, ItemRef, RepoRef, TitleStats, rank_host_items};
use crate::ids::{ClaimId, DeviceId, EntityId, MessageId, QuestionId, RelationId, RetractionId};
use crate::model::{
    AttachmentRef, Claim, Entity, EntityKind, Message, MessageState, ProjectColor, Question,
    Relation, RelationKind, Retraction, RetractionTarget,
};
use crate::ports::{
    AskedQuestion, Repos, Resolution, SearchMode, Since, Store, StoreError, StructureBatch,
};
use chrono::{DateTime, FixedOffset, Utc};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

/// In-memory `Store`, for tests. Append-only, except in `purge_message`.
#[derive(Debug)]
pub struct MemStore {
    device: DeviceId,
    db: Mutex<Db>,
    /// How many of the next `oldest_waiting` calls fail: a database that did not respond.
    queue_failures: AtomicUsize,
    /// How many of the next `commit_batch` calls fail: the database did not store what the model
    /// answered.
    commit_failures: AtomicUsize,
    /// How many of the next `add_message` calls fail: the note was not stored.
    message_failures: AtomicUsize,
    /// How many times `repos_of_project` was called.
    repo_reads: AtomicUsize,
    /// How many of the next `set_setting` calls fail: the database did not store a setting.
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
    /// Questions already completed by a batch with `answers`.
    followups: Vec<QuestionId>,
    settings: Vec<(String, String, DateTime<Utc>)>,
    /// Insert-only log: (project, repository, linked?).
    repo_links: Vec<(EntityId, RepoRef, bool)>,
    repo_accounts: HashMap<RepoRef, Option<String>>,
    /// Insert-only log: (project, colour).
    colors: Vec<(EntityId, ProjectColor)>,
    /// Insert-only log: (project, name).
    names: Vec<(EntityId, String)>,
    /// Insert-only log: (project, excluded?, at).
    exclusions: Vec<(EntityId, bool, DateTime<Utc>)>,
    host_items: HashMap<ItemRef, HostItem>,
    last_reads: HashMap<RepoRef, DateTime<Utc>>,
    read_caps: HashMap<RepoRef, Capped>,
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

    /// The next `times` reads of the queue (`oldest_waiting`) return `StoreError::Backend`.
    pub fn fail_queue(&self, times: usize) {
        self.queue_failures.store(times, Ordering::SeqCst);
    }

    /// The next `times` `commit_batch` calls return `StoreError::Backend`.
    pub fn fail_commits(&self, times: usize) {
        self.commit_failures.store(times, Ordering::SeqCst);
    }

    /// The next `times` `add_message` calls return `StoreError::Backend`, without storing.
    pub fn fail_messages(&self, times: usize) {
        self.message_failures.store(times, Ordering::SeqCst);
    }

    /// The next `times` `set_setting` calls return `StoreError::Backend`, without storing.
    pub fn fail_settings(&self, times: usize) {
        self.setting_failures.store(times, Ordering::SeqCst);
    }

    /// How many rows the setting `key` has (settings only receive INSERT).
    pub fn setting_rows(&self, key: &str) -> usize {
        self.db().settings.iter().filter(|(k, ..)| k == key).count()
    }

    /// How many times `repos_of_project` has been called so far.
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

    /// The last stored record wins (insertion order, not `at`).
    fn state(&self, id: MessageId) -> MessageState {
        self.status
            .iter()
            .rfind(|(m, ..)| *m == id)
            .map_or(MessageState::Waiting, |(_, s, _)| *s)
    }

    /// Same id, or same kind and name in force ignoring case (a project's, through `find`).
    fn entity_taken(&self, e: &Entity) -> bool {
        self.entities.iter().any(|x| x.id == e.id) || self.find(e.kind, &e.name).is_some()
    }

    /// The entity with its name in force: a project's last name row, else the name it was born with.
    fn named(&self, e: &Entity) -> Entity {
        let mut e = e.clone();
        if let Some((_, n)) = self.names.iter().rfind(|(p, _)| *p == e.id) {
            e.name = n.clone();
        }
        e
    }

    /// The survivor, not excluded, whose entity (itself or one merged into it) has `name` in force,
    /// ignoring case.
    fn find(&self, kind: EntityKind, name: &str) -> Option<EntityId> {
        let name = name.to_lowercase();
        self.entities
            .iter()
            .filter(|e| e.kind == kind)
            .map(|e| self.named(e))
            .filter(|e| e.name.to_lowercase() == name)
            .map(|e| self.resolve(e.id))
            .find(|id| self.excluded_at(*id).is_none())
    }

    /// When the survivor `id` was excluded, if its last exclusion row excludes it.
    fn excluded_at(&self, id: EntityId) -> Option<DateTime<Utc>> {
        self.exclusions
            .iter()
            .rfind(|(p, ..)| *p == id)
            .and_then(|&(_, on, at)| on.then_some(at))
    }

    /// The merge chain starting at `id`, including it; stops on revisiting (defense against a
    /// cycle).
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

    /// Single rule for retractions: Conflict if an id already exists or repeats in the list;
    /// NotFound if a target is neither stored nor created in the same `batch`.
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

    /// Deletes the entity without undoing merges among those that remain: if it was merged into T,
    /// whatever pointed to it now points to T; if it was a root, the source of the oldest merge
    /// becomes the root and the other sources point to it.
    fn drop_entity(&mut self, e: EntityId) {
        // Only the last merge of each counts.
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
                // The new root points to no one (not even through old merges, already superseded).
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

    /// Repositories currently linked, in the order of the row that linked them; the last row per
    /// (merged project, repository) wins. `only` limits to one project (already resolved).
    fn linked(&self, only: Option<EntityId>) -> Vec<RepoRef> {
        let mut out: Vec<(EntityId, RepoRef, bool)> = Vec::new();
        for (p, repo, on) in &self.repo_links {
            let p = self.resolve(*p);
            if only.is_some_and(|o| o != p) {
                continue;
            }
            // The position is that of the pair's last row.
            out.retain(|(q, r, _)| !(*q == p && r == repo));
            out.push((p, repo.clone(), *on));
        }
        let mut seen = HashSet::new();
        out.into_iter()
            .filter(|(.., on)| *on)
            .filter_map(|(_, r, _)| seen.insert(r.clone()).then_some(r))
            .collect()
    }

    fn colors(&self) -> HashMap<EntityId, ProjectColor> {
        crate::model::colors_in_force(&self.colors, |id| self.chain(id))
    }

    fn resolve(&self, id: EntityId) -> EntityId {
        *self.chain(id).last().unwrap_or(&id)
    }
}

/// Words = alphanumeric runs of the folded text.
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
        // A cited attachment needs its bytes: now or from an earlier message.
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
        // Stable: on a send-time tie, the order of storage stays.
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
        // min_by_key returns the first on a tie: insertion order.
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
        all.sort_by_key(|m| m.sent_at); // stable: a tie stays in storage order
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

    async fn messages_from(&self, from: Since, limit: usize) -> Result<Vec<Message>, StoreError> {
        let mut all = self.db().messages.clone();
        all.sort_by_key(|m| m.sent_at); // stable: a tie stays in storage order
        let start = match from {
            Since::At(at) => all.partition_point(|m| m.sent_at < at),
            Since::After(a) => {
                all.iter()
                    .position(|m| m.id == a)
                    .ok_or(StoreError::NotFound)?
                    + 1
            }
        };
        Ok(all.into_iter().skip(start).take(limit).collect())
    }

    async fn notes_per_day(&self, offset: FixedOffset) -> Result<Vec<DayCount>, StoreError> {
        let mut days: std::collections::BTreeMap<chrono::NaiveDate, usize> = Default::default();
        for m in &self.db().messages {
            *days
                .entry(m.sent_at.with_timezone(&offset).date_naive())
                .or_default() += 1;
        }
        Ok(days
            .into_iter()
            .map(|(day, notes)| DayCount { day, notes })
            .collect())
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
            // An ordinary batch does not retract: retractions only in the complement of an answer.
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
        // A new entity that no item of the batch cites has no reason to exist.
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
        // Validates everything before storing anything: all or nothing.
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
        // Item or relation id repeated in the batch, or already stored.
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
        let Some(id) = db.find(kind, name) else {
            return Ok(None);
        };
        Ok(db.entities.iter().find(|e| e.id == id).map(|e| db.named(e)))
    }

    /// Without those that were merged into another.
    async fn entities(&self, kind: EntityKind) -> Result<Vec<Entity>, StoreError> {
        let db = self.db();
        Ok(db
            .entities
            .iter()
            .filter(|e| e.kind == kind && db.resolve(e.id) == e.id)
            .filter(|e| db.excluded_at(e.id).is_none())
            .map(|e| db.named(e))
            .collect())
    }

    async fn entity(&self, id: EntityId) -> Result<Option<Entity>, StoreError> {
        let db = self.db();
        Ok(db.entities.iter().find(|e| e.id == id).map(|e| db.named(e)))
    }

    async fn survivor(&self, id: EntityId) -> Result<Option<EntityId>, StoreError> {
        let db = self.db();
        Ok(db
            .entities
            .iter()
            .any(|e| e.id == id)
            .then(|| db.resolve(id)))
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
            match db.entities.iter().find(|e| e.id == id) {
                None => return Err(StoreError::NotFound),
                // The survivor would be the reserved project.
                Some(e) if e.is_inbox() => return Err(StoreError::Conflict),
                Some(_) => {}
            }
        }
        // Cycle: the chain starting at `into` already reaches `from` (includes from == into).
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

    async fn claims_of_entity_before(
        &self,
        e: EntityId,
        before: DateTime<Utc>,
        skip: usize,
        limit: usize,
    ) -> Result<Vec<Claim>, StoreError> {
        let db = self.db();
        let target = db.resolve(e);
        let sent = |m: MessageId| db.messages.iter().find(|x| x.id == m).map(|x| x.sent_at);
        let mut v: Vec<(DateTime<Utc>, &Claim)> = db
            .claims
            .iter()
            .filter(|c| c.entities.iter().any(|&x| db.resolve(x) == target))
            .filter_map(|c| sent(c.message).filter(|at| *at < before).map(|at| (at, c)))
            .collect();
        // Stable: a tie keeps the recording order.
        v.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        Ok(v.into_iter()
            .skip(skip)
            .take(limit)
            .map(|(_, c)| c.clone())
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

    async fn retractions_touching(
        &self,
        claims: &[ClaimId],
        relations: &[RelationId],
    ) -> Result<Vec<Retraction>, StoreError> {
        let db = self.db();
        let mut hit: HashSet<RetractionId> = HashSet::new();
        // Each pass takes those that target an item, a relation or a retraction already taken.
        loop {
            let before = hit.len();
            for r in &db.retractions {
                let takes = match r.target {
                    RetractionTarget::Claim(c) => claims.contains(&c),
                    RetractionTarget::Relation(x) => relations.contains(&x),
                    RetractionTarget::Retraction(x) => hit.contains(&x),
                };
                if takes {
                    hit.insert(r.id);
                }
            }
            if hit.len() == before {
                break;
            }
        }
        Ok(db
            .retractions
            .iter()
            .filter(|r| hit.contains(&r.id))
            .cloned()
            .collect())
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
            return Err(StoreError::Backend("database lost the setting".into()));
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
        // People, topics, issues and PRs cited only by the deleted items go too; projects never.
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
        // Cascading: the retraction that targeted another deleted retraction goes away too.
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

    async fn set_project_color(
        &self,
        project: EntityId,
        color: ProjectColor,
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
        let root = db.resolve(project);
        if db.colors().get(&root).copied().unwrap_or_default() != color {
            db.colors.push((root, color));
        }
        Ok(())
    }

    async fn project_colors(&self) -> Result<HashMap<EntityId, ProjectColor>, StoreError> {
        Ok(self.db().colors())
    }

    async fn rename_project(
        &self,
        project: EntityId,
        name: &str,
        _at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let mut db = self.db();
        let Some(e) = db
            .entities
            .iter()
            .find(|e| e.id == project && e.kind == EntityKind::Project)
        else {
            return Err(StoreError::NotFound);
        };
        let root = db.resolve(e.id);
        let current = db.named(db.entities.iter().find(|e| e.id == root).unwrap());
        if current.is_inbox() {
            return Err(StoreError::Conflict);
        }
        if db
            .find(EntityKind::Project, name)
            .is_some_and(|x| x != root)
        {
            return Err(StoreError::Conflict);
        }
        if current.name != name {
            db.names.push((root, name.to_owned()));
        }
        Ok(())
    }

    async fn set_project_excluded(
        &self,
        project: EntityId,
        excluded: bool,
        retractions: &[Retraction],
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let mut db = self.db();
        if !db
            .entities
            .iter()
            .any(|e| e.id == project && e.kind == EntityKind::Project)
        {
            return Err(StoreError::NotFound);
        }
        let root = db.resolve(project);
        let current = db.named(db.entities.iter().find(|e| e.id == root).unwrap());
        // Every name that answers for the root (its own and those merged into it) must be free.
        if current.is_inbox() || db.excluded_at(root).is_some() == excluded {
            return Err(StoreError::Conflict);
        }
        let taken = (!excluded)
            .then(|| {
                db.entities
                    .iter()
                    .filter(|e| e.kind == EntityKind::Project && db.resolve(e.id) == root)
                    .map(|e| db.named(e).name)
                    .find(|n| db.find(EntityKind::Project, n).is_some())
            })
            .flatten();
        if let Some(name) = taken {
            return Err(StoreError::NameTaken(name));
        }
        db.check_retractions(retractions, None)?;
        db.retractions.extend(retractions.iter().cloned());
        db.exclusions.push((root, excluded, at));
        Ok(())
    }

    async fn excluded_projects(&self) -> Result<Vec<(Entity, DateTime<Utc>)>, StoreError> {
        let db = self.db();
        let mut out: Vec<(Entity, DateTime<Utc>)> = db
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Project && db.resolve(e.id) == e.id)
            .filter_map(|e| Some((db.named(e), db.excluded_at(e.id)?)))
            .collect();
        out.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
        Ok(out)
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
        match db
            .entities
            .iter()
            .find(|e| e.id == project && e.kind == EntityKind::Project)
        {
            None => return Err(StoreError::NotFound),
            Some(e) if linked && e.is_inbox() => return Err(StoreError::Conflict),
            Some(_) => {}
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

    async fn set_repo_account(
        &self,
        repo: &RepoRef,
        login: Option<&str>,
        _at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let login = login.map(str::to_owned);
        self.db().repo_accounts.insert(repo.clone(), login);
        Ok(())
    }

    async fn repo_account(&self, repo: &RepoRef) -> Result<Option<String>, StoreError> {
        Ok(self.db().repo_accounts.get(repo).cloned().flatten())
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

    async fn host_items_sharing(
        &self,
        repos: &[RepoRef],
        words: &HashSet<String>,
        limit: usize,
    ) -> Result<(Vec<HostItem>, TitleStats), StoreError> {
        let mut items: Vec<HostItem> = self
            .db()
            .host_items
            .values()
            .filter(|i| repos.contains(&i.at.repo))
            .cloned()
            .collect();
        // A full tie goes to the repository asked first.
        items.sort_by_key(|i| repos.iter().position(|r| *r == i.at.repo));
        let stats = TitleStats::of(&items, words);
        let top = rank_host_items(items, &[], words, limit, &stats);
        Ok((top, stats))
    }

    async fn host_item(&self, at: &ItemRef) -> Result<Option<HostItem>, StoreError> {
        Ok(self.db().host_items.get(at).cloned())
    }

    async fn forget_host_items(&self, items: &[ItemRef]) -> Result<(), StoreError> {
        let mut db = self.db();
        for at in items {
            db.host_items.remove(at);
        }
        Ok(())
    }

    async fn last_read(&self, repo: &RepoRef) -> Result<Option<DateTime<Utc>>, StoreError> {
        Ok(self.db().last_reads.get(repo).copied())
    }

    async fn set_last_read(&self, repo: &RepoRef, at: DateTime<Utc>) -> Result<(), StoreError> {
        self.db().last_reads.insert(repo.clone(), at);
        Ok(())
    }

    async fn read_cap(&self, repo: &RepoRef) -> Result<Option<Capped>, StoreError> {
        Ok(self.db().read_caps.get(repo).copied())
    }

    async fn set_read_cap(&self, repo: &RepoRef, cap: Option<Capped>) -> Result<(), StoreError> {
        let mut db = self.db();
        match cap {
            Some(c) => db.read_caps.insert(repo.clone(), c),
            None => db.read_caps.remove(repo),
        };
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
    fn mem_store_passes_repos_contract() {
        crate::testing::repos_contract::run(|| MemStore::new(DeviceId::new(Utc::now())));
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
