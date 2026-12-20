use super::batch::to_batch;
use super::gather::gather_candidates;
use super::question::pending_retractions;
use super::standings;
use crate::host::{
    HOST_ITEM_CAP, HostItem, ItemRef, MENTION_READ_CAP, TitleStats, rank_host_items, title_words,
};
use crate::ids::{ClaimId, EntityId, MessageId, QuestionId};
use crate::model::{
    Author, Claim, Entity, EntityKind, INBOX_NAME, Message, MessageState, StructureFailure,
};
use crate::ports::{Clock, Repos, Resolution, Store, StoreError, Structurer, StructurerError};
use crate::prompt::{DEFAULT_GUIDANCE, PromptInput, build_prompt};
use crate::response::{Draft, Known, ResponseError, parse_response};
use crate::state::Standing;
use crate::tags::{TagKind, tag_name, tag_spans};
use chrono::{DateTime, Utc};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StructureOutcome {
    Nothing,
    Stored {
        message: MessageId,
        claims: Vec<ClaimId>,
        question: Option<QuestionId>,
    },
    Failed {
        message: MessageId,
        why: StructureFailure,
        /// The reason, when there is one; it is not stored.
        detail: Option<FailureDetail>,
    },
    /// The model call was cancelled: nothing was stored, the note stays Waiting.
    Cancelled {
        message: MessageId,
    },
}

/// Why the organization failed, for whoever shows the error. No interface text: `ResponseError`
/// says which rule the response broke; the provider's text comes as it sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureDetail {
    /// The text of `StructurerError::Failed`, with at most `DETAIL_CAP` characters; may be empty.
    Provider(String),
    /// The response arrived, but did not pass validation.
    Response(ResponseError),
}

pub const DETAIL_CAP: usize = 500;

/// Takes the oldest Waiting message and organizes it. Called in a loop by whoever holds the
/// background thread. If the message has an answered question not yet completed, sends (question,
/// answer) to the model and stores the batch as a complement: its pending items are retracted along
/// with it.
pub async fn structure_next<S: Store + Repos, M: Structurer, C: Clock>(
    store: &S,
    model: &M,
    clock: &C,
) -> Result<StructureOutcome, StoreError> {
    let Some(message) = store.oldest_waiting().await? else {
        return Ok(StructureOutcome::Nothing);
    };
    structure_message(store, model, clock, message).await
}

/// Organizes this message, chosen beforehand by the caller (the oldest in the queue).
pub async fn structure_message<S: Store + Repos, M: Structurer, C: Clock>(
    store: &S,
    model: &M,
    clock: &C,
    message: Message,
) -> Result<StructureOutcome, StoreError> {
    let id = message.id;

    let mut tagged = tagged_entities(store, &message.text).await?;
    let mentioned = mentioned_items(store, &message.text, &tagged).await?;
    let host_items = listed_host_items(store, &tagged, &mentioned, &message.text).await?;
    // The cited issue or PR enters as a tag: items that cite it become candidates.
    for at in &mentioned {
        for kind in [EntityKind::Issue, EntityKind::PullRequest] {
            if let Some(e) = store.entity_by_name(kind, &at.to_string()).await?
                && !tagged.contains(&e)
            {
                tagged.push(e);
            }
        }
    }
    let candidates = gather_candidates(store, &message, &tagged).await?;
    let asked = store.questions_of_message(id).await?;
    let answered = asked.iter().find_map(|a| match &a.resolution {
        Some(Resolution::Answered {
            text,
            followed_up: false,
            ..
        }) => Some((&a.question, text.as_str())),
        _ => None,
    });
    let today = clock.local_date(message.sent_at);
    let qa = answered.map(|(q, text)| (q.text.as_str(), text));
    // In a complement, the model sees what the message already stored and what awaits the answer.
    let mut stored = Vec::new();
    let mut pending = Vec::new();
    if let Some((q, _)) = answered {
        let mine = store.claims_of_message(id).await?;
        let st = standings(store, &mine).await?;
        for c in mine {
            match st[&c.id] {
                Standing::Current => stored.push(c),
                Standing::Pending(p) if p == q.id => pending.push(c),
                _ => {}
            }
        }
    }
    let note = Note {
        message: &message,
        tagged: &tagged,
        host_items: &host_items,
        candidates: &candidates,
    };
    let (prompt, projects) = assemble_prompt(store, &note, qa, (&stored, &pending), today).await?;

    let mut images = Vec::new();
    if model.accepts_images() {
        for a in &message.attachments {
            match store.attachment(&a.sha256).await {
                Ok(bytes) => images.push(bytes),
                // A missing attachment does not block the queue: organizes without it.
                Err(StoreError::NotFound) => {}
                Err(e) => return Err(e),
            }
        }
    }

    // Nothing to send (only an image, and the model does not see images): organized with no items,
    // no call.
    let draft = if answered.is_none() && message.text.trim().is_empty() && images.is_empty() {
        Draft {
            claims: vec![],
            relations: vec![],
            question: None,
        }
    } else {
        let raw = match model.complete(&prompt, &images).await {
            Ok(raw) => raw,
            Err(e) => {
                let (why, detail) = match e {
                    StructurerError::LoggedOut => (StructureFailure::ProviderLoggedOut, None),
                    StructurerError::Offline => (StructureFailure::ProviderOffline, None),
                    StructurerError::Unavailable => (StructureFailure::ProviderUnavailable, None),
                    StructurerError::Timeout => (StructureFailure::Timeout, None),
                    // Cancelled: nothing is stored; whoever cancelled decides the note's state.
                    StructurerError::Cancelled => {
                        return Ok(StructureOutcome::Cancelled { message: id });
                    }
                    StructurerError::Failed(text) => (
                        StructureFailure::InvalidResponse,
                        Some(FailureDetail::Provider(
                            text.chars().take(DETAIL_CAP).collect(),
                        )),
                    ),
                };
                return fail_with(store, id, why, detail, clock.now()).await;
            }
        };
        let project_refs: Vec<&str> = projects.iter().map(String::as_str).collect();
        let known = Known {
            projects: &project_refs,
            host_items: &host_items,
        };
        match parse_response(&raw, candidates.len(), &known) {
            Ok(draft) => draft,
            Err(e) => {
                let detail = Some(FailureDetail::Response(e));
                let why = StructureFailure::InvalidResponse;
                return fail_with(store, id, why, detail, clock.now()).await;
            }
        }
    };
    // After an answer, an empty list would retract the pending item without putting anything in its
    // place, even when bringing a new question. With no pending item, zero items is the right
    // answer.
    if answered.is_some() && draft.claims.is_empty() && !pending.is_empty() {
        return fail(store, id, StructureFailure::InvalidResponse, clock.now()).await;
    }

    let now = clock.now();
    let (provider, model_name) = model.identity();
    let author = Author::Model {
        provider,
        model: model_name,
    };
    let mut first = true;
    let (batch, committed) = loop {
        let built = to_batch(store, draft.clone(), &candidates, id, author.clone(), now).await?;
        let Some(mut batch) = built else {
            return fail(store, id, StructureFailure::InvalidResponse, now).await;
        };
        if let Some((q, _)) = answered {
            batch.answers = Some(q.id);
            // Whoever completes the answer retracts what it supersedes.
            batch.retractions = pending_retractions(store, q.id, id, author.clone(), now).await?;
        }
        // The batch stores the next state in the same transaction.
        let committed = store.commit_batch(&batch).await;
        // Another writer created the inbox this batch creates: built again over theirs, once.
        if first
            && committed == Err(StoreError::Conflict)
            && batch.new_entities.iter().any(Entity::is_inbox)
            && store
                .entity_by_name(EntityKind::Project, INBOX_NAME)
                .await?
                .is_some()
        {
            first = false;
            continue;
        }
        break (batch, committed);
    };
    let question_id = batch.question.as_ref().map(|q| q.id);
    let claim_ids = batch.claims.iter().map(|c| c.id).collect();
    match committed {
        Ok(()) => Ok(StructureOutcome::Stored {
            message: id,
            claims: claim_ids,
            question: question_id,
        }),
        Err(StoreError::Conflict) => {
            let asked = store.questions_of_message(id).await?;
            let open = asked.iter().any(|a| a.resolution.is_none());
            // Counts every question, resolved or not: a message that only asked was stored too.
            let stored = match answered {
                Some((q, _)) => asked.iter().any(|a| {
                    a.question.id == q.id
                        && matches!(
                            a.resolution,
                            Some(Resolution::Answered {
                                followed_up: true,
                                ..
                            })
                        )
                }),
                None => !asked.is_empty() || !store.claims_of_message(id).await?.is_empty(),
            };
            if !stored {
                // Conflict for another reason (e.g. entity name taken): stays retryable.
                return fail(store, id, StructureFailure::InvalidResponse, now).await;
            }
            // Another run already stored this batch: only fixes the state.
            let state = if open {
                MessageState::AwaitingAnswer
            } else {
                MessageState::Structured
            };
            store.set_message_state(id, state, now).await?;
            Ok(StructureOutcome::Nothing)
        }
        Err(e) => Err(e),
    }
}

/// Whether `retry` would accept the message: Unstructured, or Structured with no items or question
/// (organized with zero items). With items or a question, a new batch would be refused by the
/// Store.
pub async fn retryable<S: Store>(store: &S, id: MessageId) -> Result<bool, StoreError> {
    Ok(match store.message_state(id).await? {
        MessageState::Unstructured(_) => true,
        MessageState::Structured => {
            store.claims_of_message(id).await?.is_empty()
                && store.questions_of_message(id).await?.is_empty()
        }
        MessageState::Waiting | MessageState::AwaitingAnswer => false,
    })
}

/// Returns to Waiting a message that `retryable` accepts; any other is `Conflict`.
pub async fn retry<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<(), StoreError> {
    if !retryable(store, id).await? {
        return Err(StoreError::Conflict);
    }
    store
        .set_message_state(id, MessageState::Waiting, clock.now())
        .await
}

async fn fail<S: Store>(
    store: &S,
    id: MessageId,
    why: StructureFailure,
    at: DateTime<Utc>,
) -> Result<StructureOutcome, StoreError> {
    fail_with(store, id, why, None, at).await
}

async fn fail_with<S: Store>(
    store: &S,
    id: MessageId,
    why: StructureFailure,
    detail: Option<FailureDetail>,
    at: DateTime<Utc>,
) -> Result<StructureOutcome, StoreError> {
    store
        .set_message_state(id, MessageState::Unstructured(why), at)
        .await?;
    Ok(StructureOutcome::Failed {
        message: id,
        why,
        detail,
    })
}

/// What the note brings to the prompt: itself, what it tags, the GitHub items and the candidates.
struct Note<'a> {
    message: &'a Message,
    tagged: &'a [Entity],
    host_items: &'a [HostItem],
    candidates: &'a [Claim],
}

/// The prompt and the list of projects the model may use (always with the inbox).
async fn assemble_prompt<S: Store>(
    store: &S,
    &Note {
        message,
        tagged,
        host_items,
        candidates,
    }: &Note<'_>,
    answer: Option<(&str, &str)>,
    (stored, pending): (&[Claim], &[Claim]),
    today: chrono::NaiveDate,
) -> Result<(String, Vec<String>), StoreError> {
    let mut names: HashMap<EntityId, String> = HashMap::new();
    let mut projects: Vec<String> = Vec::new();
    let mut people: Vec<String> = Vec::new();
    // Issues and PRs appear among the candidates by name: the model links "fechamos a #12" to the
    // task.
    for kind in [
        EntityKind::Project,
        EntityKind::Person,
        EntityKind::Topic,
        EntityKind::Issue,
        EntityKind::PullRequest,
    ] {
        for e in store.entities(kind).await? {
            match kind {
                EntityKind::Project => projects.push(e.name.clone()),
                EntityKind::Person => people.push(e.name.clone()),
                _ => {}
            }
            names.insert(e.id, e.name);
        }
    }
    // The prompt says to use `inbox` when no project fits: it is always known.
    if !projects.iter().any(|p| p.eq_ignore_ascii_case(INBOX_NAME)) {
        projects.push(INBOX_NAME.to_owned());
    }

    let guidance = super::guidance(store)
        .await?
        .unwrap_or_else(|| DEFAULT_GUIDANCE.to_owned());
    let mut project_prompts: Vec<(String, String)> = Vec::new();
    for e in tagged.iter().filter(|e| e.kind == EntityKind::Project) {
        if let Some(p) = store.setting(&format!("project_prompt:{}", e.id.0)).await? {
            project_prompts.push((e.name.clone(), p));
        }
    }

    let project_refs: Vec<&str> = projects.iter().map(String::as_str).collect();
    let people_refs: Vec<&str> = people.iter().map(String::as_str).collect();
    let prompt_projects: Vec<(&str, &str)> = project_prompts
        .iter()
        .map(|(n, p)| (n.as_str(), p.as_str()))
        .collect();
    let named: Vec<(&Claim, Vec<&str>)> = candidates
        .iter()
        .map(|c| {
            let ns = c
                .entities
                .iter()
                .filter_map(|e| names.get(e).map(String::as_str))
                .collect();
            (c, ns)
        })
        .collect();
    let prompt = build_prompt(&PromptInput {
        guidance: &guidance,
        project_prompts: &prompt_projects,
        projects: &project_refs,
        people: &people_refs,
        host_items,
        candidates: &named,
        message: &message.text,
        answer,
        stored: &stored.iter().collect::<Vec<_>>(),
        pending: &pending.iter().collect::<Vec<_>>(),
        today,
    });
    Ok((prompt, projects))
}

/// The entities the text tags (`#project`, `@person`) that exist, without repeats.
async fn tagged_entities<S: Store>(store: &S, text: &str) -> Result<Vec<Entity>, StoreError> {
    let mut tagged: Vec<Entity> = Vec::new();
    for (kind, name) in tags(text) {
        if let Some(e) = store.entity_by_name(kind, &name).await?
            && !tagged.contains(&e)
        {
            tagged.push(e);
        }
    }
    Ok(tagged)
}

/// The issues and PRs the text cites, as organizing it would resolve them, that the window reads
/// alone from GitHub before the note goes to the model, at most `MENTION_READ_CAP`: those missing
/// from the cache, and those of a repository no project links (no read keeps them fresh, so each
/// note citing one reads it again).
pub async fn mentions_to_read<S: Store + Repos>(
    store: &S,
    text: &str,
) -> Result<Vec<ItemRef>, StoreError> {
    let tagged = tagged_entities(store, text).await?;
    let linked = store.linked_repos().await?;
    let mut out = Vec::new();
    for at in mentioned_items(store, text, &tagged).await? {
        if out.len() == MENTION_READ_CAP {
            break;
        }
        if !linked.contains(&at.repo) || store.host_item(&at).await?.is_none() {
            out.push(at);
        }
    }
    Ok(out)
}

/// Citation of an issue or PR in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ItemTag {
    /// `owner/repo#12`.
    Full(ItemRef),
    /// `#12`: needs a single repository from the note's context.
    Bare(u64),
}

/// `owner/repo#12` and a bare `#12`, as `tag_spans` finds them.
pub(super) fn item_tags(text: &str) -> Vec<ItemTag> {
    tag_spans(text)
        .into_iter()
        .filter_map(|(r, kind)| match kind {
            TagKind::Item => text[r].parse().ok().map(ItemTag::Full),
            TagKind::BareItem => text[r.start + 1..r.end].parse().ok().map(ItemTag::Bare),
            TagKind::Project | TagKind::Person => None,
        })
        .collect()
}

/// The items the note cites, without repeats. `#12` counts when the note tags a single project and
/// it has a single linked repository.
async fn mentioned_items<S: Store + Repos>(
    store: &S,
    text: &str,
    tagged: &[Entity],
) -> Result<Vec<ItemRef>, StoreError> {
    let tags = item_tags(text);
    let projects: Vec<&Entity> = tagged
        .iter()
        .filter(|e| e.kind == EntityKind::Project)
        .collect();
    let mut bare_repo = None;
    if let ([p], true) = (
        projects.as_slice(),
        tags.iter().any(|t| matches!(t, ItemTag::Bare(_))),
    ) && let [r] = store.repos_of_project(p.id).await?.as_slice()
    {
        bare_repo = Some(r.clone());
    }
    let mut out: Vec<ItemRef> = Vec::new();
    for t in tags {
        let at = match t {
            ItemTag::Full(at) => Some(at),
            ItemTag::Bare(number) => bare_repo.clone().map(|repo| ItemRef { repo, number }),
        };
        if let Some(at) = at
            && !out.contains(&at)
        {
            out.push(at);
        }
    }
    Ok(out)
}

/// What the model sees of the cache: the items of the repositories of the tagged projects (with no
/// tagged project, of all linked ones) and those cited in the text, passed through
/// `rank_host_items`. Reads of the repositories only the open items that can make the cut (twice
/// `HOST_ITEM_CAP`, for slack: the rule ranks them again) and the counts the weights need.
async fn listed_host_items<S: Store + Repos>(
    store: &S,
    tagged: &[Entity],
    mentioned: &[ItemRef],
    text: &str,
) -> Result<Vec<HostItem>, StoreError> {
    let mut repos = Vec::new();
    for p in tagged.iter().filter(|e| e.kind == EntityKind::Project) {
        for r in store.repos_of_project(p.id).await? {
            if !repos.contains(&r) {
                repos.push(r);
            }
        }
    }
    if !tagged.iter().any(|e| e.kind == EntityKind::Project) {
        repos = store.linked_repos().await?;
    }
    let note = title_words(text);
    let (mut cached, mut stats) = store
        .host_items_sharing(&repos, &note, 2 * HOST_ITEM_CAP)
        .await?;
    let mut outside = Vec::new();
    for at in mentioned {
        if repos.contains(&at.repo) {
            // In a listed repository: counted already, and read here in any state.
            cached.extend(store.host_item(at).await?);
        } else {
            outside.extend(store.host_item(at).await?);
        }
    }
    stats.add(&TitleStats::of(&outside, &note));
    cached.extend(outside);
    Ok(rank_host_items(
        cached,
        mentioned,
        &note,
        HOST_ITEM_CAP,
        &stats,
    ))
}

/// `#project` and `@person` tags, as `tag_spans` finds them, with the name without the sign and
/// without the quotes.
pub(super) fn tags(text: &str) -> Vec<(EntityKind, String)> {
    tag_spans(text)
        .into_iter()
        .filter_map(|(r, kind)| {
            let kind = match kind {
                TagKind::Project => EntityKind::Project,
                TagKind::Person => EntityKind::Person,
                TagKind::Item | TagKind::BareItem => return None,
            };
            Some((kind, tag_name(&text[r]).to_owned()))
        })
        .collect()
}
