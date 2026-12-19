use super::batch::to_batch;
use super::gather::gather_candidates;
use super::question::pending_retractions;
use super::standings;
use crate::host::{HOST_ITEM_CAP, HostItem, ItemRef, pick_host_items};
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
        /// O motivo, quando há um; não é gravado.
        detail: Option<FailureDetail>,
    },
    /// A chamada ao modelo foi cancelada: nada foi gravado, a nota continua Waiting.
    Cancelled {
        message: MessageId,
    },
}

/// Por que a organização falhou, para quem mostra o erro. Sem texto de interface: o
/// `ResponseError` diz qual regra a resposta quebrou; o texto do provedor vem como ele mandou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureDetail {
    /// O texto de `StructurerError::Failed`, com no máximo `DETAIL_CAP` caracteres; pode ser vazio.
    Provider(String),
    /// A resposta chegou, mas não passou na validação.
    Response(ResponseError),
}

pub const DETAIL_CAP: usize = 500;

/// Pega a mensagem Waiting mais antiga e a organiza. Chamado em laço por quem tem a thread de fundo.
/// Se a mensagem tem pergunta respondida e ainda não completada, manda (pergunta, resposta) ao
/// modelo e grava o lote como complemento: os itens pendentes dela são retratados junto.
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

/// Organiza esta mensagem, escolhida antes por quem chama (a mais antiga na fila).
pub async fn structure_message<S: Store + Repos, M: Structurer, C: Clock>(
    store: &S,
    model: &M,
    clock: &C,
    message: Message,
) -> Result<StructureOutcome, StoreError> {
    let id = message.id;

    let mut tagged: Vec<Entity> = Vec::new();
    for (kind, name) in tags(&message.text) {
        if let Some(e) = store.entity_by_name(kind, &name).await?
            && !tagged.contains(&e)
        {
            tagged.push(e);
        }
    }
    let mentioned = mentioned_items(store, &message.text, &tagged).await?;
    let host_items = listed_host_items(store, &tagged, &mentioned).await?;
    // A issue ou PR citado entra como marcação: os itens que o citam viram candidatas.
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
    // Num complemento, o modelo vê o que a mensagem já gravou e o que espera a resposta.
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
                // Anexo sumido não trava a fila: organiza sem ele.
                Err(StoreError::NotFound) => {}
                Err(e) => return Err(e),
            }
        }
    }

    // Nada a mandar (só imagem, e o modelo não vê imagens): organizada sem itens, sem chamada.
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
                    // Cancelada: nada é gravado; quem cancelou decide o estado da nota.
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
    // Depois de uma resposta, lista vazia retrataria o item pendente sem pôr nada no lugar,
    // mesmo trazendo uma pergunta nova. Sem item pendente, zero itens é a resposta certa.
    if answered.is_some() && draft.claims.is_empty() && !pending.is_empty() {
        return fail(store, id, StructureFailure::InvalidResponse, clock.now()).await;
    }

    let now = clock.now();
    let (provider, model_name) = model.identity();
    let author = Author::Model {
        provider,
        model: model_name,
    };
    let Some(mut batch) = to_batch(store, draft, &candidates, id, author.clone(), now).await?
    else {
        return fail(store, id, StructureFailure::InvalidResponse, now).await;
    };
    if let Some((q, _)) = answered {
        batch.answers = Some(q.id);
        // Quem completa a resposta retrata o que ela substitui.
        batch.retractions = pending_retractions(store, q.id, id, author, now).await?;
    }
    let question_id = batch.question.as_ref().map(|q| q.id);
    let claim_ids = batch.claims.iter().map(|c| c.id).collect();
    // O lote grava o próximo estado na mesma transação.
    match store.commit_batch(&batch).await {
        Ok(()) => Ok(StructureOutcome::Stored {
            message: id,
            claims: claim_ids,
            question: question_id,
        }),
        Err(StoreError::Conflict) => {
            let asked = store.questions_of_message(id).await?;
            let open = asked.iter().any(|a| a.resolution.is_none());
            // Conta toda pergunta, resolvida ou não: mensagem que só perguntou também foi gravada.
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
                // Conflito por outro motivo (ex.: nome de entidade tomado): segue tentável.
                return fail(store, id, StructureFailure::InvalidResponse, now).await;
            }
            // Outra execução já gravou este lote: só acerta o estado.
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

/// Se `retry` aceitaria a mensagem: Unstructured, ou Structured sem nenhum item nem pergunta
/// (organizada com zero itens). Com itens ou pergunta, um lote novo seria recusado pela Store.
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

/// Volta para Waiting uma mensagem que `retryable` aceita; outra é `Conflict`.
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

/// O que a nota traz para o prompt: ela, o que marca, os itens do GitHub e as candidatas.
struct Note<'a> {
    message: &'a Message,
    tagged: &'a [Entity],
    host_items: &'a [HostItem],
    candidates: &'a [Claim],
}

/// O prompt e a lista de projetos que o modelo pode usar (sempre com o inbox).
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
    // Issues e PRs aparecem nas candidatas pelo nome: o modelo liga "fechamos a #12" à tarefa.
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
    // O prompt manda usar `inbox` quando nenhum projeto serve: ele sempre é conhecido.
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

/// Citação de issue ou PR no texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ItemTag {
    /// `dono/repo#12`.
    Full(ItemRef),
    /// `#12`: precisa de um repositório só no contexto da nota.
    Bare(u64),
}

/// `dono/repo#12` e `#12` sozinho, como `tag_spans` os acha.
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

/// Os itens que a nota cita, sem repetir. `#12` vale quando a nota marca um projeto só e ele tem
/// um repositório ligado só.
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

/// O que o modelo vê do cache: os itens dos repositórios dos projetos marcados (sem projeto
/// marcado, de todos os ligados) e os citados no texto, passados por `pick_host_items`.
async fn listed_host_items<S: Store + Repos>(
    store: &S,
    tagged: &[Entity],
    mentioned: &[ItemRef],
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
        // shortcut: sem projeto marcado, lê do cache todos os itens de todos os repositórios
        // ligados antes do teto; trocar por uma consulta com limite na porta se o cache crescer.
        repos = store.linked_repos().await?;
    }
    let mut cached = Vec::new();
    for r in &repos {
        cached.extend(store.host_items(r).await?);
    }
    for at in mentioned.iter().filter(|at| !repos.contains(&at.repo)) {
        cached.extend(store.host_item(at).await?);
    }
    Ok(pick_host_items(cached, mentioned, HOST_ITEM_CAP))
}

/// Marcações `#projeto` e `@pessoa`, como `tag_spans` as acha, com o nome sem o sinal e sem
/// as aspas.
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
