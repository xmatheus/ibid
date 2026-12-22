#![allow(async_fn_in_trait)]

use crate::history::DayCount;
use crate::host::{
    Capped, HostAccount, HostItem, HostItemKind, HostState, HostSummary, ItemRef, RepoRef,
    TitleStats,
};
use crate::ids::{ClaimId, DeviceId, EntityId, MessageId, QuestionId, RelationId};
use crate::model::{
    AttachmentRef, Claim, Entity, EntityKind, ItemOutline, Message, MessageState, ProjectColor,
    Question, Relation, Retraction,
};
use crate::state::Standing;
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    #[error("not found")]
    NotFound,
    #[error("conflict")]
    Conflict,
    /// Restoring an excluded project: this name, its own or one merged into it, answers for
    /// another live project now.
    #[error("name taken: {0}")]
    NameTaken(String),
    /// The database was created by a newer version of the program.
    #[error("database made by a newer version ({found} > {supported})")]
    NewerVersion { found: u32, supported: u32 },
    /// The file exists, is not empty and is not a SQLite database: nothing was touched.
    #[error("not a database")]
    NotADatabase,
    #[error("backend: {0}")]
    Backend(String),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StructurerError {
    /// The program answered that it is logged out.
    #[error("logged out")]
    LoggedOut,
    /// The program could not reach the model over the network.
    #[error("offline")]
    Offline,
    /// The program could not be run, or did not say why it did not answer.
    #[error("unavailable")]
    Unavailable,
    #[error("timeout")]
    Timeout,
    /// The call was cut by a `Cancel`: the person cancelled or the window closed.
    #[error("cancelled")]
    Cancelled,
    #[error("failed: {0}")]
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HostError {
    /// `gh` is logged out (or the token is no longer valid).
    #[error("unavailable")]
    Unavailable,
    /// The account chosen for the repository (its login) is no longer signed in to `gh`.
    #[error("account {0} not signed in")]
    NoAccount(String),
    /// `gh` was found, but could not be run.
    #[error("cannot run")]
    CannotRun,
    /// The repository or item does not exist, or the account has no access.
    #[error("not found")]
    NotFound,
    #[error("timeout")]
    Timeout,
    /// Could not reach GitHub (network).
    #[error("offline")]
    Offline,
    #[error("rate limited")]
    RateLimited,
    /// The response is from another repository: the request was renamed. `now`: "dono/nome",
    /// lowercase.
    #[error("renamed to {now}")]
    Renamed { now: String },
    /// `gh` answered something that is not the expected JSON (or is too large).
    #[error("bad response")]
    BadResponse,
    /// The read was cut by a `Cancel` (the window closed).
    #[error("cancelled")]
    Cancelled,
    /// `gh`'s own error (first line of stderr, without control characters); may be empty.
    #[error("failed: {0}")]
    Failed(String),
}

/// Signal to cut the call in progress of an adapter (model or `gh`). Just the flag: whoever runs
/// the program looks at it while waiting and kills the process group it created.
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

/// Everything a structuring writes, in a single transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructureBatch {
    pub message: MessageId,
    pub claims: Vec<Claim>,
    pub new_entities: Vec<Entity>,
    pub relations: Vec<Relation>,
    pub question: Option<Question>,
    /// Written together; only in the batch with `answers` (the pending items the answer replaces).
    pub retractions: Vec<Retraction>,
    /// This batch completes the answered question: the only way to write again on an already
    /// structured message.
    pub answers: Option<QuestionId>,
    /// Next state of the message, written (with `at`) in the same transaction.
    pub next: MessageState,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// `followed_up`: a batch with `answers` already completed this question. `at`: the instant
    /// written with the resolution.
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
    /// None = open.
    pub resolution: Option<Resolution>,
}

/// How many query words an item needs to have.
/// Where `Store::messages_from` starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Since {
    /// The messages sent at this instant or later.
    At(DateTime<Utc>),
    /// The messages after this one.
    After(MessageId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    /// Any (candidates for the model).
    Any,
    /// All (the person's search).
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub claim: Claim,
    pub standing: Standing,
}

pub trait Clock {
    fn now(&self) -> DateTime<Utc>;
    /// The date in the user's timezone at that instant ("sexta" is their Friday, not the UTC one).
    fn local_date(&self, at: DateTime<Utc>) -> NaiveDate;
}

pub trait Structurer {
    async fn complete(&self, prompt: &str, images: &[Vec<u8>]) -> Result<String, StructurerError>;
    /// (provider, model)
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
    /// Bytes of an attachment; NotFound if no message holds it.
    async fn attachment(&self, sha256: &str) -> Result<Vec<u8>, StoreError>;
    async fn message(&self, id: MessageId) -> Result<Message, StoreError>;
    async fn message_state(&self, id: MessageId) -> Result<MessageState, StoreError>;
    /// Inserts into message_status; the last recorded row wins (recording order, not `at`): on a
    /// device, the last one recorded is the truth.
    async fn set_message_state(
        &self,
        id: MessageId,
        s: MessageState,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    async fn oldest_waiting(&self) -> Result<Option<Message>, StoreError>;
    /// The `limit` most recent messages by `sent_at`, from oldest to newest (tie: recording order).
    async fn messages(&self, limit: usize) -> Result<Vec<Message>, StoreError> {
        self.messages_before(None, limit).await
    }
    /// The `limit` most recent messages before `before` (in the order of `messages`; `None` = no
    /// upper bound), from oldest to newest. NotFound if `before` does not exist.
    async fn messages_before(
        &self,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<Vec<Message>, StoreError>;
    /// The `limit` oldest messages from `from` on (in the order of `messages`), from oldest to
    /// newest: the page the chat jumps to, and the newer pages below it. NotFound if `from` names
    /// a message that does not exist.
    async fn messages_from(&self, from: Since, limit: usize) -> Result<Vec<Message>, StoreError>;
    /// How many messages each day has, in the time zone `offset`, from the oldest day; days
    /// without messages are left out. One aggregate read over the whole history: the chat's
    /// scroll bar.
    async fn notes_per_day(&self, offset: FixedOffset) -> Result<Vec<DayCount>, StoreError>;
    /// One transaction: records everything or nothing. Unknown targets (relation, entity,
    /// retraction, question of `answers`) give NotFound. Conflict if: the message already has items
    /// or questions (except `answers` = its question, answered and not yet completed); an item or
    /// the question belongs to another message; a new entity already exists (id or name) or no item
    /// in the batch mentions it; a retraction id already exists or repeats; the batch carries
    /// retractions without `answers`. Retraction target: recorded or created in the same batch. On
    /// success, `next` becomes the message state; on error, nothing changes (not even the state).
    async fn commit_batch(&self, b: &StructureBatch) -> Result<(), StoreError>;
    async fn add_entity(&self, e: &Entity) -> Result<(), StoreError>;
    /// Follows merges, ignores case.
    async fn entity_by_name(
        &self,
        kind: EntityKind,
        name: &str,
    ) -> Result<Option<Entity>, StoreError>;
    async fn entities(&self, kind: EntityKind) -> Result<Vec<Entity>, StoreError>;
    /// By id; returns the entity even if merged into another, without following the merge. None if
    /// it does not exist.
    async fn entity(&self, id: EntityId) -> Result<Option<Entity>, StoreError>;
    /// The id `id` ended up as, following merges by id (itself if never merged), excluded or not.
    /// None if it does not exist. Unlike a name, it never answers for a project that took a freed
    /// name.
    async fn survivor(&self, id: EntityId) -> Result<Option<EntityId>, StoreError>;
    /// NotFound if either does not exist; Conflict if the merge would close a cycle or either is
    /// «Notas sem projeto» (`Entity::is_inbox`).
    async fn merge_entities(
        &self,
        from: EntityId,
        into: EntityId,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    /// Already resolving merges; in recording order.
    async fn claims_of_entity(&self, e: EntityId) -> Result<Vec<Claim>, StoreError>;
    /// The items of `claims_of_entity(e)` whose message was sent before `before`, from the most
    /// recently sent message to the oldest (tie: the order of `claims_of_entity`), skipping the
    /// first `skip`, at most `limit`: the newest of a large project, read a page at a time.
    async fn claims_of_entity_before(
        &self,
        e: EntityId,
        before: DateTime<Utc>,
        skip: usize,
        limit: usize,
    ) -> Result<Vec<Claim>, StoreError>;
    /// Every item of `claims_of_entity(e)`, in its order, as an outline (no text, no entities),
    /// and the relations that touch them, in recording order without repeats: what a project page
    /// judges and orders before it reads the few items it shows. `ItemOutline::elsewhere`: the item
    /// mentions a project entity whose survivor is not `e`'s. Adapters may answer it in one read;
    /// this default reads every item whole.
    async fn outline_of_entity(
        &self,
        e: EntityId,
    ) -> Result<(Vec<ItemOutline>, Vec<Relation>), StoreError> {
        let claims = self.claims_of_entity(e).await?;
        let me = self.survivor(e).await?;
        let mut other: HashMap<EntityId, bool> = HashMap::new();
        let mut out = Vec::with_capacity(claims.len());
        for c in &claims {
            let mut elsewhere = false;
            for x in &c.entities {
                let o = match other.get(x) {
                    Some(&o) => o,
                    None => {
                        let project = self
                            .entity(*x)
                            .await?
                            .is_some_and(|en| en.kind == EntityKind::Project);
                        let o = project && self.survivor(*x).await? != me;
                        other.insert(*x, o);
                        o
                    }
                };
                elsewhere |= o;
            }
            out.push(ItemOutline::of(c, elsewhere));
        }
        let ids: Vec<ClaimId> = claims.iter().map(|c| c.id).collect();
        let relations = self.relations_touching(&ids).await?;
        Ok((out, relations))
    }
    /// By id; None if it does not exist.
    async fn claim(&self, id: ClaimId) -> Result<Option<Claim>, StoreError>;
    async fn claims_of_message(&self, m: MessageId) -> Result<Vec<Claim>, StoreError>;
    async fn relations_touching(&self, claims: &[ClaimId]) -> Result<Vec<Relation>, StoreError>;
    async fn retractions(&self) -> Result<Vec<Retraction>, StoreError>;
    /// The retractions that target these items or relations, and those that target them, and so
    /// on: enough to tell which of them are in force without reading every retraction. In
    /// recording order, without repeats.
    async fn retractions_touching(
        &self,
        claims: &[ClaimId],
        relations: &[RelationId],
    ) -> Result<Vec<Retraction>, StoreError>;
    /// One transaction: Conflict, writing nothing, if any id already exists or repeats in the list;
    /// NotFound if any target is not recorded.
    async fn add_retractions(&self, rs: &[Retraction]) -> Result<(), StoreError>;
    /// One transaction: records the new item and the relation. Outside a model batch: the message
    /// of `new` may already be structured. NotFound if `relation.to`, `new.message` or an entity of
    /// `new` does not exist. Conflict if the id of `new` or of the relation already exists,
    /// `relation.from != new.id` or `relation.kind` is not Supersedes. If a NotFound cause
    /// coincides with a Conflict one, NotFound wins. Error: nothing changes.
    async fn supersede_claim(&self, new: &Claim, relation: &Relation) -> Result<(), StoreError>;
    /// Manual conclusion: a `Concludes` relation from the item to itself. NotFound if the item does
    /// not exist; Conflict if `kind != Concludes`, `from != to` or the relation id already exists.
    /// If a NotFound cause coincides with a Conflict one, NotFound wins. Insert only.
    async fn conclude_claim(&self, relation: &Relation) -> Result<(), StoreError>;
    /// Items whose text has the query words (runs of letters and digits) as a prefix of some word,
    /// ignoring case and accents: `Any` = one is enough, `All` = all. From the last recorded to the
    /// first; at most `limit`. Query without words: empty.
    async fn search_text(
        &self,
        query: &str,
        mode: SearchMode,
        limit: usize,
    ) -> Result<Vec<Claim>, StoreError>;
    async fn question(&self, id: QuestionId) -> Result<Question, StoreError>;
    /// Unresolved questions, from the oldest message to the newest.
    async fn open_questions(&self) -> Result<Vec<Question>, StoreError>;
    /// All the questions of the message, resolved or not; empty if there are none (or the message
    /// does not exist).
    async fn questions_of_message(&self, m: MessageId) -> Result<Vec<AskedQuestion>, StoreError>;
    /// One transaction: records the resolution (None = discarded), the retractions and the next
    /// state of the question's message. NotFound if the question or a retraction target does not
    /// exist; Conflict if it was already resolved or a retraction id already exists or repeats.
    /// Error: nothing changes.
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
    /// The only operation that deletes. Takes the message, its items, relations, retractions and
    /// questions, and the people and topics that only its items mentioned; projects stay. Merges
    /// between the entities that stay are not undone: if the deleted E was merged into T, whoever
    /// pointed to E now points to T; if E was a root, the source of the oldest merge into E becomes
    /// the root and the other sources point to it. E's name is kept nowhere. The Store itself
    /// deletes the bytes of attachments that became orphaned; their sha256 come back only as
    /// information.
    async fn purge_message(
        &self,
        id: MessageId,
        at: DateTime<Utc>,
    ) -> Result<Vec<String>, StoreError>;
    /// The colour of a project's icon: an insert-only record of rows on the surviving project (a
    /// merged id acts on its survivor). NotFound if the project does not exist or is not of kind
    /// Project. Choosing the colour in force is Ok and writes nothing.
    async fn set_project_color(
        &self,
        project: EntityId,
        color: ProjectColor,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    /// The colour in force of every surviving project that has one, in one read (the rule of
    /// `model::colors_in_force`); a project missing from the map has `Default`.
    async fn project_colors(&self) -> Result<HashMap<EntityId, ProjectColor>, StoreError>;
    /// A project's name: an insert-only record of rows on the surviving project (a merged id acts
    /// on its survivor; each project keeps its own name, a merge moves none); the last row wins and
    /// is the name `entity`, `entities` and `entity_by_name` give. A name renamed away answers for
    /// nobody. NotFound if the project does not exist or is not of kind Project; Conflict if it is
    /// «Notas sem projeto» or `name` already answers (`entity_by_name`) for another project. The
    /// name in force, exactly, is Ok and writes nothing. The name's rules are the core's.
    async fn rename_project(
        &self,
        project: EntityId,
        name: &str,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    /// Excludes (`excluded`) or restores a project, writing `retractions` (its items) in the same
    /// transaction: an insert-only record of rows on the surviving project (a merged id acts on its
    /// survivor); the last row wins. An excluded project, and every project merged into it, leaves
    /// `entities` and `entity_by_name`, and its name answers for nobody (another project may take
    /// it); `entity` still gives it. NotFound if the project does not exist or is not of kind
    /// Project, or a retraction target is not recorded; Conflict if it is «Notas sem projeto», is
    /// already in that state, a retraction id exists or repeats, or, restoring, its name now
    /// answers for another project. Error: nothing changes.
    async fn set_project_excluded(
        &self,
        project: EntityId,
        excluded: bool,
        retractions: &[Retraction],
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    /// The excluded projects, each with the instant of the row that excluded it, newest first.
    async fn excluded_projects(&self) -> Result<Vec<(Entity, DateTime<Utc>)>, StoreError>;
}

/// GitHub reading (read-only).
pub trait CodeHost {
    /// The accounts signed in, in `gh`'s order; empty when there is nothing to choose from.
    async fn accounts(&self) -> Result<Vec<HostAccount>, HostError>;
    /// The account this one reads with; None = the active one.
    fn account(&self) -> Option<&str>;
    /// The same GitHub, read with that account (None = the active one). A login no longer signed
    /// in fails each read with `NoAccount`.
    fn as_account(&self, login: Option<&str>) -> Self
    where
        Self: Sized;
    /// Repositories the account has access to (its own and the organizations'), by recent activity.
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError>;
    /// The open issues and PRs of the repository most recently updated, newest first, at most
    /// `FIRST_READ_CAP`. NotFound if the repository does not exist or is not visible.
    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError>;
    /// Issues and PRs in any state updated at or after `since`, newest first, at most
    /// `CHANGED_READ_CAP` (reaching it means there may be more).
    async fn changed_items(
        &self,
        repo: &RepoRef,
        since: DateTime<Utc>,
    ) -> Result<Vec<HostItem>, HostError>;
    /// How many issues and PRs of the repository are open, as GitHub counts them.
    async fn open_count(&self, repo: &RepoRef) -> Result<u64, HostError>;
    /// One item, open or not.
    async fn item(&self, at: &ItemRef) -> Result<HostItem, HostError>;
}

/// Project↔repository links and the issues and PRs cache.
///
/// Rules:
/// - Repository names have a single form, lowercase (`RepoRef` normalizes on read): what is written
///   and what is returned is always that form.
/// - "Last row" is the last RECORDED (insertion order), never the one with the greatest `at`.
/// - `repos_of_project`: no repeats, in the order of the row that currently links each repository
///   (linking again after unlinking moves the repository to the end; linking the already linked one
///   writes nothing and keeps its place). With the id of a merged project, gives the same answer as
///   the surviving project; `set_repo_link` with that id acts on the surviving project. After a
///   merge, the last row recorded among those of the two projects for the repository wins (the
///   merged one linked last: linked; the surviving one unlinked last: unlinked).
/// - `linked_repos`: no repeats, across all projects, in the order of the row that currently links
///   each (project, repository) pair; a repository linked by several projects sits at the place of
///   the first of those pairs.
/// - `host_items`: `updated_at` descending; tie, number descending.
/// - `last_read`: the last write wins, even with an earlier instant.
pub trait Repos {
    /// Insert-only record; the last row per (project, repository) wins. NotFound if the project
    /// does not exist or is not of kind Project (link or unlink); Conflict when linking
    /// «Notas sem projeto» (`Entity::is_inbox`). Linking the already linked (or unlinking the not
    /// linked) is Ok and writes nothing.
    async fn set_repo_link(
        &self,
        project: EntityId,
        repo: &RepoRef,
        linked: bool,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    /// Repositories linked to the project (following project merges), in linking order.
    async fn repos_of_project(&self, project: EntityId) -> Result<Vec<RepoRef>, StoreError>;
    /// All repositories linked to some project, without repeats.
    async fn linked_repos(&self) -> Result<Vec<RepoRef>, StoreError>;
    /// Which account reads the repository: an insert-only record, whose last row wins; None = the
    /// active one. Writing what already holds is Ok and writes nothing.
    async fn set_repo_account(
        &self,
        repo: &RepoRef,
        login: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    async fn repo_account(&self, repo: &RepoRef) -> Result<Option<String>, StoreError>;
    /// Cache: writes or overwrites by (repo, number). One transaction.
    async fn put_host_items(&self, items: &[HostItem]) -> Result<(), StoreError>;
    /// Items of the repository in the cache, from the last updated to the first.
    async fn host_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, StoreError>;
    /// Over the cached items of `repos`: their `TitleStats` for `words`, and the `limit` open ones
    /// whose title (`host::title_words`) shares the most weight (`TitleStats::weight`, summed and
    /// rounded to `host::SCORE_DIGITS` places) with `words`, ties by `updated_at` descending, then
    /// number descending, then the order of `repos`. An item that shares no word does not enter.
    async fn host_items_sharing(
        &self,
        repos: &[RepoRef],
        words: &HashSet<String>,
        limit: usize,
    ) -> Result<(Vec<HostItem>, TitleStats), StoreError>;
    /// What a project page shows of `repo`: its first `open` open items in the order of
    /// `host_items`, how many issues and PRs are open, and the first `closed` of those closed (or
    /// merged) at or after `since`, most recently closed first (tie: the order of `host_items`),
    /// with how many there are. Adapters may answer it without reading every item; this default
    /// reads them all.
    async fn host_summary(
        &self,
        repo: &RepoRef,
        since: DateTime<Utc>,
        open: usize,
        closed: usize,
    ) -> Result<HostSummary, StoreError> {
        let (open_limit, closed_limit) = (open, closed);
        let mut s = HostSummary::default();
        let mut closed = Vec::new();
        for i in self.host_items(repo).await? {
            if i.state == HostState::Open {
                match i.kind {
                    HostItemKind::Issue => s.issues += 1,
                    HostItemKind::PullRequest => s.prs += 1,
                }
                if s.open.len() < open_limit {
                    s.open.push(i);
                }
            } else if i.closed_at.is_some_and(|at| at >= since) {
                closed.push(i);
            }
        }
        closed.sort_by_key(|i| std::cmp::Reverse(i.closed_at));
        s.closed_n = closed.len();
        closed.truncate(closed_limit);
        s.closed = closed;
        Ok(s)
    }
    async fn host_item(&self, at: &ItemRef) -> Result<Option<HostItem>, StoreError>;
    /// Cache: removes these items (those not there are ignored). One transaction.
    async fn forget_host_items(&self, items: &[ItemRef]) -> Result<(), StoreError>;
    /// When the repository was last read successfully; None = never.
    async fn last_read(&self, repo: &RepoRef) -> Result<Option<DateTime<Utc>>, StoreError>;
    async fn set_last_read(&self, repo: &RepoRef, at: DateTime<Utc>) -> Result<(), StoreError>;
    /// Whether the repository's last first read stopped at the cap; None = it did not (or never).
    async fn read_cap(&self, repo: &RepoRef) -> Result<Option<Capped>, StoreError>;
    /// Overwrites `read_cap`; None clears it.
    async fn set_read_cap(&self, repo: &RepoRef, cap: Option<Capped>) -> Result<(), StoreError>;
}
