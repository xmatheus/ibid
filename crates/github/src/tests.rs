use crate::{GhHost, parse};
use chrono::{DateTime, Utc};
use ibid_core::host::{HostItem, HostItemKind, HostState, ItemRef, RepoRef};
use ibid_core::ports::{CodeHost, HostError};
use pollster::block_on;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

fn fixture(name: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

fn t(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().to_utc()
}

fn site() -> RepoRef {
    "acme/site".parse().unwrap()
}

/// A response that is not the expected JSON: never becomes English text inside `Failed`.
fn is_bad<T: std::fmt::Debug>(r: Result<T, HostError>) -> bool {
    matches!(r, Err(HostError::BadResponse))
}

/// An element of the `issues` endpoint, with the fields we read.
fn issue_json(
    number: u64,
    state: &str,
    closed_at: Option<&str>,
    pr: Option<Option<&str>>,
) -> String {
    let q = |o: Option<&str>| o.map_or("null".to_string(), |s| format!("\"{s}\""));
    let pr = pr.map_or(String::new(), |m| {
        format!(r#","pull_request":{{"url":"x","merged_at":{}}}"#, q(m))
    });
    format!(
        r#"{{"repository_url":"https://api.github.com/repos/acme/site","number":{number},"title":"Item {number}","state":"{state}","html_url":"https://github.com/acme/site/issues/{number}","updated_at":"2026-12-10T10:00:00Z","closed_at":{}{pr}}}"#,
        q(closed_at)
    )
}

#[test]
fn parses_issue_and_pr_from_the_issues_endpoint() {
    let got = parse::items(&fixture("issues-open.json"), &site()).unwrap();
    assert_eq!(
        got,
        vec![
            HostItem {
                at: "acme/site#15".parse().unwrap(),
                kind: HostItemKind::PullRequest,
                title: "feat: ação de exportar 🚀".into(),
                state: HostState::Open,
                url: "https://github.com/acme/site/pull/15".into(),
                updated_at: t("2026-12-17T18:30:00Z"),
                closed_at: None,
            },
            HostItem {
                at: "acme/site#12".parse().unwrap(),
                kind: HostItemKind::Issue,
                title: "Migração do banco não é só cópia".into(),
                state: HostState::Open,
                url: "https://github.com/acme/site/issues/12".into(),
                updated_at: t("2026-12-16T12:00:00Z"),
                closed_at: None,
            },
        ]
    );
    let closed = parse::item(&fixture("issue-closed.json"), &item_ref("acme/site#9")).unwrap();
    assert_eq!(closed.kind, HostItemKind::Issue);
    assert_eq!(closed.state, HostState::Closed);
    assert_eq!(closed.closed_at, Some(t("2026-12-02T14:00:00Z")));

    let repos = parse::repos(&fixture("repos-page1.json")).unwrap();
    assert_eq!(
        repos,
        vec![site(), "acme/api-de-notas".parse::<RepoRef>().unwrap()]
    );
}

#[test]
fn closed_pr_with_merged_at_is_merged() {
    let pr = parse::item(&fixture("pr-merged.json"), &item_ref("acme/site#14")).unwrap();
    assert_eq!(pr.at.to_string(), "acme/site#14");
    assert_eq!(pr.kind, HostItemKind::PullRequest);
    assert_eq!(pr.state, HostState::Merged);
    assert_eq!(pr.closed_at, Some(t("2026-12-06T16:00:00Z")));
}

#[test]
fn closed_pr_without_merged_at_is_closed() {
    let json = issue_json(7, "closed", Some("2026-12-09T10:00:00Z"), Some(None));
    let pr = parse::item(&json, &item_ref("acme/site#7")).unwrap();
    assert_eq!(pr.kind, HostItemKind::PullRequest);
    assert_eq!(pr.state, HostState::Closed);
    assert_eq!(pr.closed_at, Some(t("2026-12-09T10:00:00Z")));
    // A merged_at on an issue (not a PR) does not exist; an open PR with merged_at would be
    // incoherent: it stays open.
    let open = issue_json(8, "open", None, Some(Some("2026-12-09T10:00:00Z")));
    assert_eq!(
        parse::item(&open, &item_ref("acme/site#8")).unwrap().state,
        HostState::Open
    );
}

#[test]
fn reads_several_json_arrays_in_a_row() {
    let page = |a: u64, b: u64| {
        format!(
            "[{}]",
            (a..b)
                .map(|n| issue_json(n, "open", None, None))
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    // `--paginate` without `--slurp`: one array per page, glued together or separated by newlines.
    let out = format!("{}{}\n{}\n", page(1, 4), page(4, 6), page(6, 7));
    let got = parse::items(&out, &site()).unwrap();
    assert_eq!(
        got.iter().map(|i| i.at.number).collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5, 6]
    );
    assert_eq!(parse::items("[]", &site()).unwrap(), vec![]);
    let repos = format!(
        "{}\n{}",
        fixture("repos-page1.json"),
        r#"[{"full_name":"acme/outro"}]"#
    );
    assert_eq!(parse::repos(&repos).unwrap().len(), 3);
}

#[test]
fn unknown_fields_are_ignored() {
    let json = issue_json(3, "open", None, None).replacen(
        '{',
        r#"{"reactions":{"+1":2},"novidade_da_api":[1,2,{"x":null}],"#,
        1,
    );
    let got = parse::item(&json, &item_ref("acme/site#3")).unwrap();
    assert_eq!(got.at.number, 3);
    assert_eq!(got.title, "Item 3");
}

#[test]
fn titles_keep_accents_and_emoji_but_not_control_characters() {
    let json = issue_json(4, "open", None, None).replace(
        "Item 4",
        r"Ação\nnão é só \u001b[31mvermelho\t🚀 \u202eavon\u202c\u2066x\u2069\u200e\u200f",
    );
    let got = parse::item(&json, &item_ref("acme/site#4")).unwrap();
    assert_eq!(got.title, "Ação não é só  [31mvermelho 🚀  avon  x   ");
}

#[test]
fn garbage_is_a_bad_response_not_a_panic() {
    let not_found = fixture("not-found.json");
    for out in [
        "<!DOCTYPE html><html><body>Unicorn!</body></html>",
        "",
        "   \n",
        not_found.as_str(),
        "[1, 2]",
        "[{\"number\": 1}]",
        "[] lixo",
    ] {
        assert!(is_bad(parse::items(out, &site())), "items {out:?}");
        assert!(is_bad(parse::repos(out)), "repos {out:?}");
        assert!(
            is_bad(parse::item(out, &item_ref("acme/site#1"))),
            "item {out:?}"
        );
    }
    // An item that cannot be mapped fails the whole call, without skipping the item.
    for bad in [
        issue_json(5, "draft", None, None),
        issue_json(0, "open", None, None),
        issue_json(5, "closed", None, None),
        issue_json(5, "open", None, None).replace("\"number\":5,", ""),
        issue_json(5, "open", None, None).replace("2026-12-10T10:00:00Z", "ontem"),
    ] {
        let page = format!("[{},{bad}]", issue_json(1, "open", None, None));
        assert!(is_bad(parse::items(&page, &site())), "{bad}");
    }
    assert!(is_bad(parse::repos(r#"[{"full_name":"sem barra"}]"#)));
    assert!(is_bad(parse::repos(r#"[{"name":"site"}]"#)));
}

// ---- The adapter, against a fake `gh` ----

static SPAWN: Mutex<()> = Mutex::new(());

/// Serializes the tests that write and run scripts (avoids ETXTBSY: fork with the script still
/// open).
fn lock() -> MutexGuard<'static, ()> {
    SPAWN.lock().unwrap_or_else(|e| e.into_inner())
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Fake `gh` in `dir`: writes argv (one per line) to `dir/argv` and runs `body`.
/// `{D}` becomes `dir`, `{F}` the fixtures directory.
fn fake_gh(dir: &Path, body: &str) -> GhHost {
    let d = dir.display().to_string();
    let body = body
        .replace("{D}", &d)
        .replace("{F}", &fixtures_dir().display().to_string());
    let p = dir.join("gh");
    fs::write(
        &p,
        format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{d}/argv'\n{body}\n"),
    )
    .unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    GhHost::find_in(&[dir.to_path_buf()]).expect("fake gh found")
}

fn argv(dir: &Path) -> Vec<String> {
    fs::read_to_string(dir.join("argv"))
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
}

fn item_ref(s: &str) -> ItemRef {
    s.parse().unwrap()
}

/// Runs every operation and returns the argv of each one.
fn argv_of_every_operation() -> Vec<Vec<String>> {
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(
        dir.path(),
        r#"for a; do last=$a; done
case "$last" in
  --active) exit 0 ;;
  user/*) cat '{F}/repos-page1.json' ;;
  */issues/*) cat '{F}/issue-closed.json' ;;
  */issues\?*) cat '{F}/issues-open.json' ;;
  *) cat '{F}/repo.json' ;;
esac"#,
    );
    let d = dir.path();
    assert_eq!(gh.logged_in(), Ok(true));
    let a1 = argv(d);
    assert_eq!(block_on(gh.repos()).unwrap().len(), 2);
    let a2 = argv(d);
    assert_eq!(block_on(gh.open_items(&site())).unwrap().len(), 2);
    let a3 = argv(d);
    assert_eq!(
        block_on(gh.item(&item_ref("acme/site#9")))
            .unwrap()
            .at
            .number,
        9
    );
    let a4 = argv(d);
    let since = t("2026-12-18T15:04:05.123Z");
    assert_eq!(block_on(gh.changed_items(&site(), since)).unwrap().len(), 2);
    let a5 = argv(d);
    assert_eq!(block_on(gh.open_count(&site())), Ok(412));
    let a6 = argv(d);
    vec![a1, a2, a3, a4, a5, a6]
}

#[test]
fn argv_is_exactly_the_read_only_call() {
    let _g = lock();
    let got = argv_of_every_operation();
    let want: Vec<Vec<&str>> = vec![
        vec!["auth", "status", "--active"],
        vec!["api", "--paginate", "user/repos?per_page=100&sort=pushed"],
        vec![
            "api",
            "repos/acme/site/issues?state=open&sort=updated&direction=desc&per_page=100&page=1",
        ],
        vec!["api", "repos/acme/site/issues/9"],
        vec![
            "api",
            "repos/acme/site/issues?state=all&since=2026-12-18T15:04:05Z&sort=updated&per_page=100&page=1",
        ],
        vec!["api", "repos/acme/site"],
    ];
    assert_eq!(got, want);
}

#[test]
fn no_call_ever_carries_a_write_flag() {
    let _g = lock();
    let forbidden = [
        "-X",
        "--method",
        "-f",
        "-F",
        "--field",
        "--raw-field",
        "--input",
        "--verbose",
        "-i",
        "--include",
    ];
    let mut all = argv_of_every_operation();
    // Error paths too: 404, no login and garbage.
    for stderr in ["gh: Not Found (HTTP 404)\n", "gh auth login\n", ""] {
        let dir = tempfile::tempdir().unwrap();
        let gh = failing_gh(dir.path(), stderr, 1);
        let _ = gh.logged_in();
        all.push(argv(dir.path()));
        let _ = block_on(gh.repos());
        all.push(argv(dir.path()));
        let _ = block_on(gh.open_items(&site()));
        all.push(argv(dir.path()));
        let _ = block_on(gh.item(&item_ref("acme/site#9")));
        all.push(argv(dir.path()));
        let _ = block_on(gh.changed_items(&site(), t("2026-12-18T15:00:00Z")));
        all.push(argv(dir.path()));
        let _ = block_on(gh.open_count(&site()));
        all.push(argv(dir.path()));
    }
    assert_eq!(all.len(), 24);
    for argv in all {
        for a in &argv {
            assert!(!forbidden.iter().any(|f| a.starts_with(f)), "{argv:?}");
        }
    }
}

#[test]
fn a_repo_that_looks_like_a_flag_stays_inside_the_path() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(dir.path(), "echo '[]'");
    let repo: RepoRef = "-x/-y".parse().unwrap();
    assert_eq!(block_on(gh.open_items(&repo)), Ok(vec![]));
    assert_eq!(
        argv(dir.path()),
        [
            "api",
            "repos/-x/-y/issues?state=open&sort=updated&direction=desc&per_page=100&page=1"
        ]
    );
    let _ = block_on(gh.item(&ItemRef { repo, number: 1 }));
    assert_eq!(argv(dir.path()), ["api", "repos/-x/-y/issues/1"]);
}

/// Writes the pages to `dir/p0..pN` and returns the script body that prints them in sequence.
fn pages_body(dir: &Path, pages: &[String]) -> String {
    let mut body = String::new();
    for (i, page) in pages.iter().enumerate() {
        fs::write(dir.join(format!("p{i}")), page).unwrap();
        body.push_str(&format!("cat '{{D}}/p{i}'\n"));
    }
    body
}

fn json_array(items: impl Iterator<Item = String>) -> String {
    format!("[{}]\n", items.collect::<Vec<_>>().join(","))
}

/// Fake `gh` that serves `pages[k-1]` for `page=k` (an empty array past the end) and appends
/// each call's argv, one line, to `dir/log`.
fn paged_gh(dir: &Path, pages: &[String]) -> GhHost {
    for (i, page) in pages.iter().enumerate() {
        fs::write(dir.join(format!("p{}", i + 1)), page).unwrap();
    }
    fake_gh(
        dir,
        r#"echo "$*" >> '{D}/log'
for a; do last=$a; done
n=${last##*page=}
cat "{D}/p$n" 2>/dev/null || echo '[]'"#,
    )
}

fn log(dir: &Path) -> Vec<String> {
    fs::read_to_string(dir.join("log"))
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
}

/// Fake `gh` that serves GitHub's offset paging over open items #1..=#n, newest first: `page=k`
/// with `per_page=p` is items (k-1)*p+1 ..= k*p. With `close`, item #close leaves the list (it was
/// closed) right after the first call. Each call's argv goes to `dir/log`, one line.
fn offset_gh(dir: &Path, n: u64, close: Option<u64>) -> GhHost {
    let lines: Vec<String> = (1..=n).map(|i| issue_json(i, "open", None, None)).collect();
    fs::write(dir.join("items"), lines.join("\n") + "\n").unwrap();
    let close = close.map_or(String::new(), |c| {
        format!("[ \"$k\" = 1 ] && sed -i '{c}d' '{{D}}/items'")
    });
    fake_gh(
        dir,
        &format!(
            r#"echo "$*" >> '{{D}}/log'
for a; do last=$a; done
p=${{last##*per_page=}}; p=${{p%%&*}}
k=${{last##*page=}}
s=$(( (k - 1) * p ))
printf '['; sed -n "$((s + 1)),$((s + p))p" '{{D}}/items' | paste -sd, -; printf ']\n'
{close}
true"#
        ),
    )
}

fn numbers(items: &[HostItem]) -> Vec<u64> {
    items.iter().map(|i| i.at.number).collect()
}

const OPEN: &str = "api repos/acme/site/issues?state=open&sort=updated&direction=desc";

#[test]
fn open_items_read_overlapping_pages_up_to_the_cap_and_stop_at_a_short_one() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let got = block_on(offset_gh(dir.path(), 400, None).open_items(&site())).unwrap();
    assert_eq!(numbers(&got), (1..=300).collect::<Vec<_>>());
    assert_eq!(
        log(dir.path()),
        [
            format!("{OPEN}&per_page=100&page=1"),
            format!("{OPEN}&per_page=99&page=2"),
            format!("{OPEN}&per_page=98&page=3"),
            format!("{OPEN}&per_page=97&page=4"),
        ]
    );

    let dir = tempfile::tempdir().unwrap();
    let got = block_on(offset_gh(dir.path(), 150, None).open_items(&site())).unwrap();
    assert_eq!(numbers(&got), (1..=150).collect::<Vec<_>>());
    assert_eq!(log(dir.path()).len(), 2);
}

/// Each later page asks one item fewer per page, so it starts before the previous one ended: an
/// item closed between two pages shifts the rest up by one, and the overlap still reaches the one
/// that slid back.
#[test]
fn an_item_closed_between_two_pages_skips_no_other_and_repeats_none() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let got = block_on(offset_gh(dir.path(), 250, Some(50)).open_items(&site())).unwrap();
    // #50 was read on page 1 before it closed; #101, which slid back onto page 1's last place, is
    // read by the overlap.
    assert_eq!(numbers(&got), (1..=250).collect::<Vec<_>>());
}

#[test]
fn changed_items_read_overlapping_pages_up_to_the_cap() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let since = t("2026-12-18T15:00:00Z");
    let got = block_on(offset_gh(dir.path(), 600, None).changed_items(&site(), since)).unwrap();
    assert_eq!(numbers(&got), (1..=500).collect::<Vec<_>>());
    let url = |p: u32, k: u32| {
        format!(
            "api repos/acme/site/issues?state=all&since=2026-12-18T15:00:00Z&sort=updated&per_page={p}&page={k}"
        )
    };
    assert_eq!(
        log(dir.path()),
        (1..=6).map(|k| url(101 - k, k)).collect::<Vec<_>>()
    );

    let dir = tempfile::tempdir().unwrap();
    let got = block_on(paged_gh(dir.path(), &["[]".into()]).changed_items(&site(), since)).unwrap();
    assert!(got.is_empty());
    assert_eq!(log(dir.path()), [url(100, 1)]);
}

#[test]
fn open_count_reads_the_repository_and_rejects_garbage() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(
        dir.path(),
        r#"echo '{"full_name":"acme/site","open_issues_count":"x"}'"#,
    );
    assert!(is_bad(block_on(gh.open_count(&site()))));
    let gh = fake_gh(dir.path(), "echo '[]'");
    assert!(is_bad(block_on(gh.open_count(&site()))));
}

#[test]
fn repos_read_every_page() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let repos = |a: u32, b: u32| {
        json_array((a..b).map(|n| format!(r#"{{"full_name":"acme/repo-{n}","private":false}}"#)))
    };
    let body = pages_body(dir.path(), &[repos(0, 100), repos(100, 130)]);
    let got = block_on(fake_gh(dir.path(), &body).repos()).unwrap();
    assert_eq!(got.len(), 130);
    assert_eq!(got[129].to_string(), "acme/repo-129");
}

/// `gh` that fails with `stderr` and exit code `code`, printing the error body to stdout like the
/// real one.
fn failing_gh(dir: &Path, stderr: &str, code: u8) -> GhHost {
    fs::write(dir.join("stderr"), stderr).unwrap();
    fake_gh(
        dir,
        &format!("cat '{{F}}/not-found.json'\ncat '{{D}}/stderr' >&2\nexit {code}"),
    )
}

#[test]
fn not_found_and_no_access_are_not_found() {
    let _g = lock();
    for stderr in [
        "gh: Not Found (HTTP 404)\n",
        "gh: Resource not accessible by integration (HTTP 403)\n",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let gh = failing_gh(dir.path(), stderr, 1);
        assert_eq!(block_on(gh.open_items(&site())), Err(HostError::NotFound));
        assert_eq!(
            block_on(gh.item(&item_ref("acme/site#404"))),
            Err(HostError::NotFound)
        );
    }
}

#[test]
fn rate_limit_is_rate_limited_not_not_found() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let gh = failing_gh(
        dir.path(),
        "gh: API rate limit exceeded for user ID 1234. If you reach out to GitHub Support for help, please include the request ID ABCD:1234. (HTTP 403)\n",
        1,
    );
    assert_eq!(block_on(gh.repos()), Err(HostError::RateLimited));
}

#[test]
fn no_connection_is_offline() {
    let _g = lock();
    for stderr in [
        "error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com\n",
        "Get \"https://api.github.com/user/repos\": dial tcp: lookup api.github.com: no such host\n",
        "dial tcp 140.82.112.6:443: i/o timeout\n",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let gh = failing_gh(dir.path(), stderr, 1);
        assert_eq!(block_on(gh.repos()), Err(HostError::Offline), "{stderr}");
        assert_eq!(
            block_on(gh.open_items(&site())),
            Err(HostError::Offline),
            "{stderr}"
        );
    }
}

#[test]
fn other_failures_are_short_and_clean() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let long = format!(
        "\nsomething odd happened\u{1b}[31m {}\nsegunda linha\n",
        "x".repeat(500)
    );
    let gh = failing_gh(dir.path(), &long, 1);
    match block_on(gh.repos()) {
        Err(HostError::Failed(m)) => {
            assert!(m.starts_with("something odd happened"), "{m}");
            assert_eq!(m.chars().count(), 300);
            assert!(!m.chars().any(char::is_control), "{m:?}");
        }
        other => panic!("{other:?}"),
    }
    // Error without a message: an empty Failed, no phrase invented by the adapter.
    let dir = tempfile::tempdir().unwrap();
    let gh = failing_gh(dir.path(), "  \n", 1);
    assert_eq!(block_on(gh.repos()), Err(HostError::Failed(String::new())));
    // Exit 0 with garbage on stdout is a bad response.
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(dir.path(), "echo '<html>Unicorn!</html>'");
    assert!(is_bad(block_on(gh.repos())));
}

#[test]
fn not_logged_in_is_unavailable() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(
        dir.path(),
        "echo 'You are not logged into any GitHub hosts. To log in, run: gh auth login' >&2\nexit 1",
    );
    assert_eq!(gh.logged_in(), Ok(false));
    assert_eq!(argv(dir.path()), ["auth", "status", "--active"]);

    for (stderr, code) in [
        (
            "To get started with GitHub CLI, please run:  gh auth login\nAlternatively, populate the GH_TOKEN environment variable with a GitHub API authentication token.\n",
            4,
        ),
        ("gh: Bad credentials (HTTP 401)\n", 1),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let gh = failing_gh(dir.path(), stderr, code);
        assert_eq!(
            block_on(gh.repos()),
            Err(HostError::Unavailable),
            "{stderr}"
        );
        assert_eq!(
            block_on(gh.open_items(&site())),
            Err(HostError::Unavailable)
        );
    }
}

#[test]
fn a_gh_that_cannot_be_run_is_not_a_missing_login() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(dir.path(), "exit 0");
    // Found executable, and then it stopped being one (broken install halfway).
    fs::set_permissions(dir.path().join("gh"), fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(block_on(gh.open_items(&site())), Err(HostError::CannotRun));
    assert_eq!(gh.logged_in(), Err(HostError::CannotRun));
}

fn alive(pid: &str) -> bool {
    // A zombie has already died: it only needs someone to reap it.
    fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| {
        s.rsplit_once(')')
            .is_some_and(|(_, rest)| !rest.trim_start().starts_with('Z'))
    })
}

#[test]
fn a_slow_gh_times_out_and_is_killed() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(dir.path(), "sleep 30 &\necho $! > '{D}/pid'\nwait")
        .with_timeout(Duration::from_millis(300));
    let t = Instant::now();
    assert_eq!(block_on(gh.repos()), Err(HostError::Timeout));
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    let pid = fs::read_to_string(dir.path().join("pid")).unwrap();
    let pid = pid.trim();
    let until = Instant::now() + Duration::from_secs(2);
    while alive(pid) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!alive(pid), "the sleep {pid} was left over");
}

#[test]
fn huge_output_is_a_bad_response() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(
        dir.path(),
        "printf '['\nhead -c 40000000 /dev/zero | tr '\\0' ' '\necho ']'",
    );
    assert!(is_bad(block_on(gh.repos())));
}

#[test]
fn gh_missing_is_none() {
    let empty = tempfile::tempdir().unwrap();
    assert!(GhHost::find_in(&[empty.path().to_path_buf()]).is_none());
    assert!(GhHost::find_in(&[]).is_none());
}

#[test]
fn environment_is_passed_through_except_pagers() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(dir.path(), "env > '{D}/env'\necho '[]'");
    assert_eq!(block_on(gh.repos()), Ok(vec![]));
    let env = fs::read_to_string(dir.path().join("env")).unwrap();
    let lines: Vec<&str> = env.lines().collect();
    for want in [
        "GH_PAGER=",
        "PAGER=cat",
        "NO_COLOR=1",
        "GH_PROMPT_DISABLED=1",
    ] {
        assert!(lines.contains(&want), "{want} in {env}");
    }
    // The rest is inherited: gh needs HOME (its configuration) and PATH.
    for var in ["HOME", "PATH"] {
        let v = std::env::var(var).unwrap();
        assert!(lines.contains(&format!("{var}={v}").as_str()), "{var}");
    }
}

#[test]
fn an_item_from_another_repository_is_renamed_and_another_number_not_found() {
    // Renamed repository: GitHub redirects and gh follows; the response is from another place.
    let moved =
        issue_json(9, "open", None, None).replace("/repos/acme/site", "/repos/Acme/Site-Novo");
    assert_eq!(
        parse::item(&moved, &item_ref("acme/site#9")),
        Err(HostError::Renamed {
            now: "acme/site-novo".into()
        })
    );
    let renumbered = issue_json(31, "open", None, None);
    assert_eq!(
        parse::item(&renumbered, &item_ref("acme/site#9")),
        Err(HostError::NotFound)
    );
    // A different case is the same repository.
    let upper = issue_json(9, "open", None, None).replace("/repos/acme/site", "/repos/Acme/Site");
    assert_eq!(
        parse::item(&upper, &item_ref("acme/site#9"))
            .unwrap()
            .at
            .number,
        9
    );
    // A similar suffix does not fool it.
    let lookalike =
        issue_json(9, "open", None, None).replace("/repos/acme/site", "/repos/xacme/site");
    assert_eq!(
        parse::item(&lookalike, &item_ref("acme/site#9")),
        Err(HostError::Renamed {
            now: "xacme/site".into()
        })
    );
    // A repository_url that does not end in owner/name is a bad response.
    let odd = issue_json(9, "open", None, None).replace("/repos/acme/site", "/nada");
    assert!(is_bad(parse::item(&odd, &item_ref("acme/site#9"))));
    let missing = issue_json(9, "open", None, None).replace(
        r#""repository_url":"https://api.github.com/repos/acme/site","#,
        "",
    );
    assert!(is_bad(parse::item(&missing, &item_ref("acme/site#9"))));
}

#[test]
fn open_items_from_another_repository_are_renamed() {
    let other =
        issue_json(2, "open", None, None).replace("/repos/acme/site", "/repos/acme/api-de-notas");
    let page = format!("[{},{other}]", issue_json(1, "open", None, None));
    assert_eq!(
        parse::items(&page, &site()),
        Err(HostError::Renamed {
            now: "acme/api-de-notas".into()
        })
    );
}

#[test]
fn html_url_must_be_https() {
    for url in [
        "javascript:alert(1)",
        "http://github.com/acme/site/issues/3",
        "",
    ] {
        let json =
            issue_json(3, "open", None, None).replace("https://github.com/acme/site/issues/3", url);
        assert!(
            is_bad(parse::item(&json, &item_ref("acme/site#3"))),
            "{url}"
        );
    }
}

#[test]
fn gh_runs_from_the_root_directory() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(dir.path(), "pwd > '{D}/cwd'\necho '[]'");
    assert_eq!(block_on(gh.repos()), Ok(vec![]));
    assert_eq!(fs::read_to_string(dir.path().join("cwd")).unwrap(), "/\n");
}

/// `set_var` requires `unsafe` (forbidden): the test runs itself again with `GH_DEBUG` and `DEBUG`
/// in the environment.
#[test]
fn gh_debug_is_turned_off() {
    let _g = lock();
    if std::env::var_os("IBID_GH_TEST_CHILD").is_some() {
        assert_eq!(std::env::var("GH_DEBUG").as_deref(), Ok("api"));
        assert_eq!(std::env::var("DEBUG").as_deref(), Ok("1"));
        let dir = tempfile::tempdir().unwrap();
        let gh = fake_gh(dir.path(), "env > '{D}/env'\necho '[]'");
        assert_eq!(block_on(gh.repos()), Ok(vec![]));
        let env = fs::read_to_string(dir.path().join("env")).unwrap();
        let debug: Vec<&str> = env
            .lines()
            .filter(|l| l.starts_with("GH_DEBUG=") || l.starts_with("DEBUG="))
            .collect();
        assert_eq!(debug, ["GH_DEBUG=0"], "{env}");
        assert!(env.lines().any(|l| l == "IBID_GH_TEST_CHILD=1"));
        return;
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "tests::gh_debug_is_turned_off",
            "--test-threads=1",
        ])
        .env("GH_DEBUG", "api")
        .env("DEBUG", "1")
        .env("IBID_GH_TEST_CHILD", "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("1 passed"), "{stdout}");
}

#[test]
fn find_in_skips_what_is_not_an_executable_gh_at_an_absolute_path() {
    let _g = lock();
    let not_exec = tempfile::tempdir().unwrap();
    fs::write(not_exec.path().join("gh"), "#!/bin/sh\n").unwrap();
    fs::set_permissions(
        not_exec.path().join("gh"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    let a_dir = tempfile::tempdir().unwrap();
    fs::create_dir(a_dir.path().join("gh")).unwrap();
    let good = tempfile::tempdir().unwrap();
    fake_gh(good.path(), "true");
    // The same good directory, by a path relative to the test's cwd.
    let cwd = std::env::current_dir().unwrap();
    let mut relative = PathBuf::new();
    for _ in cwd.components().skip(1) {
        relative.push("..");
    }
    relative.push(good.path().strip_prefix("/").unwrap());
    assert!(relative.join("gh").is_file());

    for dirs in [
        vec![not_exec.path().to_path_buf()],
        vec![a_dir.path().to_path_buf()],
        vec![PathBuf::new()],
        vec![relative.clone()],
    ] {
        assert!(GhHost::find_in(&dirs).is_none(), "{dirs:?}");
    }
    let found = GhHost::find_in(&[
        PathBuf::new(),
        relative,
        not_exec.path().to_path_buf(),
        a_dir.path().to_path_buf(),
        good.path().to_path_buf(),
    ])
    .unwrap();
    assert_eq!(found.program, good.path().join("gh"));
}

/// The pid written by the fake `gh`, waiting for it to appear (at most 5 s).
fn pid_in(dir: &Path, name: &str) -> String {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(s) = fs::read_to_string(dir.join(name))
            && !s.trim().is_empty()
        {
            return s.trim().to_owned();
        }
        assert!(Instant::now() < until, "the fake gh did not write {name}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn dies(pid: &str) -> bool {
    let until = Instant::now() + Duration::from_secs(2);
    while alive(pid) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    !alive(pid)
}

#[test]
fn cancelling_kills_the_process_group() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let c = ibid_core::ports::Cancel::default();
    let gh = fake_gh(
        dir.path(),
        "trap '' TERM\necho $$ > '{D}/pid'\nsleep 30 &\necho $! > '{D}/grandchild'\nwait",
    )
    .with_cancel(c.clone());
    let cut = {
        let (c, dir) = (c.clone(), dir.path().to_path_buf());
        std::thread::spawn(move || {
            pid_in(&dir, "grandchild");
            std::thread::sleep(Duration::from_millis(100));
            c.cancel();
        })
    };
    let t = Instant::now();
    let r = block_on(gh.repos());
    cut.join().unwrap();
    assert_eq!(r, Err(HostError::Cancelled));
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    for name in ["pid", "grandchild"] {
        let pid = pid_in(dir.path(), name);
        assert!(dies(&pid), "{name} {pid} survived");
    }
}

#[test]
fn a_flag_set_and_cleared_before_the_call_cancels_nothing() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let c = ibid_core::ports::Cancel::default();
    c.cancel();
    c.clear();
    let gh = fake_gh(dir.path(), "sleep 0.3; echo '[]'").with_cancel(c);
    assert_eq!(block_on(gh.repos()), Ok(vec![]));
}

#[test]
fn the_kill_program_is_found_by_absolute_path_never_through_path() {
    let p = crate::run::kill_program();
    assert!(
        p == Path::new("/bin/kill") || p == Path::new("/usr/bin/kill"),
        "{p:?}"
    );
    assert!(p.is_file(), "{p:?}");
}

/// The body of `cancelling_kills_the_process_group`, run by
/// `the_group_is_killed_by_absolute_path_with_a_trap_kill_first_in_path` in another process.
#[test]
#[ignore = "only for the kill test with a trap PATH"]
fn cancelling_kills_the_process_group_with_a_trap_kill_in_path() {
    assert!(
        std::env::var_os("IBID_TRAP_KILL").is_some(),
        "only for the other test"
    );
    cancelling_kills_the_process_group();
}

/// The `kill` on the PATH is a trap that only takes notes: the group dies anyway (`kill` runs by
/// absolute path) and the trap is never called. In another process, so as not to touch this
/// one's PATH.
#[test]
fn the_group_is_killed_by_absolute_path_with_a_trap_kill_first_in_path() {
    use std::os::unix::fs::PermissionsExt;
    let trap = tempfile::tempdir().unwrap();
    let log = trap.path().join("log");
    let k = trap.path().join("kill");
    fs::write(
        &k,
        format!("#!/bin/sh\necho \"$@\" >> '{}'\n", log.display()),
    )
    .unwrap();
    fs::set_permissions(&k, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        trap.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let o = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "cancelling_kills_the_process_group_with_a_trap_kill_in_path",
            "--ignored",
            "--test-threads=1",
        ])
        .env("PATH", path)
        .env("IBID_TRAP_KILL", "1")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{out}");
    assert!(out.contains("1 passed"), "{out}");
    assert!(
        !log.exists(),
        "the PATH kill ran: {:?}",
        fs::read_to_string(&log)
    );
}

const ACCOUNTS: &str = r#"{"hosts":{"github.com":[
  {"state":"success","active":true,"host":"github.com","login":"maria","tokenSource":"keyring"},
  {"state":"success","active":false,"host":"github.com","login":"joao-coop","tokenSource":"keyring"}],
 "github.acme.com":[{"active":true,"host":"github.acme.com","login":"outra","tokenSource":"keyring"}]}}"#;

#[test]
fn the_accounts_are_those_of_github_and_none_with_a_token_in_the_environment() {
    let logins = |json: &str| {
        let found = parse::accounts(json).unwrap_or_default();
        found
            .into_iter()
            .map(|a| (a.login, a.active))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        logins(ACCOUNTS),
        [("maria".to_owned(), true), ("joao-coop".to_owned(), false)]
    );
    assert_eq!(logins(&ACCOUNTS.replacen("keyring", "GH_TOKEN", 1)), []);
    // An older `gh`, or no account.
    assert_eq!(logins("unknown flag: --json"), []);
    assert_eq!(logins(r#"{"hosts":{}}"#), []);
}

/// A chosen account's token goes to that call only, in the environment: never in an argument, in
/// the adapter or in an error. Without one, `gh` runs as it did.
#[test]
fn a_chosen_account_reads_with_its_own_token_and_never_shows_it() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(
        dir.path(),
        r#"echo "$* | $GH_TOKEN | $GH_HOST" >> '{D}/calls'
case "$*" in
  *--user=joao-coop) echo segredo-do-joao ;;
  auth*) echo "no oauth token found" >&2; exit 1 ;;
  *issues*) echo "gh: Not Found (HTTP 404)" >&2; exit 1 ;;
  *) cat '{F}/repos-page1.json' ;;
esac"#,
    );
    let calls = || {
        let all = fs::read_to_string(dir.path().join("calls")).unwrap();
        fs::remove_file(dir.path().join("calls")).unwrap();
        all.lines().map(String::from).collect::<Vec<_>>()
    };
    let joao = gh.as_account(Some("joao-coop"));
    assert_eq!(block_on(joao.repos()).unwrap().len(), 2);
    let got = calls();
    assert!(got[0].starts_with("auth token --hostname github.com --user=joao-coop | "));
    assert_eq!(
        got[1],
        "api --paginate user/repos?per_page=100&sort=pushed | segredo-do-joao | github.com"
    );
    let failed = block_on(joao.open_items(&site())).unwrap_err();
    assert_eq!(failed, HostError::NotFound);
    assert!(!format!("{joao:?} {failed:?}").contains("segredo"));
    calls();

    // Back to the active one: no token asked for or passed.
    block_on(joao.as_account(None).repos()).unwrap();
    let got = calls();
    assert_eq!(got.len(), 1);
    assert!(!got[0].contains("segredo"), "{got:?}");

    // Signed out of `gh`: no read is tried with another account.
    let gone = gh.as_account(Some("saiu"));
    assert_eq!(
        block_on(gone.repos()),
        Err(HostError::NoAccount("saiu".into()))
    );
    assert_eq!(calls().len(), 1);
}
