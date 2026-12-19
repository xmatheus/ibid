//! A visão de um projeto: os itens vigentes agrupados por tipo, as issues e PRs abertos dos
//! repositórios ligados e o aviso "possivelmente vencido".

use crate::host::{HostItem, HostState, ItemRef, item_ref_of, stale};
use crate::ids::{ClaimId, EntityId, MessageId};
use crate::model::{Claim, ClaimKind, EntityKind};
use crate::ports::{Repos, Store, StoreError};
use crate::state::Standing;
use crate::usecases::standings;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostItemView {
    pub item: HostItem,
    /// Itens vigentes que o citam.
    pub citing: Vec<Claim>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectView {
    pub decisions: Vec<Claim>,
    pub open_tasks: Vec<Claim>,
    pub open_questions: Vec<Claim>,
    pub facts: Vec<Claim>,
    pub ideas: Vec<Claim>,
    /// Issues e PRs abertos dos repositórios ligados, do atualizado por último para o primeiro.
    pub host_items: Vec<HostItemView>,
    /// Itens vigentes do projeto com aviso: (id do item, issue ou PR que fechou depois dele).
    pub stale: Vec<(ClaimId, HostItem)>,
}

/// Agrupa itens vigentes. Tarefas por prazo (sem prazo no fim); o resto por data de criação.
/// Ordenação estável: empate mantém a ordem de criação, depois a de entrada.
pub fn project_view(mut current: Vec<Claim>) -> ProjectView {
    current.sort_by_key(|c| c.created_at);
    let mut v = ProjectView::default();
    for c in current {
        match c.kind {
            ClaimKind::Decision => v.decisions.push(c),
            ClaimKind::Task => v.open_tasks.push(c),
            ClaimKind::Question => v.open_questions.push(c),
            ClaimKind::Fact => v.facts.push(c),
            ClaimKind::Idea => v.ideas.push(c),
        }
    }
    v.open_tasks.sort_by_key(|c| (c.due.is_none(), c.due));
    v
}

/// Junta à visão os itens do GitHub. `open`: itens abertos dos repositórios ligados; `refs`: as
/// entidades Issue/PullRequest pelo item que nomeiam; `cached`: os itens do cache que os itens
/// vigentes citam, em qualquer estado. Um item vigente cita um do GitHub quando uma das suas
/// entidades o nomeia. `stale`: itens vigentes na ordem da visão; os citados, por referência.
pub fn with_host(
    mut v: ProjectView,
    mut open: Vec<HostItem>,
    refs: &HashMap<EntityId, ItemRef>,
    cached: &[HostItem],
) -> ProjectView {
    let cites = |c: &Claim, at: &ItemRef| c.entities.iter().any(|e| refs.get(e) == Some(at));
    let claims: Vec<&Claim> = [
        &v.decisions,
        &v.open_tasks,
        &v.open_questions,
        &v.facts,
        &v.ideas,
    ]
    .into_iter()
    .flatten()
    .collect();
    // Vários repositórios: a ordem do cache vale só dentro de cada um.
    open.sort_by_key(|i| std::cmp::Reverse((i.updated_at, i.at.number)));
    let host_items = open
        .into_iter()
        .map(|item| HostItemView {
            citing: claims
                .iter()
                .filter(|c| cites(c, &item.at))
                .map(|c| (*c).clone())
                .collect(),
            item,
        })
        .collect();
    let mut cached = cached.to_vec();
    cached.sort_by_cached_key(|i| (i.at.repo.to_string(), i.at.number));
    let stale = claims
        .iter()
        .flat_map(|c| {
            cached
                .iter()
                .filter(|i| cites(c, &i.at) && stale(i, c.created_at))
                .map(|i| (c.id, i.clone()))
        })
        .collect();
    v.host_items = host_items;
    v.stale = stale;
    v
}

/// Itens vigentes do projeto (já com as fusões), agrupados, com as issues e PRs do cache.
pub async fn load_project<S: Store + Repos>(
    store: &S,
    project: EntityId,
) -> Result<ProjectView, StoreError> {
    let claims = store.claims_of_entity(project).await?;
    let st = standings(store, &claims).await?;
    let current: Vec<Claim> = claims
        .into_iter()
        .filter(|c| st.get(&c.id) == Some(&Standing::Current))
        .collect();
    let mut open = Vec::new();
    for repo in store.repos_of_project(project).await? {
        open.extend(
            store
                .host_items(&repo)
                .await?
                .into_iter()
                .filter(|i| i.state == HostState::Open),
        );
    }
    view_with_cache(store, current, open).await
}

/// A visão dos itens vigentes dados, com `open` (os itens abertos dos repositórios ligados) e os
/// itens do cache que eles citam.
pub(crate) async fn view_with_cache<S: Store + Repos>(
    store: &S,
    current: Vec<Claim>,
    open: Vec<HostItem>,
) -> Result<ProjectView, StoreError> {
    let mut refs = HashMap::new();
    let mut cached = Vec::new();
    for e in current.iter().flat_map(|c| &c.entities) {
        if refs.contains_key(e) {
            continue;
        }
        let Some(entity) = store.entity(*e).await? else {
            continue;
        };
        let Some(at) = item_ref_of(&entity) else {
            continue;
        };
        if !refs.values().any(|r| *r == at)
            && let Some(item) = store.host_item(&at).await?
        {
            cached.push(item);
        }
        refs.insert(*e, at);
    }
    Ok(with_host(project_view(current), open, &refs, &cached))
}

/// O aviso "possivelmente vencido" pelo cache, para a conversa inteira: cada issue ou PR que
/// fechou, com as mensagens que têm um item vigente que o cita, escrito antes de ele fechar (na
/// ordem das mensagens). Vale depois de reiniciar, de uma leitura pela CLI, de reabrir, desfazer
/// ou apagar, porque é refeito a cada vez.
pub async fn stale_notes<S: Store + Repos>(
    store: &S,
) -> Result<Vec<(HostItem, Vec<MessageId>)>, StoreError> {
    let mut out = Vec::new();
    for kind in [EntityKind::Issue, EntityKind::PullRequest] {
        for e in store.entities(kind).await? {
            let Some(at) = item_ref_of(&e) else {
                continue;
            };
            let Some(item) = store.host_item(&at).await? else {
                continue;
            };
            let claims = store.claims_of_entity(e.id).await?;
            let st = standings(store, &claims).await?;
            let mut messages: Vec<MessageId> = claims
                .iter()
                .filter(|c| st.get(&c.id) == Some(&Standing::Current) && stale(&item, c.created_at))
                .map(|c| c.message)
                .collect();
            messages.sort_by_key(|m| m.0);
            messages.dedup();
            if !messages.is_empty() {
                out.push((item, messages));
            }
        }
    }
    out.sort_by_cached_key(|(i, _)| (i.at.repo.to_string(), i.at.number));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{HostItemKind, HostState};
    use crate::ids::{ClaimId, DeviceId, MessageId};
    use crate::model::Author;
    use chrono::{DateTime, Duration, NaiveDate, Utc};
    use std::collections::HashMap;

    fn t0() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-18T14:00:00Z")
            .unwrap()
            .to_utc()
    }

    fn claim(kind: ClaimKind, text: &str, mins: i64, due: Option<&str>) -> Claim {
        let at = t0() + Duration::minutes(mins);
        Claim {
            id: ClaimId::new(at),
            device: DeviceId::new(at),
            message: MessageId::new(at),
            kind,
            text: text.into(),
            entities: vec![],
            created_at: at,
            due: due.map(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap()),
            author: Author::User,
            pending_on: None,
        }
    }

    fn texts(v: &[Claim]) -> Vec<&str> {
        v.iter().map(|c| c.text.as_str()).collect()
    }

    #[test]
    fn view_groups_by_kind_and_sorts_tasks_by_due() {
        let view = project_view(vec![
            claim(ClaimKind::Task, "sem prazo", 1, None),
            claim(ClaimKind::Task, "depois", 2, Some("2026-12-30")),
            claim(ClaimKind::Decision, "Banco: SQLite", 6, None),
            claim(ClaimKind::Task, "antes", 3, Some("2026-12-20")),
            claim(
                ClaimKind::Task,
                "mesmo dia, criada depois",
                5,
                Some("2026-12-20"),
            ),
            claim(ClaimKind::Question, "Qual a migração?", 4, None),
            claim(ClaimKind::Fact, "O João não é só o contato", 8, None),
            claim(ClaimKind::Idea, "Ação em lote", 7, None),
        ]);
        assert_eq!(
            texts(&view.open_tasks),
            ["antes", "mesmo dia, criada depois", "depois", "sem prazo"]
        );
        assert_eq!(texts(&view.decisions), ["Banco: SQLite"]);
        assert_eq!(texts(&view.open_questions), ["Qual a migração?"]);
        assert_eq!(texts(&view.facts), ["O João não é só o contato"]);
        assert_eq!(texts(&view.ideas), ["Ação em lote"]);
    }

    #[test]
    fn view_orders_by_created_at_not_by_input_or_id() {
        let (a, mut b) = (
            claim(ClaimKind::Fact, "primeiro", 1, None),
            claim(ClaimKind::Fact, "segundo", 2, None),
        );
        // O mais novo tem o id menor: ordenar por id daria o contrário.
        b.id = ClaimId::new(t0() - Duration::days(1));
        assert_eq!(
            texts(&project_view(vec![b, a]).facts),
            ["primeiro", "segundo"]
        );
    }

    fn item(at: &str, state: HostState, closed: Option<&str>, updated_mins: i64) -> HostItem {
        let t = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().to_utc();
        HostItem {
            at: at.parse().unwrap(),
            kind: HostItemKind::PullRequest,
            title: "Migração".into(),
            state,
            url: String::new(),
            updated_at: t0() + Duration::minutes(updated_mins),
            closed_at: closed.map(t),
        }
    }

    fn citing(mut c: Claim, e: EntityId) -> Claim {
        c.entities.push(e);
        c
    }

    #[test]
    fn view_lists_open_items_with_their_citing_claims() {
        let (pr12, issue3) = (EntityId::new(t0()), EntityId::new(t0()));
        let refs = HashMap::from([
            (pr12, "acme/site#12".parse().unwrap()),
            (issue3, "acme/api-de-notas#3".parse().unwrap()),
        ]);
        let a = citing(claim(ClaimKind::Task, "Revisar a ação", 2, None), pr12);
        let b = citing(
            claim(ClaimKind::Fact, "A migração não é só isso", 1, None),
            pr12,
        );
        let other = claim(ClaimKind::Idea, "Sem citação", 3, None);
        let open = vec![
            item("acme/api-de-notas#3", HostState::Open, None, 1),
            item("acme/site#12", HostState::Open, None, 5),
            item("acme/site#9", HostState::Open, None, 5),
        ];
        let v = with_host(project_view(vec![a, b, other]), open, &refs, &[]);
        let shown: Vec<(String, Vec<&str>)> = v
            .host_items
            .iter()
            .map(|h| (h.item.at.to_string(), texts(&h.citing)))
            .collect();
        // Do atualizado por último para o primeiro; empate, número maior antes.
        assert_eq!(
            shown,
            [
                (
                    "acme/site#12".into(),
                    vec!["Revisar a ação", "A migração não é só isso"]
                ),
                ("acme/site#9".into(), vec![]),
                ("acme/api-de-notas#3".into(), vec![]),
            ]
        );
        assert!(v.stale.is_empty());
    }

    #[test]
    fn stale_only_when_closed_after_the_item() {
        let pr = EntityId::new(t0());
        let refs = HashMap::from([(pr, "acme/site#12".parse().unwrap())]);
        // Item das 14h citando a #12.
        let c = citing(claim(ClaimKind::Decision, "Banco: SQLite", 0, None), pr);
        let stale_with = |cached: HostItem| {
            with_host(project_view(vec![c.clone()]), vec![], &refs, &[cached]).stale
        };
        let late = item(
            "acme/site#12",
            HostState::Closed,
            Some("2026-12-18T15:00:00Z"),
            60,
        );
        assert_eq!(stale_with(late.clone()), [(c.id, late)]);
        let early = item(
            "acme/site#12",
            HostState::Merged,
            Some("2026-12-18T13:00:00Z"),
            0,
        );
        assert!(stale_with(early).is_empty());
        let reopened = item("acme/site#12", HostState::Open, None, 90);
        assert!(stale_with(reopened).is_empty());
        // Item do cache que nenhum item vigente cita não conta.
        let other = item(
            "acme/site#13",
            HostState::Closed,
            Some("2026-12-18T15:00:00Z"),
            60,
        );
        assert!(stale_with(other).is_empty());
    }
}
