//! What the `#` and `@` list of the text field offers. Pure rule: no I/O.

use crate::fold::fold;
use crate::host::{HostItem, HostItemKind, ItemRef, RepoRef};
use crate::model::INBOX_NAME;

/// Items per section.
pub const SECTION_CAP: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    Project {
        name: String,
        open: usize,
        from_host: bool,
    },
    Item(HostItem),
    Person {
        name: String,
    },
    CreateProject(String),
    CreatePerson(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Offers {
    pub projects: Vec<Offer>,
    pub issues: Vec<Offer>,
    pub pulls: Vec<Offer>,
    pub people: Vec<Offer>,
    pub create: Option<Offer>,
}

/// What exists to offer: projects (name, open items, came from GitHub), open issues and PRs
/// from the cache, and people.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MentionSource {
    pub projects: Vec<(String, usize, bool)>,
    pub items: Vec<HostItem>,
    pub people: Vec<String>,
    /// Each linked repository with the name of a project it belongs to (one pair per link).
    pub linked: Vec<(RepoRef, String)>,
}

/// Rank of an offer: 0 starts with the query, 1 contains it, None does not match.
fn rank(text: &str, q: &str) -> Option<u8> {
    let t = fold(text);
    if t.starts_with(q) {
        Some(0)
    } else {
        t.contains(q).then_some(1)
    }
}

/// Those that match, the ones starting with the query first; input order breaks ties.
fn pick<T>(all: impl Iterator<Item = T>, q: &str, key: impl Fn(&T) -> Option<u8>) -> Vec<T> {
    let mut hits: Vec<(u8, T)> = all
        .filter_map(|x| key(&x).or(q.is_empty().then_some(0)).map(|r| (r, x)))
        .collect();
    hits.sort_by_key(|(r, _)| *r);
    hits.into_iter().take(SECTION_CAP).map(|(_, x)| x).collect()
}

/// `sigil` is `#` (projects, issues and PRs) or `@` (people). The query matches ignoring case
/// and accents, at the start or in the middle. A query `14` or `dono/repo#14` puts the cited item
/// first. `create` only appears with a non-empty query and no already existing equal name.
pub fn offers(sigil: char, query: &str, src: &MentionSource) -> Offers {
    let query = query.trim();
    let q = fold(query);
    let mut out = Offers::default();
    if sigil == '@' {
        out.people = pick(src.people.iter(), &q, |p| rank(p, &q))
            .into_iter()
            .map(|name| Offer::Person { name: name.clone() })
            .collect();
        if !query.is_empty() && !src.people.iter().any(|p| fold(p) == q) {
            out.create = Some(Offer::CreatePerson(query.to_owned()));
        }
        return out;
    }
    // How the Store compares the reserved name: "ÍNBOX" is an ordinary project.
    let projects = || {
        src.projects
            .iter()
            .filter(|(n, ..)| n.to_lowercase() != INBOX_NAME)
    };
    out.projects = pick(projects(), &q, |(n, ..)| rank(n, &q))
        .into_iter()
        .map(|(name, open, from_host)| Offer::Project {
            name: name.clone(),
            open: *open,
            from_host: *from_host,
        })
        .collect();
    let wanted: Option<ItemRef> = query.parse().ok();
    let number = (!query.is_empty() && query.bytes().all(|b| b.is_ascii_digit()))
        .then(|| query.parse::<u64>().ok())
        .flatten();
    let names_an_item = wanted.is_some() || number.is_some();
    if !query.is_empty()
        && !names_an_item
        && q != INBOX_NAME
        && !projects().any(|(n, ..)| fold(n) == q)
    {
        out.create = Some(Offer::CreateProject(query.to_owned()));
    }
    let exact = |i: &HostItem| wanted.as_ref() == Some(&i.at) || number == Some(i.at.number);
    let items = |kind| src.items.iter().filter(move |i| i.kind == kind);
    let section = |kind| {
        let v = pick(items(kind), &q, |i| {
            if exact(i) {
                Some(0)
            } else {
                rank(&i.title, &q)
                    .or_else(|| rank(&i.at.to_string(), &q))
                    .map(|r| r + 1)
            }
        });
        v.into_iter().cloned().map(Offer::Item).collect()
    };
    out.issues = section(HostItemKind::Issue);
    out.pulls = section(HostItemKind::PullRequest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::HostState;
    use chrono::{DateTime, Utc};

    fn item(at: &str, kind: HostItemKind, title: &str) -> HostItem {
        HostItem {
            at: at.parse().unwrap(),
            kind,
            title: title.into(),
            state: HostState::Open,
            url: String::new(),
            updated_at: DateTime::parse_from_rfc3339("2026-12-18T13:00:00Z")
                .unwrap()
                .to_utc(),
            closed_at: None::<DateTime<Utc>>,
        }
    }

    fn src() -> MentionSource {
        MentionSource {
            projects: vec![
                ("inbox".into(), 3, false),
                ("blog".into(), 2, false),
                ("água viva".into(), 5, true),
            ],
            items: vec![
                item("acme/site#3", HostItemKind::Issue, "Migração do banco"),
                item("acme/site#14", HostItemKind::Issue, "Ação do menu"),
                item("acme/site#9", HostItemKind::PullRequest, "Não é só cópia"),
            ],
            people: vec!["João".into(), "Maria".into(), "Jorge".into()],
            linked: Vec::new(),
        }
    }

    fn names(v: &[Offer]) -> Vec<String> {
        v.iter()
            .map(|o| match o {
                Offer::Project { name, .. } | Offer::Person { name } => name.clone(),
                Offer::Item(i) => i.at.to_string(),
                Offer::CreateProject(n) | Offer::CreatePerson(n) => n.clone(),
            })
            .collect()
    }

    #[test]
    fn empty_hash_lists_projects_issues_and_pulls_without_inbox() {
        let o = offers('#', "", &src());
        assert_eq!(names(&o.projects), ["blog", "água viva"]);
        assert_eq!(names(&o.issues), ["acme/site#3", "acme/site#14"]);
        assert_eq!(names(&o.pulls), ["acme/site#9"]);
        assert!(o.people.is_empty() && o.create.is_none());
        assert_eq!(
            o.projects[1],
            Offer::Project {
                name: "água viva".into(),
                open: 5,
                from_host: true
            }
        );
    }

    #[test]
    fn matching_ignores_accents_and_case_prefix_first() {
        assert_eq!(names(&offers('#', "AGU", &src()).projects), ["água viva"]);
        let mut s = src();
        s.projects = vec![("meu blog".into(), 0, false), ("blog".into(), 0, false)];
        assert_eq!(
            names(&offers('#', "blo", &s).projects),
            ["blog", "meu blog"]
        );
    }

    #[test]
    fn a_number_puts_that_issue_first() {
        let mut s = src();
        s.items
            .push(item("acme/site#140", HostItemKind::Issue, "Outra"));
        let o = offers('#', "14", &s);
        assert_eq!(names(&o.issues), ["acme/site#14", "acme/site#140"]);
        let o = offers('#', "acme/site#14", &s);
        assert_eq!(names(&o.issues)[0], "acme/site#14");
    }

    #[test]
    fn no_match_offers_only_to_create_and_exact_match_hides_it() {
        let o = offers('#', "relat", &src());
        assert!(o.projects.is_empty() && o.issues.is_empty() && o.pulls.is_empty());
        assert_eq!(o.create, Some(Offer::CreateProject("relat".into())));
        assert_eq!(offers('#', "ÁGUA viva", &src()).create, None);
        assert_eq!(offers('#', "inbox", &src()).create, None);
    }

    #[test]
    fn at_lists_people_and_offers_to_create() {
        let o = offers('@', "jo", &src());
        assert_eq!(names(&o.people), ["João", "Jorge"]);
        assert_eq!(o.create, Some(Offer::CreatePerson("jo".into())));
        assert!(o.projects.is_empty() && o.issues.is_empty());
        assert_eq!(offers('@', "joão", &src()).create, None);
    }

    #[test]
    fn each_section_is_capped_at_eight() {
        let mut s = src();
        s.projects = (0..30)
            .map(|i| (format!("projeto {i}"), 0, false))
            .collect();
        assert_eq!(offers('#', "", &s).projects.len(), SECTION_CAP);
        assert_eq!(offers('#', "proj", &s).projects.len(), SECTION_CAP);
    }

    #[test]
    fn a_number_query_never_offers_to_create_and_plus_is_not_a_number() {
        for q in ["14", "acme/site#14", "99"] {
            assert_eq!(offers('#', q, &src()).create, None, "{q}");
        }
        assert_eq!(
            offers('#', "+14", &src()).create,
            Some(Offer::CreateProject("+14".into()))
        );
        assert!(offers('#', "+14", &src()).issues.is_empty());
    }

    #[test]
    fn empty_at_offers_people_but_no_create() {
        let o = offers('@', "  ", &src());
        assert_eq!(names(&o.people), ["João", "Maria", "Jorge"]);
        assert_eq!(o.create, None);
    }

    #[test]
    fn the_exact_number_beats_a_longer_one_that_came_first() {
        let mut s = src();
        s.items
            .insert(0, item("acme/site#140", HostItemKind::Issue, "Outra"));
        assert_eq!(
            names(&offers('#', "14", &s).issues),
            ["acme/site#14", "acme/site#140"]
        );
    }

    #[test]
    fn the_query_is_trimmed() {
        let o = offers('#', "  agu ", &src());
        assert_eq!(names(&o.projects), ["água viva"]);
        assert_eq!(
            offers('#', " relat ", &src()).create,
            Some(Offer::CreateProject("relat".into()))
        );
    }

    #[test]
    fn a_project_that_only_folds_to_inbox_is_a_normal_offer() {
        let mut s = src();
        s.projects.push(("ÍNBOX".into(), 1, false));
        assert_eq!(
            names(&offers('#', "", &s).projects),
            ["blog", "água viva", "ÍNBOX"]
        );
    }
}
