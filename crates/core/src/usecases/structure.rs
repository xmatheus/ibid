use super::gather::gather_candidates;
use crate::ids::{ClaimId, EntityId, MessageId, QuestionId, RelationId};
use crate::model::{
    Author, Claim, Entity, EntityKind, INBOX_NAME, Message, MessageState, Question, Relation,
    StructureFailure,
};
use crate::ports::{Clock, Store, StoreError, StructureBatch, Structurer, StructurerError};
use crate::prompt::{DEFAULT_PROMPT, PromptInput, build_prompt};
use crate::response::{Draft, DraftEntity, DraftTarget, parse_response};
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
    },
}

/// Pega a mensagem Waiting mais antiga e a organiza. Chamado em laço por quem tem a thread de fundo.
pub async fn structure_next<S: Store, M: Structurer, C: Clock>(
    store: &S,
    model: &M,
    clock: &C,
) -> Result<StructureOutcome, StoreError> {
    let Some(message) = store.oldest_waiting().await? else {
        return Ok(StructureOutcome::Nothing);
    };
    let id = message.id;

    let mut tagged: Vec<Entity> = Vec::new();
    for (kind, name) in tags(&message.text) {
        if let Some(e) = store.entity_by_name(kind, &name).await?
            && !tagged.contains(&e)
        {
            tagged.push(e);
        }
    }
    let candidates = gather_candidates(store, &message, &tagged).await?;
    let today = clock.local_date(message.sent_at);
    let (prompt, projects) = assemble_prompt(store, &message, &tagged, &candidates, today).await?;

    let mut images = Vec::new();
    if model.accepts_images() {
        for a in &message.attachments {
            match store.attachment(&a.sha256).await {
                Ok(bytes) => images.push(bytes),
                // Anexo sumido não trava a fila: organiza sem ele.
                Err(StoreError::NotFound) => {}
                Err(e) => return Err(e),
            }
        }
    }

    let raw = match model.complete(&prompt, &images).await {
        Ok(raw) => raw,
        Err(e) => {
            let why = match e {
                StructurerError::Unavailable => StructureFailure::ProviderUnavailable,
                StructurerError::Timeout => StructureFailure::Timeout,
                StructurerError::Failed(_) => StructureFailure::InvalidResponse,
            };
            return fail(store, id, why, clock.now()).await;
        }
    };
    let project_refs: Vec<&str> = projects.iter().map(String::as_str).collect();
    let Ok(draft) = parse_response(&raw, candidates.len(), &project_refs) else {
        return fail(store, id, StructureFailure::InvalidResponse, clock.now()).await;
    };

    let now = clock.now();
    let (provider, model_name) = model.identity();
    let author = Author::Model {
        provider,
        model: model_name,
    };
    let Some(batch) = to_batch(store, draft, &candidates, id, author, now).await? else {
        return fail(store, id, StructureFailure::InvalidResponse, now).await;
    };
    let question_id = batch.question.as_ref().map(|q| q.id);
    let claim_ids = batch.claims.iter().map(|c| c.id).collect();
    match store.commit_batch(&batch).await {
        Ok(()) => {
            let state = if question_id.is_some() {
                MessageState::AwaitingAnswer
            } else {
                MessageState::Structured
            };
            store.set_message_state(id, state, now).await?;
            Ok(StructureOutcome::Stored {
                message: id,
                claims: claim_ids,
                question: question_id,
            })
        }
        Err(StoreError::Conflict) => {
            let open = store
                .open_questions()
                .await?
                .iter()
                .any(|q| q.message == id);
            let stored = open || !store.claims_of_message(id).await?.is_empty();
            if !stored {
                // Conflito por outro motivo (ex.: nome de entidade tomado): segue tentável.
                return fail(store, id, StructureFailure::InvalidResponse, now).await;
            }
            // Outra execução já gravou os itens desta mensagem: só acerta o estado.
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

/// Volta uma mensagem Unstructured para Waiting; outro estado é `Conflict`.
pub async fn retry<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<(), StoreError> {
    match store.message_state(id).await? {
        MessageState::Unstructured(_) => {
            store
                .set_message_state(id, MessageState::Waiting, clock.now())
                .await
        }
        _ => Err(StoreError::Conflict),
    }
}

async fn fail<S: Store>(
    store: &S,
    id: MessageId,
    why: StructureFailure,
    at: DateTime<Utc>,
) -> Result<StructureOutcome, StoreError> {
    store
        .set_message_state(id, MessageState::Unstructured(why), at)
        .await?;
    Ok(StructureOutcome::Failed { message: id, why })
}

/// O prompt e a lista de projetos que o modelo pode usar (sempre com o inbox).
async fn assemble_prompt<S: Store>(
    store: &S,
    message: &Message,
    tagged: &[Entity],
    candidates: &[Claim],
    today: chrono::NaiveDate,
) -> Result<(String, Vec<String>), StoreError> {
    let mut names: HashMap<EntityId, String> = HashMap::new();
    let mut projects: Vec<String> = Vec::new();
    let mut people: Vec<String> = Vec::new();
    for kind in [EntityKind::Project, EntityKind::Person, EntityKind::Topic] {
        for e in store.entities(kind).await? {
            match kind {
                EntityKind::Project => projects.push(e.name.clone()),
                EntityKind::Person => people.push(e.name.clone()),
                _ => {}
            }
            names.insert(e.id, e.name);
        }
    }
    // O prompt manda usar `inbox` quando nenhum projeto serve: ele sempre é conhecido.
    if !projects.iter().any(|p| p.eq_ignore_ascii_case(INBOX_NAME)) {
        projects.push(INBOX_NAME.to_owned());
    }

    let default_prompt = store
        .setting("default_prompt")
        .await?
        .unwrap_or_else(|| DEFAULT_PROMPT.to_owned());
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
        default_prompt: &default_prompt,
        project_prompts: &prompt_projects,
        projects: &project_refs,
        people: &people_refs,
        candidates: &named,
        message: &message.text,
        answer: None,
        today,
    });
    Ok((prompt, projects))
}

/// Transforma a resposta validada no lote a gravar; `None` se algo não se resolve.
async fn to_batch<S: Store>(
    store: &S,
    draft: Draft,
    candidates: &[Claim],
    message: MessageId,
    author: Author,
    now: DateTime<Utc>,
) -> Result<Option<StructureBatch>, StoreError> {
    let question = draft.question.map(|q| Question {
        id: QuestionId::new(now),
        message,
        text: q.text,
        options: q.options,
    });
    let question_id = question.as_ref().map(|q| q.id);

    let mut new_entities: Vec<Entity> = Vec::new();
    let mut claims: Vec<Claim> = Vec::new();
    for d in &draft.claims {
        let mut entities = Vec::new();
        for e in &d.entities {
            let Some(eid) = resolve_entity(store, &mut new_entities, e, now).await? else {
                return Ok(None);
            };
            if !entities.contains(&eid) {
                entities.push(eid);
            }
        }
        claims.push(Claim {
            id: ClaimId::new(now),
            device: store.device(),
            message,
            kind: d.kind,
            text: d.text.clone(),
            entities,
            created_at: now,
            due: d.due,
            author: author.clone(),
            pending_on: question_id.filter(|_| d.needs_answer),
        });
    }

    let by_label = |l: &str| {
        draft
            .claims
            .iter()
            .position(|c| c.label == l)
            .map(|i| claims[i].id)
    };
    let mut relations = Vec::new();
    for r in &draft.relations {
        let to = match &r.to {
            DraftTarget::Candidate(i) => candidates.get(*i).map(|c| c.id),
            DraftTarget::New(l) => by_label(l),
        };
        // parse_response já valida os rótulos; isto só evita pânico.
        let (Some(from), Some(to)) = (by_label(&r.from), to) else {
            return Ok(None);
        };
        relations.push(Relation {
            id: RelationId::new(now),
            kind: r.kind,
            from,
            to,
            message,
            created_at: now,
        });
    }

    Ok(Some(StructureBatch {
        message,
        claims,
        new_entities,
        relations,
        question,
    }))
}

/// Marcações `#projeto` e `@pessoa`: letras, dígitos, `_`, `.`, `-`; sem `.`/`-` no fim.
/// Só começam no início do texto ou depois de algo que não é letra nem dígito (`a@b.com` não vale);
/// só dígitos (`#123`) ficam de fora: issues chegam com o plano do GitHub.
pub(super) fn tags(text: &str) -> Vec<(EntityKind, String)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(off) = text[from..].find(['#', '@']) {
        let at = from + off;
        let after = &text[at + 1..];
        let end = after
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '-')))
            .unwrap_or(after.len());
        from = at + 1 + end;
        if text[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
        {
            continue;
        }
        let name = after[..end].trim_end_matches(['.', '-']);
        if name.is_empty() || name.chars().all(char::is_numeric) {
            continue;
        }
        let kind = if text[at..].starts_with('#') {
            EntityKind::Project
        } else {
            EntityKind::Person
        };
        out.push((kind, name.to_owned()));
    }
    out
}

/// Projeto: só existente, ou o inbox criado sob demanda (`None` = desconhecido).
/// Pessoa e assunto: reaproveita pelo nome ou cria no lote.
async fn resolve_entity<S: Store>(
    store: &S,
    new_entities: &mut Vec<Entity>,
    e: &DraftEntity,
    now: DateTime<Utc>,
) -> Result<Option<EntityId>, StoreError> {
    if let Some(found) = store.entity_by_name(e.kind, &e.name).await? {
        return Ok(Some(found.id));
    }
    let same = |n: &&Entity| n.kind == e.kind && n.name.to_lowercase() == e.name.to_lowercase();
    if let Some(n) = new_entities.iter().find(same) {
        return Ok(Some(n.id));
    }
    let name = match e.kind {
        EntityKind::Project if e.name.eq_ignore_ascii_case(INBOX_NAME) => INBOX_NAME.to_owned(),
        EntityKind::Project => return Ok(None),
        _ => e.name.clone(),
    };
    let created = Entity {
        id: EntityId::new(now),
        kind: e.kind,
        name,
    };
    let id = created.id;
    new_entities.push(created);
    Ok(Some(id))
}
