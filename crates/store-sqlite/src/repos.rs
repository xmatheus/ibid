//! The `Repos` port over SQLite: links and project colours (INSERT only) and the GitHub cache
//! (overwritten).

use crate::SqliteStore;
use crate::codec::*;
use crate::merges::Merges;
use crate::rows::exists;
use chrono::{DateTime, Utc};
use ibid_core::host::{HostItem, ItemRef, RepoRef};
use ibid_core::ids::EntityId;
use ibid_core::model::{EntityKind, ProjectColor};
use ibid_core::ports::{Repos, StoreError};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::collections::HashSet;

const ITEM: &str = "SELECT repo, number, kind, title, state, url, updated_at, closed_at \
                    FROM host_item";

/// Repositories currently linked, in the order of the row that links each (project, repository);
/// the last row written wins, with the project resolved through merges. `only` limits it to one
/// project (already resolved). A repository appears once.
fn linked(c: &Connection, only: Option<EntityId>) -> R<Vec<RepoRef>> {
    let merges = Merges::load(c)?;
    let mut st =
        c.prepare_cached("SELECT project_id, repo, linked FROM project_repo_log ORDER BY seq")?;
    let rows: Vec<(EntityId, RepoRef, bool)> = st
        .query_map([], |r| {
            Ok((EntityId(r.get(0)?), repo_col(r, 1)?, r.get(2)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut out: Vec<(EntityId, RepoRef, bool)> = Vec::new();
    for (p, repo, on) in rows {
        let p = merges.resolve(p);
        if only.is_some_and(|o| o != p) {
            continue;
        }
        out.retain(|(q, r, _)| !(*q == p && *r == repo));
        out.push((p, repo, on));
    }
    let mut seen = HashSet::new();
    Ok(out
        .into_iter()
        .filter(|(.., on)| *on)
        .filter_map(|(_, r, _)| seen.insert(r.clone()).then_some(r))
        .collect())
}

/// The last colour written for the project (already resolved) or for one merged into it.
fn color(c: &Connection, root: EntityId) -> R<ProjectColor> {
    let merges = Merges::load(c)?;
    let mut st =
        c.prepare_cached("SELECT project_id, color FROM project_color_log ORDER BY seq DESC")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        if merges.resolve(EntityId(r.get(0)?)) == root {
            return Ok(ProjectColor::from_text(&r.get::<_, String>(1)?));
        }
    }
    Ok(ProjectColor::Default)
}

fn repo_col(r: &Row, i: usize) -> rusqlite::Result<RepoRef> {
    r.get::<_, String>(i)?.parse().map_err(|e| bad(i, e))
}

/// SQLite stores signed integers: a number above i64::MAX is an error, not returned altered.
fn number(n: u64) -> rusqlite::Result<i64> {
    i64::try_from(n).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

fn item_row(r: &Row) -> rusqlite::Result<HostItem> {
    Ok(HostItem {
        at: ItemRef {
            repo: repo_col(r, 0)?,
            number: u64::try_from(r.get::<_, i64>(1)?).map_err(|e| bad(1, e))?,
        },
        kind: get_word(r, 2)?,
        title: r.get(3)?,
        state: get_word(r, 4)?,
        url: r.get(5)?,
        updated_at: get_ts(r, 6)?,
        closed_at: match r.get::<_, Option<String>>(7)? {
            Some(_) => Some(get_ts(r, 7)?),
            None => None,
        },
    })
}

impl Repos for SqliteStore {
    async fn set_repo_link(
        &self,
        project: EntityId,
        repo: &RepoRef,
        linked_now: bool,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.write(|c| {
            let is_project = exists(
                c,
                "SELECT 1 FROM entities WHERE id = ?1 AND kind = ?2",
                params![project.0, word(&EntityKind::Project)?],
            )?;
            if !is_project {
                return Err(StoreError::NotFound.into());
            }
            let target = Merges::load(c)?.resolve(project);
            if linked(c, Some(target))?.contains(repo) != linked_now {
                c.execute(
                    "INSERT INTO project_repo_log (project_id, repo, linked, at, device_id) \
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        project.0,
                        repo.to_string(),
                        linked_now,
                        ts(at),
                        self.device.0
                    ],
                )?;
            }
            Ok(())
        })
    }

    async fn repos_of_project(&self, project: EntityId) -> Result<Vec<RepoRef>, StoreError> {
        self.read(|c| linked(c, Some(Merges::load(c)?.resolve(project))))
    }

    async fn linked_repos(&self) -> Result<Vec<RepoRef>, StoreError> {
        self.read(|c| linked(c, None))
    }

    async fn put_host_items(&self, items: &[HostItem]) -> Result<(), StoreError> {
        self.write(|c| {
            let mut st = c.prepare_cached(
                "INSERT INTO host_item \
                 (repo, number, kind, title, state, url, updated_at, closed_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
                 ON CONFLICT(repo, number) DO UPDATE SET kind = excluded.kind, \
                 title = excluded.title, state = excluded.state, \
                 url = excluded.url, updated_at = excluded.updated_at, \
                 closed_at = excluded.closed_at",
            )?;
            for i in items {
                st.execute(params![
                    i.at.repo.to_string(),
                    number(i.at.number)?,
                    word(&i.kind)?,
                    i.title,
                    word(&i.state)?,
                    i.url,
                    ts(i.updated_at),
                    i.closed_at.map(ts),
                ])?;
            }
            Ok(())
        })
    }

    async fn host_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, StoreError> {
        self.read(|c| {
            let mut st = c.prepare_cached(&format!(
                "{ITEM} WHERE repo = ?1 ORDER BY updated_at DESC, number DESC"
            ))?;
            let v = st
                .query_map([repo.to_string()], item_row)?
                .collect::<Result<_, _>>()?;
            Ok(v)
        })
    }

    async fn host_item(&self, at: &ItemRef) -> Result<Option<HostItem>, StoreError> {
        self.read(|c| {
            let mut st = c.prepare_cached(&format!("{ITEM} WHERE repo = ?1 AND number = ?2"))?;
            Ok(st
                .query_row(params![at.repo.to_string(), number(at.number)?], item_row)
                .optional()?)
        })
    }

    async fn last_read(&self, repo: &RepoRef) -> Result<Option<DateTime<Utc>>, StoreError> {
        self.read(|c| {
            Ok(c.query_row(
                "SELECT at FROM host_read WHERE repo = ?1",
                [repo.to_string()],
                |r| get_ts(r, 0),
            )
            .optional()?)
        })
    }

    async fn set_project_color(
        &self,
        project: EntityId,
        color_now: ProjectColor,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.write(|c| {
            let is_project = exists(
                c,
                "SELECT 1 FROM entities WHERE id = ?1 AND kind = ?2",
                params![project.0, word(&EntityKind::Project)?],
            )?;
            if !is_project {
                return Err(StoreError::NotFound.into());
            }
            let root = Merges::load(c)?.resolve(project);
            if color(c, root)? != color_now {
                c.execute(
                    "INSERT INTO project_color_log (project_id, color, at, device_id) \
                     VALUES (?1, ?2, ?3, ?4)",
                    params![project.0, color_now.as_str(), ts(at), self.device.0],
                )?;
            }
            Ok(())
        })
    }

    async fn project_color(&self, project: EntityId) -> Result<ProjectColor, StoreError> {
        self.read(|c| color(c, Merges::load(c)?.resolve(project)))
    }

    async fn set_last_read(&self, repo: &RepoRef, at: DateTime<Utc>) -> Result<(), StoreError> {
        self.write(|c| {
            c.execute(
                "INSERT INTO host_read (repo, at) VALUES (?1, ?2) \
                 ON CONFLICT(repo) DO UPDATE SET at = excluded.at",
                params![repo.to_string(), ts(at)],
            )?;
            Ok(())
        })
    }
}
