//! A visão de um projeto: os itens vigentes agrupados por tipo.

use crate::ids::{ClaimId, EntityId};
use crate::model::{Claim, ClaimKind};
use crate::ports::{Store, StoreError};
use crate::state::{Standing, standing};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectView {
    pub decisions: Vec<Claim>,
    pub open_tasks: Vec<Claim>,
    pub open_questions: Vec<Claim>,
    pub facts: Vec<Claim>,
    pub ideas: Vec<Claim>,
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

/// Estado de cada item dado. `standing` ignora relação cujo `from` não conhece:
/// carrega antes quem substituiu ou concluiu, mesmo vindo de outro projeto.
pub(crate) async fn standings<S: Store>(
    store: &S,
    claims: &[Claim],
) -> Result<HashMap<ClaimId, Standing>, StoreError> {
    let mut pool = claims.to_vec();
    let ids: Vec<ClaimId> = pool.iter().map(|c| c.id).collect();
    let relations = store.relations_touching(&ids).await?;
    let mut known: HashSet<ClaimId> = ids.into_iter().collect();
    let mut loaded = HashSet::new();
    for r in &relations {
        if !known.contains(&r.from) && loaded.insert(r.message) {
            for c in store.claims_of_message(r.message).await? {
                if known.insert(c.id) {
                    pool.push(c);
                }
            }
        }
    }
    Ok(standing(&pool, &relations, &store.retractions().await?))
}

/// Itens vigentes do projeto (já com as fusões), agrupados.
pub async fn load_project<S: Store>(
    store: &S,
    project: EntityId,
) -> Result<ProjectView, StoreError> {
    let claims = store.claims_of_entity(project).await?;
    let st = standings(store, &claims).await?;
    let current = claims
        .into_iter()
        .filter(|c| st.get(&c.id) == Some(&Standing::Current))
        .collect();
    Ok(project_view(current))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{DeviceId, MessageId};
    use crate::model::Author;
    use chrono::{DateTime, Duration, NaiveDate, Utc};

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
        let (a, b) = (
            claim(ClaimKind::Fact, "primeiro", 1, None),
            claim(ClaimKind::Fact, "segundo", 2, None),
        );
        assert_eq!(
            texts(&project_view(vec![b, a]).facts),
            ["primeiro", "segundo"]
        );
    }
}
