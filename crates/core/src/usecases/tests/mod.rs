use super::*;
use crate::host::{HostItem, ItemRef, RepoRef};
use crate::ids::{ClaimId, DeviceId, EntityId, MessageId, QuestionId};
use crate::model::{
    AttachmentRef, Author, Claim, Entity, EntityKind, INBOX_NAME, Message, MessageState, Question,
    Relation, Retraction, StructureFailure,
};
use crate::ports::{
    AskedQuestion, Clock, Repos, SearchMode, Store, StoreError, StructureBatch, StructurerError,
};
use crate::state::{Standing, current_claims, standing};
use crate::testing::{FakeStructurer, FixedClock, MemStore};
use chrono::{DateTime, Utc};
use pollster::block_on;
use std::collections::HashMap;

const DECISION: &str =
    include_str!("../../../tests/fixtures/responses/ok_decision_supersedes.json");
const TWO: &str = include_str!("../../../tests/fixtures/responses/ok_two_claims.json");
const QUESTION: &str = include_str!("../../../tests/fixtures/responses/ok_question.json");
const EMPTY: &str = include_str!("../../../tests/fixtures/responses/bad_empty.json");
const NOT_JSON: &str = include_str!("../../../tests/fixtures/responses/bad_not_json.json");

/// Reply with a single item, optionally linked to a project.
fn one_claim(kind: &str, text: &str, project: Option<&str>) -> String {
    let entities = project
        .map(|p| format!(r#"{{"kind":"project","name":"{p}"}}"#))
        .unwrap_or_default();
    format!(
        r#"{{"claims":[{{"label":"c1","kind":"{kind}","text":"{text}","entities":[{entities}],"due":null,"needs_answer":false}}],"relations":[],"question":null}}"#
    )
}

fn replying(replies: &[Result<&str, StructurerError>]) -> FakeStructurer {
    FakeStructurer::replying(replies.to_vec())
}

/// Store with the project `notas` already created.
fn setup() -> (MemStore, FixedClock) {
    let clock = FixedClock::at("2026-12-18T14:02:00Z");
    let store = MemStore::new(DeviceId::new(clock.now()));
    let notas = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Project,
        name: "notas".into(),
    };
    block_on(store.add_entity(&notas)).unwrap();
    (store, clock)
}

fn send(store: &MemStore, clock: &FixedClock, text: &str) -> MessageId {
    clock.advance(60);
    block_on(capture(store, clock, text, vec![])).unwrap()
}

fn state(store: &MemStore, id: MessageId) -> MessageState {
    block_on(store.message_state(id)).unwrap()
}

mod bounded;
mod capture;
mod delete;
mod deleted;
mod edit_claim;
mod entities;
mod host_notes;
mod item;
mod move_claim;
mod pages;
mod palette;
mod project_trash;
mod question;
mod repos;
mod search;
mod settings;
mod sidebar;
mod structure;
mod timeline;
mod todo;
mod undo;
mod upkeep;
mod view;

/// Texts of the items in force of the project `notas`.
fn current_of_notas(store: &MemStore) -> Vec<String> {
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    let claims = block_on(store.claims_of_entity(notas.id)).unwrap();
    let ids: Vec<_> = claims.iter().map(|c| c.id).collect();
    let relations = block_on(store.relations_touching(&ids)).unwrap();
    let retractions = block_on(store.retractions()).unwrap();
    current_claims(&claims, &relations, &retractions)
        .iter()
        .map(|c| c.text.clone())
        .collect()
}

/// Standing of each item of the message, by text.
fn standing_by_text<S: Store>(store: &S, id: MessageId) -> HashMap<String, Standing> {
    let claims = block_on(store.claims_of_message(id)).unwrap();
    let ids: Vec<_> = claims.iter().map(|c| c.id).collect();
    let relations = block_on(store.relations_touching(&ids)).unwrap();
    let st = standing(&claims, &relations, &block_on(store.retractions()).unwrap());
    claims.iter().map(|c| (c.text.clone(), st[&c.id])).collect()
}

/// MemStore with spies: records searches, can lose attachments and create an entity right before
/// the commit.
struct SpyStore {
    inner: MemStore,
    searches: std::sync::Mutex<Vec<String>>,
    /// The `limit` of each `search_text`, in order.
    search_limits: std::sync::Mutex<Vec<usize>>,
    sneak_in: std::sync::Mutex<Option<Entity>>,
    lose_blobs: bool,
    /// Turn on to simulate a crash in any `set_message_state`.
    state_writes_fail: std::sync::atomic::AtomicBool,
    /// Turn on so that the next lookup of «Notas sem projeto» misses it: another writer created it
    /// between the check and the add.
    hide_inbox_once: std::sync::atomic::AtomicBool,
    /// Turn on to fail every write to the issue and PR cache.
    host_writes_fail: std::sync::atomic::AtomicBool,
    /// How many times `claims_of_entity` was read.
    entity_reads: std::sync::atomic::AtomicUsize,
    /// How many items, retractions and cached issues the reads returned.
    rows_read: std::sync::atomic::AtomicUsize,
    /// How many items were read one by one (`claim`).
    claim_reads: std::sync::atomic::AtomicUsize,
}

impl SpyStore {
    fn over(inner: MemStore) -> Self {
        Self {
            inner,
            searches: Default::default(),
            search_limits: Default::default(),
            sneak_in: Default::default(),
            lose_blobs: false,
            state_writes_fail: Default::default(),
            hide_inbox_once: Default::default(),
            host_writes_fail: Default::default(),
            entity_reads: Default::default(),
            rows_read: Default::default(),
            claim_reads: Default::default(),
        }
    }

    fn sneaking_in(self, e: Entity) -> Self {
        *self.sneak_in.lock().unwrap() = Some(e);
        self
    }

    /// Adds what a read returned to `rows_read`.
    fn count<T>(&self, read: Result<Vec<T>, StoreError>) -> Result<Vec<T>, StoreError> {
        if let Ok(v) = &read {
            self.rows_read
                .fetch_add(v.len(), std::sync::atomic::Ordering::SeqCst);
        }
        read
    }

    fn searches(&self) -> Vec<String> {
        self.searches.lock().unwrap().clone()
    }
}

impl Repos for SpyStore {
    async fn set_repo_account(
        &self,
        repo: &crate::host::RepoRef,
        login: Option<&str>,
        at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), crate::ports::StoreError> {
        self.inner.set_repo_account(repo, login, at).await
    }
    async fn repo_account(
        &self,
        repo: &crate::host::RepoRef,
    ) -> Result<Option<String>, crate::ports::StoreError> {
        self.inner.repo_account(repo).await
    }

    async fn set_repo_link(
        &self,
        project: EntityId,
        repo: &RepoRef,
        linked: bool,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.inner.set_repo_link(project, repo, linked, at).await
    }
    async fn repos_of_project(&self, project: EntityId) -> Result<Vec<RepoRef>, StoreError> {
        self.inner.repos_of_project(project).await
    }
    async fn linked_repos(&self) -> Result<Vec<RepoRef>, StoreError> {
        self.inner.linked_repos().await
    }
    async fn put_host_items(&self, items: &[HostItem]) -> Result<(), StoreError> {
        if self
            .host_writes_fail
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(StoreError::Backend("down".into()));
        }
        self.inner.put_host_items(items).await
    }
    async fn host_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, StoreError> {
        self.count(self.inner.host_items(repo).await)
    }
    async fn host_items_sharing(
        &self,
        repos: &[RepoRef],
        words: &std::collections::HashSet<String>,
        limit: usize,
    ) -> Result<(Vec<HostItem>, crate::host::TitleStats), StoreError> {
        let (items, stats) = self.inner.host_items_sharing(repos, words, limit).await?;
        Ok((self.count(Ok(items))?, stats))
    }
    async fn host_item(&self, at: &ItemRef) -> Result<Option<HostItem>, StoreError> {
        self.inner.host_item(at).await
    }
    async fn forget_host_items(&self, items: &[ItemRef]) -> Result<(), StoreError> {
        self.inner.forget_host_items(items).await
    }
    async fn last_read(&self, repo: &RepoRef) -> Result<Option<DateTime<Utc>>, StoreError> {
        self.inner.last_read(repo).await
    }
    async fn set_last_read(&self, repo: &RepoRef, at: DateTime<Utc>) -> Result<(), StoreError> {
        self.inner.set_last_read(repo, at).await
    }
    async fn read_cap(&self, repo: &RepoRef) -> Result<Option<crate::host::Capped>, StoreError> {
        self.inner.read_cap(repo).await
    }
    async fn set_read_cap(
        &self,
        repo: &RepoRef,
        cap: Option<crate::host::Capped>,
    ) -> Result<(), StoreError> {
        self.inner.set_read_cap(repo, cap).await
    }
}

impl Store for SpyStore {
    async fn set_project_color(
        &self,
        project: EntityId,
        color: crate::model::ProjectColor,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.inner.set_project_color(project, color, at).await
    }
    async fn project_colors(
        &self,
    ) -> Result<std::collections::HashMap<EntityId, crate::model::ProjectColor>, StoreError> {
        self.inner.project_colors().await
    }
    async fn rename_project(
        &self,
        project: EntityId,
        name: &str,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.inner.rename_project(project, name, at).await
    }
    async fn set_project_excluded(
        &self,
        project: EntityId,
        excluded: bool,
        retractions: &[Retraction],
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.inner
            .set_project_excluded(project, excluded, retractions, at)
            .await
    }
    async fn excluded_projects(&self) -> Result<Vec<(Entity, DateTime<Utc>)>, StoreError> {
        self.inner.excluded_projects().await
    }
    fn device(&self) -> DeviceId {
        self.inner.device()
    }
    async fn add_message(
        &self,
        m: &Message,
        a: &[(AttachmentRef, Vec<u8>)],
    ) -> Result<(), StoreError> {
        self.inner.add_message(m, a).await
    }
    async fn attachment(&self, sha256: &str) -> Result<Vec<u8>, StoreError> {
        if self.lose_blobs {
            return Err(StoreError::NotFound);
        }
        self.inner.attachment(sha256).await
    }
    async fn message(&self, id: MessageId) -> Result<Message, StoreError> {
        self.inner.message(id).await
    }
    async fn message_state(&self, id: MessageId) -> Result<MessageState, StoreError> {
        self.inner.message_state(id).await
    }
    async fn set_message_state(
        &self,
        id: MessageId,
        s: MessageState,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        if self
            .state_writes_fail
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(StoreError::Backend("queda".into()));
        }
        self.inner.set_message_state(id, s, at).await
    }
    async fn oldest_waiting(&self) -> Result<Option<Message>, StoreError> {
        self.inner.oldest_waiting().await
    }
    async fn messages_before(
        &self,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<Vec<Message>, StoreError> {
        self.inner.messages_before(before, limit).await
    }
    async fn messages_from(
        &self,
        from: crate::ports::Since,
        limit: usize,
    ) -> Result<Vec<Message>, StoreError> {
        self.inner.messages_from(from, limit).await
    }
    async fn notes_per_day(
        &self,
        offset: chrono::FixedOffset,
    ) -> Result<Vec<crate::history::DayCount>, StoreError> {
        self.inner.notes_per_day(offset).await
    }
    async fn commit_batch(&self, b: &StructureBatch) -> Result<(), StoreError> {
        let sneak = self.sneak_in.lock().unwrap().take();
        if let Some(e) = sneak {
            self.inner.add_entity(&e).await?;
        }
        self.inner.commit_batch(b).await
    }
    async fn add_entity(&self, e: &Entity) -> Result<(), StoreError> {
        self.inner.add_entity(e).await
    }
    async fn entity_by_name(
        &self,
        kind: EntityKind,
        name: &str,
    ) -> Result<Option<Entity>, StoreError> {
        if name == INBOX_NAME
            && self
                .hide_inbox_once
                .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Ok(None);
        }
        self.inner.entity_by_name(kind, name).await
    }
    async fn entities(&self, kind: EntityKind) -> Result<Vec<Entity>, StoreError> {
        self.inner.entities(kind).await
    }
    async fn entity(&self, id: EntityId) -> Result<Option<Entity>, StoreError> {
        self.inner.entity(id).await
    }
    async fn survivor(&self, id: EntityId) -> Result<Option<EntityId>, StoreError> {
        self.inner.survivor(id).await
    }
    async fn claim(&self, id: ClaimId) -> Result<Option<Claim>, StoreError> {
        self.claim_reads
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.inner.claim(id).await
    }
    async fn supersede_claim(&self, new: &Claim, relation: &Relation) -> Result<(), StoreError> {
        self.inner.supersede_claim(new, relation).await
    }
    async fn conclude_claim(&self, relation: &Relation) -> Result<(), StoreError> {
        self.inner.conclude_claim(relation).await
    }
    async fn merge_entities(
        &self,
        from: EntityId,
        into: EntityId,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.inner.merge_entities(from, into, at).await
    }
    async fn claims_of_entity(&self, e: EntityId) -> Result<Vec<Claim>, StoreError> {
        self.entity_reads
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.count(self.inner.claims_of_entity(e).await)
    }
    // An outline is not an item read whole: not counted.
    async fn outline_of_entity(
        &self,
        e: EntityId,
    ) -> Result<(Vec<crate::model::ItemOutline>, Vec<Relation>), StoreError> {
        self.inner.outline_of_entity(e).await
    }
    async fn claims_of_entity_before(
        &self,
        e: EntityId,
        before: DateTime<Utc>,
        skip: usize,
        limit: usize,
    ) -> Result<Vec<Claim>, StoreError> {
        self.count(
            self.inner
                .claims_of_entity_before(e, before, skip, limit)
                .await,
        )
    }
    async fn claims_of_message(&self, m: MessageId) -> Result<Vec<Claim>, StoreError> {
        self.count(self.inner.claims_of_message(m).await)
    }
    async fn relations_touching(&self, claims: &[ClaimId]) -> Result<Vec<Relation>, StoreError> {
        self.inner.relations_touching(claims).await
    }
    async fn retractions(&self) -> Result<Vec<Retraction>, StoreError> {
        self.count(self.inner.retractions().await)
    }
    async fn retractions_touching(
        &self,
        claims: &[ClaimId],
        relations: &[crate::ids::RelationId],
    ) -> Result<Vec<Retraction>, StoreError> {
        self.count(self.inner.retractions_touching(claims, relations).await)
    }
    async fn add_retractions(&self, rs: &[Retraction]) -> Result<(), StoreError> {
        self.inner.add_retractions(rs).await
    }
    async fn search_text(
        &self,
        query: &str,
        mode: SearchMode,
        limit: usize,
    ) -> Result<Vec<Claim>, StoreError> {
        self.searches.lock().unwrap().push(query.to_owned());
        self.search_limits.lock().unwrap().push(limit);
        self.count(self.inner.search_text(query, mode, limit).await)
    }
    async fn question(&self, id: QuestionId) -> Result<Question, StoreError> {
        self.inner.question(id).await
    }
    async fn open_questions(&self) -> Result<Vec<Question>, StoreError> {
        self.inner.open_questions().await
    }
    async fn questions_of_message(&self, m: MessageId) -> Result<Vec<AskedQuestion>, StoreError> {
        self.inner.questions_of_message(m).await
    }
    async fn resolve_question(
        &self,
        id: QuestionId,
        answer: Option<&str>,
        retractions: &[Retraction],
        next: MessageState,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.inner
            .resolve_question(id, answer, retractions, next, at)
            .await
    }
    async fn setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        self.inner.setting(key).await
    }
    async fn set_setting(
        &self,
        key: &str,
        value: &str,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.inner.set_setting(key, value, at).await
    }
    async fn purge_message(
        &self,
        id: MessageId,
        at: DateTime<Utc>,
    ) -> Result<Vec<String>, StoreError> {
        self.inner.purge_message(id, at).await
    }
}

fn fake_author() -> Author {
    Author::Model {
        provider: "fake".into(),
        model: "fake".into(),
    }
}

/// Organizes the message with QUESTION and returns (message, question).
fn asked<S: Store + Repos>(
    store: &S,
    clock: &FixedClock,
    model: &FakeStructurer,
) -> (MessageId, QuestionId) {
    clock.advance(60);
    let id = block_on(capture(
        store,
        clock,
        "A reunião mudou, preciso remarcar a apresentação",
        vec![],
    ))
    .unwrap();
    let StructureOutcome::Stored {
        question: Some(q), ..
    } = block_on(structure_next(store, model, clock)).unwrap()
    else {
        panic!("expected a question");
    };
    (id, q)
}
