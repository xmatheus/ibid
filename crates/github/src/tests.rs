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

fn is_failed<T: std::fmt::Debug>(r: Result<T, HostError>) -> bool {
    matches!(r, Err(HostError::Failed(ref m)) if !m.is_empty())
}

/// Um elemento do endpoint `issues`, com os campos que lemos.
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
        r#"{{"number":{number},"title":"Item {number}","state":"{state}","html_url":"https://github.com/acme/site/issues/{number}","updated_at":"2026-12-10T10:00:00Z","closed_at":{}{pr}}}"#,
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
    let closed = parse::item(&fixture("issue-closed.json"), &site()).unwrap();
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
    let pr = parse::item(&fixture("pr-merged.json"), &site()).unwrap();
    assert_eq!(pr.at.to_string(), "acme/site#14");
    assert_eq!(pr.kind, HostItemKind::PullRequest);
    assert_eq!(pr.state, HostState::Merged);
    assert_eq!(pr.closed_at, Some(t("2026-12-06T16:00:00Z")));
}

#[test]
fn closed_pr_without_merged_at_is_closed() {
    let json = issue_json(7, "closed", Some("2026-12-09T10:00:00Z"), Some(None));
    let pr = parse::item(&json, &site()).unwrap();
    assert_eq!(pr.kind, HostItemKind::PullRequest);
    assert_eq!(pr.state, HostState::Closed);
    assert_eq!(pr.closed_at, Some(t("2026-12-09T10:00:00Z")));
    // Um merged_at numa issue (não PR) não existe; um PR aberto com merged_at seria incoerente: fica aberto.
    let open = issue_json(8, "open", None, Some(Some("2026-12-09T10:00:00Z")));
    assert_eq!(parse::item(&open, &site()).unwrap().state, HostState::Open);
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
    // `--paginate` sem `--slurp`: um array por página, colados ou separados por quebra de linha.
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
    let got = parse::item(&json, &site()).unwrap();
    assert_eq!(got.at.number, 3);
    assert_eq!(got.title, "Item 3");
}

#[test]
fn titles_keep_accents_and_emoji_but_not_control_characters() {
    let json = issue_json(4, "open", None, None)
        .replace("Item 4", r"Ação\nnão é só \u001b[31mvermelho\t🚀");
    let got = parse::item(&json, &site()).unwrap();
    assert_eq!(got.title, "Ação não é só  [31mvermelho 🚀");
}

#[test]
fn garbage_is_failed_not_a_panic() {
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
        assert!(is_failed(parse::items(out, &site())), "items {out:?}");
        assert!(is_failed(parse::repos(out)), "repos {out:?}");
        assert!(is_failed(parse::item(out, &site())), "item {out:?}");
    }
    // Um item que não dá para mapear falha a chamada inteira, sem pular o item.
    for bad in [
        issue_json(5, "draft", None, None),
        issue_json(0, "open", None, None),
        issue_json(5, "closed", None, None),
        issue_json(5, "open", None, None).replace("\"number\":5,", ""),
        issue_json(5, "open", None, None).replace("2026-12-10T10:00:00Z", "ontem"),
    ] {
        let page = format!("[{},{bad}]", issue_json(1, "open", None, None));
        assert!(is_failed(parse::items(&page, &site())), "{bad}");
    }
    assert!(is_failed(parse::repos(r#"[{"full_name":"sem barra"}]"#)));
    assert!(is_failed(parse::repos(r#"[{"name":"site"}]"#)));
}

// ---- O adaptador, contra um `gh` falso ----

static SPAWN: Mutex<()> = Mutex::new(());

/// Serializa os testes que gravam e executam scripts (evita ETXTBSY: fork com o script ainda aberto).
fn lock() -> MutexGuard<'static, ()> {
    SPAWN.lock().unwrap_or_else(|e| e.into_inner())
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// `gh` falso em `dir`: grava o argv (um por linha) em `dir/argv` e roda `body`.
/// `{D}` vira `dir`, `{F}` o diretório das fixtures.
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

/// Roda as quatro operações e devolve o argv de cada uma.
fn argv_of_every_operation() -> Vec<Vec<String>> {
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(
        dir.path(),
        r#"for a; do last=$a; done
case "$last" in
  status) exit 0 ;;
  user/*) cat '{F}/repos-page1.json' ;;
  */issues/*) cat '{F}/issue-closed.json' ;;
  *) cat '{F}/issues-open.json' ;;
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
    vec![a1, a2, a3, a4]
}

#[test]
fn argv_is_exactly_the_read_only_call() {
    let _g = lock();
    let got = argv_of_every_operation();
    let want: Vec<Vec<&str>> = vec![
        vec!["auth", "status"],
        vec!["api", "--paginate", "user/repos?per_page=100&sort=pushed"],
        vec![
            "api",
            "--paginate",
            "repos/acme/site/issues?state=open&per_page=100",
        ],
        vec!["api", "repos/acme/site/issues/9"],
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
    for argv in argv_of_every_operation() {
        for a in &argv {
            assert!(
                !forbidden
                    .iter()
                    .any(|f| a == f || a.starts_with(&format!("{f}="))),
                "{argv:?}"
            );
        }
    }
}

/// Escreve as páginas em `dir/p0..pN` e devolve o corpo de script que as imprime em sequência.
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

#[test]
fn reads_every_page() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let issues = |a: u64, b: u64| json_array((a..b).map(|n| issue_json(n, "open", None, None)));
    let body = pages_body(
        dir.path(),
        &[issues(1, 101), issues(101, 201), issues(201, 251)],
    );
    let got = block_on(fake_gh(dir.path(), &body).open_items(&site())).unwrap();
    assert_eq!(got.len(), 250);
    assert_eq!(got.last().unwrap().at.number, 250);

    let dir = tempfile::tempdir().unwrap();
    let repos = |a: u32, b: u32| {
        json_array((a..b).map(|n| format!(r#"{{"full_name":"acme/repo-{n}","private":false}}"#)))
    };
    let body = pages_body(dir.path(), &[repos(0, 100), repos(100, 130)]);
    let got = block_on(fake_gh(dir.path(), &body).repos()).unwrap();
    assert_eq!(got.len(), 130);
    assert_eq!(got[129].to_string(), "acme/repo-129");
}

/// `gh` que falha com `stderr` e saída `code`, imprimindo o corpo de erro no stdout como o real.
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
fn rate_limit_is_failed_not_not_found() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let gh = failing_gh(
        dir.path(),
        "gh: API rate limit exceeded for user ID 1234. If you reach out to GitHub Support for help, please include the request ID ABCD:1234. (HTTP 403)\n",
        1,
    );
    match block_on(gh.repos()) {
        Err(HostError::Failed(m)) => {
            assert!(m.starts_with("rate limited"), "{m}");
            assert!(m.chars().count() <= 300);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn other_failures_are_short_and_clean() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let long = format!(
        "\nerror connecting to api.github.com\u{1b}[31m {}\nsegunda linha\n",
        "x".repeat(500)
    );
    let gh = failing_gh(dir.path(), &long, 1);
    match block_on(gh.repos()) {
        Err(HostError::Failed(m)) => {
            assert!(m.starts_with("error connecting to api.github.com"), "{m}");
            assert_eq!(m.chars().count(), 300);
            assert!(!m.chars().any(char::is_control), "{m:?}");
        }
        other => panic!("{other:?}"),
    }
    // Saída 0 com lixo no stdout também é Failed.
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(dir.path(), "echo '<html>Unicorn!</html>'");
    assert!(is_failed(block_on(gh.repos())));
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
    assert_eq!(argv(dir.path()), ["auth", "status"]);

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

fn alive(pid: &str) -> bool {
    // Um zumbi já morreu: só falta quem o recolha.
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
    assert!(!alive(pid), "o sleep {pid} sobrou");
}

#[test]
fn huge_output_is_failed() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let gh = fake_gh(
        dir.path(),
        "printf '['\nhead -c 40000000 /dev/zero | tr '\\0' ' '\necho ']'",
    );
    assert!(is_failed(block_on(gh.repos())));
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
        assert!(lines.contains(&want), "{want} em {env}");
    }
    // O resto vem herdado: o gh precisa de HOME (sua configuração) e de PATH.
    for var in ["HOME", "PATH"] {
        let v = std::env::var(var).unwrap();
        assert!(lines.contains(&format!("{var}={v}").as_str()), "{var}");
    }
}
