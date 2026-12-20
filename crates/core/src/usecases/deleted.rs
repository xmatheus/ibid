//! What «Excluídos» lists: the deleted notes and single items, newest first.

use super::lines::parts_of;
use super::project_trash::items_at_exclusion;
use super::timeline::card_with;
use crate::card::card_lines;
use crate::deleted::{Deleted, DeletedItem, DeletedNote, DeletedProject, deleted_items};
use crate::ids::{ClaimId, MessageId};
use crate::model::{Author, RetractionTarget};
use crate::ports::{Store, StoreError};
use crate::state::active_retractions;

/// The notes deleted whole (as the chat's card says: `Card::undone`) and the items deleted alone
/// from the others, each once (`deleted_items`), newest first. Reads only the notes that have an
/// item retracted by the person.
pub async fn deleted<S: Store>(store: &S) -> Result<Vec<Deleted>, StoreError> {
    let excluded = store.excluded_projects().await?;
    // What a project's exclusion retracted is listed as the project, not item by item.
    let (all, held) = super::standing::seen_and_held(store).await?;
    let mut retractions = all.clone();
    retractions.retain(|r| !held.contains(&r.id));
    let mut out = Vec::new();
    let active = if excluded.is_empty() {
        Vec::new()
    } else {
        super::standing::in_force(store).await?
    };
    for (project, at) in excluded {
        let items = items_at_exclusion(store, project.id, at, &active).await?;
        out.push(Deleted::Project(DeletedProject { project, items, at }));
    }
    let mut messages: Vec<MessageId> = Vec::new();
    for r in active_retractions(&retractions) {
        let RetractionTarget::Claim(id) = r.target else {
            continue;
        };
        if r.author != Author::User {
            continue;
        }
        if let Some(c) = store.claim(id).await?
            && !messages.contains(&c.message)
        {
            messages.push(c.message);
        }
    }
    for m in messages {
        let Some(card) = card_with(store, m, &all, &held).await? else {
            continue;
        };
        if card.undone {
            // Where it was last: a moved or edited item through its copy (the copy replaces it,
            // by the relation, in the same note).
            let lines = &card.undone_lines;
            let copied = |id| {
                lines.iter().any(|c| {
                    c.claim.message == card.message.id && c.replaces.iter().any(|r| r.id == id)
                })
            };
            let mut projects: Vec<String> = Vec::new();
            for p in lines
                .iter()
                .filter(|l| !copied(l.claim.id))
                .flat_map(|l| &l.projects)
            {
                if !projects.contains(p) {
                    projects.push(p.clone());
                }
            }
            out.push(Deleted::Note(DeletedNote {
                at: card.undone_at.unwrap_or(card.message.sent_at),
                message: card.message,
                projects,
            }));
            continue;
        }
        let own = store.claims_of_message(m).await?;
        let ids: Vec<ClaimId> = own.iter().map(|c| c.id).collect();
        let relations = store.relations_touching(&ids).await?;
        let kept = deleted_items(&own, &relations, &retractions);
        let claims: Vec<_> = kept
            .iter()
            .filter_map(|(id, _)| own.iter().find(|c| c.id == *id).cloned())
            .collect();
        let lines = card_lines(&parts_of(store, claims, &all).await?);
        out.extend(
            lines
                .into_iter()
                .zip(kept)
                .map(|(line, (_, at))| Deleted::Item(Box::new(DeletedItem { line, at }))),
        );
    }
    out.sort_by_key(|d| std::cmp::Reverse(d.at()));
    Ok(out)
}
