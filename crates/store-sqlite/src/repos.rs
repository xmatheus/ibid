//! The `Repos` port over SQLite: links (INSERT only) and the GitHub cache (overwritten).

use crate::SqliteStore;
use crate::codec::*;
use crate::merges::Merges;
use crate::rows::load_entity;
use chrono::{DateTime, Utc};
use ibid_core::host::{
    Capped, HostItem, HostItemKind, HostState, HostSummary, ItemRef, RepoRef, SCORE_DIGITS,
    TitleStats, title_words,
};
use ibid_core::ids::EntityId;
use ibid_core::model::EntityKind;
use ibid_core::ports::{Repos, StoreError};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::collections::HashSet;

/// A JSON array of these strings: one parameter, however many there are.
fn json_list<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
    serde_json::Value::from(items.into_iter().collect::<Vec<_>>()).to_string()
}

/// Rewrites the words of one cached title (`host_item_word`).
fn put_title_words(c: &Connection, repo: &str, number: i64, title: &str) -> R<()> {
    c.prepare_cached("DELETE FROM host_item_word WHERE repo = ?1 AND number = ?2")?
        .execute(params![repo, number])?;
    let mut st =
        c.prepare_cached("INSERT INTO host_item_word (word, repo, number) VALUES (?1, ?2, ?3)")?;
    for w in title_words(title) {
        st.execute(params![w, repo, number])?;
    }
    Ok(())
}

/// Writes the words of every title already cached: the migration to version 7.
pub(crate) fn fill_title_words(c: &Connection) -> R<()> {
    let mut st = c.prepare("SELECT repo, number, title FROM host_item")?;
    let rows: Vec<(String, i64, String)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (repo, number, title) in rows {
        put_title_words(c, &repo, number, &title)?;
    }
    Ok(())
}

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

/// The account of the repository's last row; None = the active one.
fn account(c: &Connection, repo: &RepoRef) -> R<Option<String>> {
    let last: Option<Option<String>> = c
        .prepare_cached(
            "SELECT login FROM repo_account_log WHERE repo = ?1 ORDER BY seq DESC LIMIT 1",
        )?
        .query_row([repo.to_string()], |r| r.get(0))
        .optional()?;
    Ok(last.flatten())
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
            let Some(e) = load_entity(c, project)?.filter(|e| e.kind == EntityKind::Project) else {
                return Err(StoreError::NotFound.into());
            };
            if linked_now && e.is_inbox() {
                return Err(StoreError::Conflict.into());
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

    async fn set_repo_account(
        &self,
        repo: &RepoRef,
        login: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.write(|c| {
            if account(c, repo)?.as_deref() != login {
                c.execute(
                    "INSERT INTO repo_account_log (repo, login, at, device_id) \
                     VALUES (?1, ?2, ?3, ?4)",
                    params![repo.to_string(), login, ts(at), self.device.0],
                )?;
            }
            Ok(())
        })
    }

    async fn repo_account(&self, repo: &RepoRef) -> Result<Option<String>, StoreError> {
        self.read(|c| account(c, repo))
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
                put_title_words(c, &i.at.repo.to_string(), number(i.at.number)?, &i.title)?;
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

    async fn host_summary(
        &self,
        repo: &RepoRef,
        since: DateTime<Utc>,
        open: usize,
        closed: usize,
    ) -> Result<HostSummary, StoreError> {
        let name = repo.to_string();
        let lim = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
        self.read(|c| {
            let (open_word, issue) = (word(&HostState::Open)?, word(&HostItemKind::Issue)?);
            let (issues, prs, closed_n): (i64, i64, i64) = c
                .prepare_cached(
                    "SELECT coalesce(sum(state = ?2 AND kind = ?3), 0), \
                     coalesce(sum(state = ?2 AND kind <> ?3), 0), \
                     coalesce(sum(state <> ?2 AND closed_at >= ?4), 0) \
                     FROM host_item WHERE repo = ?1",
                )?
                .query_row(params![name, open_word, issue, ts(since)], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?;
            let open = c
                .prepare_cached(&format!(
                    "{ITEM} WHERE repo = ?1 AND state = ?2 \
                     ORDER BY updated_at DESC, number DESC LIMIT ?3"
                ))?
                .query_map(params![name, open_word, lim(open)], item_row)?
                .collect::<Result<_, _>>()?;
            let closed = c
                .prepare_cached(&format!(
                    "{ITEM} WHERE repo = ?1 AND state <> ?2 AND closed_at >= ?3 \
                     ORDER BY closed_at DESC, updated_at DESC, number DESC LIMIT ?4"
                ))?
                .query_map(params![name, open_word, ts(since), lim(closed)], item_row)?
                .collect::<Result<_, _>>()?;
            let n = |v: i64| usize::try_from(v).unwrap_or(0);
            Ok(HostSummary {
                open,
                issues: n(issues),
                prs: n(prs),
                closed,
                closed_n: n(closed_n),
            })
        })
    }

    async fn host_items_sharing(
        &self,
        repos: &[RepoRef],
        words: &HashSet<String>,
        limit: usize,
    ) -> Result<(Vec<HostItem>, TitleStats), StoreError> {
        let repo_names: Vec<String> = repos.iter().map(ToString::to_string).collect();
        let repos_json = json_list(repo_names.iter().map(String::as_str));
        let words_json = json_list(words.iter().map(String::as_str));
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.read(|c| {
            let items: i64 = c
                .prepare_cached(
                    "SELECT count(*) FROM host_item \
                     WHERE repo IN (SELECT value FROM json_each(?1))",
                )?
                .query_row([&repos_json], |r| r.get(0))?;
            let mut stats = TitleStats {
                items: usize::try_from(items).unwrap_or(0),
                ..TitleStats::default()
            };
            let mut st = c.prepare_cached(
                "SELECT word, count(*) FROM host_item_word \
                 WHERE word IN (SELECT value FROM json_each(?1)) \
                 AND repo IN (SELECT value FROM json_each(?2)) GROUP BY word",
            )?;
            for row in st.query_map([&words_json, &repos_json], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })? {
                let (w, n) = row?;
                stats.titles_with.insert(w, usize::try_from(n).unwrap_or(0));
            }
            // Each shared word's weight goes in as a JSON object; SQLite sums and orders.
            let weights: serde_json::Map<String, serde_json::Value> = stats
                .titles_with
                .keys()
                .map(|w| (w.clone(), stats.weight(w).into()))
                .collect();
            let weights = serde_json::Value::Object(weights).to_string();
            let mut st = c.prepare_cached(&format!(
                "SELECT h.repo, h.number, h.kind, h.title, h.state, h.url, h.updated_at, \
                 h.closed_at FROM host_item_word w \
                 JOIN json_each(?1) j ON j.key = w.word \
                 JOIN host_item h ON h.repo = w.repo AND h.number = w.number \
                 WHERE w.repo IN (SELECT value FROM json_each(?2)) AND h.state = ?3 \
                 GROUP BY h.repo, h.number \
                 ORDER BY round(sum(j.value), {SCORE_DIGITS}) DESC, h.updated_at DESC, \
                 h.number DESC, \
                 (SELECT r.key FROM json_each(?2) r WHERE r.value = h.repo) LIMIT ?4"
            ))?;
            let open = word(&ibid_core::host::HostState::Open)?;
            let top = st
                .query_map(params![weights, repos_json, open, limit], item_row)?
                .collect::<Result<_, _>>()?;
            Ok((top, stats))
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

    async fn forget_host_items(&self, items: &[ItemRef]) -> Result<(), StoreError> {
        self.write(|c| {
            let mut st =
                c.prepare_cached("DELETE FROM host_item WHERE repo = ?1 AND number = ?2")?;
            let mut words =
                c.prepare_cached("DELETE FROM host_item_word WHERE repo = ?1 AND number = ?2")?;
            for at in items {
                st.execute(params![at.repo.to_string(), number(at.number)?])?;
                words.execute(params![at.repo.to_string(), number(at.number)?])?;
            }
            Ok(())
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

    async fn read_cap(&self, repo: &RepoRef) -> Result<Option<Capped>, StoreError> {
        self.read(|c| {
            Ok(c.query_row(
                "SELECT open FROM host_cap WHERE repo = ?1",
                [repo.to_string()],
                |r| {
                    let open = match r.get::<_, Option<i64>>(0)? {
                        Some(n) => Some(u64::try_from(n).map_err(|e| bad(0, e))?),
                        None => None,
                    };
                    Ok(Capped { open })
                },
            )
            .optional()?)
        })
    }

    async fn set_read_cap(&self, repo: &RepoRef, cap: Option<Capped>) -> Result<(), StoreError> {
        self.write(|c| {
            match cap {
                Some(Capped { open }) => c.execute(
                    "INSERT INTO host_cap (repo, open) VALUES (?1, ?2) \
                     ON CONFLICT(repo) DO UPDATE SET open = excluded.open",
                    params![repo.to_string(), open.map(number).transpose()?],
                )?,
                None => c.execute("DELETE FROM host_cap WHERE repo = ?1", [repo.to_string()])?,
            };
            Ok(())
        })
    }
}
