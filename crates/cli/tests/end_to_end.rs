//! Runs the real `ibid` binary: a fresh database per test and a file standing in for the model.

use std::path::PathBuf;
use std::process::Command;
use tempfile::TempDir;

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

struct Env {
    dir: TempDir,
}

const POSTGRES: &str = r#"{"claims":[{"label":"c1","kind":"decision","text":"Banco: Postgres","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#;
const SQLITE: &str = r#"{"claims":[{"label":"c1","kind":"decision","text":"Banco: SQLite","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],"relations":[{"kind":"supersedes","from":"c1","to":"k1"}],"question":null}"#;
const ASKS: &str = r#"{"claims":[{"label":"c1","kind":"fact","text":"A reunião mudou de dia","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false},{"label":"c2","kind":"task","text":"Remarcar a apresentação","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":true}],"relations":[],"question":{"text":"Qual apresentação você quer remarcar?","options":["Migração do banco","Revisão de ação"]}}"#;
const COMPLETED: &str = r#"{"claims":[{"label":"c1","kind":"task","text":"Remarcar a apresentação da migração do banco","entities":[{"kind":"project","name":"notas"}],"due":"2026-12-25","needs_answer":false}],"relations":[],"question":null}"#;

impl Env {
    fn new() -> Self {
        let e = Env {
            dir: TempDir::new().unwrap(),
        };
        assert_eq!(e.run(&["project", "add", "notas"]).code, 0);
        e
    }

    fn fake_path(&self) -> PathBuf {
        self.dir.path().join("resposta.json")
    }

    /// What the "model" answers from now on.
    fn model_says(&self, json: &str) {
        std::fs::write(self.fake_path(), json).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_ibid"));
        c.args(args)
            .env("IBID_DB", self.dir.path().join("ibid.db"))
            .env("XDG_DATA_HOME", self.dir.path())
            .env("IBID_FAKE_RESPONSE", self.fake_path());
        c
    }

    fn run(&self, args: &[&str]) -> Out {
        out(self.command(args))
    }

    /// Without the fake model and with an empty PATH: no provider in sight.
    fn run_without_model(&self, args: &[&str]) -> Out {
        let mut c = self.command(args);
        c.env_remove("IBID_FAKE_RESPONSE").env("PATH", "");
        out(c)
    }

    /// Saves a note and returns the short code that was printed.
    fn note(&self, text: &str) -> (Out, String) {
        let o = self.run(&["note", text]);
        assert_eq!(o.code, 0, "{}", o.stderr);
        let id = id_of(&o.stdout);
        (o, id)
    }
}

fn out(mut c: Command) -> Out {
    let o = c.output().unwrap();
    Out {
        code: o.status.code().unwrap(),
        stdout: String::from_utf8(o.stdout).unwrap(),
        stderr: String::from_utf8(o.stderr).unwrap(),
    }
}

/// What follows "código " in the output: 8 hexadecimal characters.
fn id_of(stdout: &str) -> String {
    let rest = stdout
        .split("código ")
        .nth(1)
        .expect("no code in the output");
    let id: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();
    assert_eq!(id.len(), 8, "{stdout}");
    id
}

#[test]
fn one_decision_can_replace_two_older_ones() {
    let e = Env::new();
    e.model_says(POSTGRES);
    e.note("banco vai ser postgres #notas");
    e.model_says(&POSTGRES.replace("Postgres", "MySQL"));
    e.note("banco pode ser mysql #notas");
    e.model_says(&SQLITE.replace(
        r#""relations":[{"kind":"supersedes","from":"c1","to":"k1"}]"#,
        r#""relations":[{"kind":"supersedes","from":"c1","to":"k1"},{"kind":"supersedes","from":"c1","to":"k2"}]"#,
    ));
    let (third, _) = e.note("banco: sqlite no lugar dos dois #notas");
    let out = &third.stdout;
    assert!(
        out.contains("  - decisão · notas · Banco: Postgres"),
        "{out}"
    );
    assert!(out.contains("  - decisão · notas · Banco: MySQL"), "{out}");
    assert!(out.contains("  + decisão · notas · Banco: SQLite"), "{out}");
}

#[test]
fn a_decision_replaces_the_old_one_and_can_be_undone() {
    let e = Env::new();
    e.model_says(POSTGRES);
    e.note("banco vai ser postgres #notas");
    e.model_says(SQLITE);
    let (second, second_id) = e.note("mudamos pra sqlite, postgres era exagero #notas");
    assert!(
        second
            .stdout
            .contains("- decisão · notas · Banco: Postgres"),
        "{}",
        second.stdout
    );
    assert!(
        second.stdout.contains("+ decisão · notas · Banco: SQLite"),
        "{}",
        second.stdout
    );

    let show = e.run(&["show", "notas"]).stdout;
    assert!(show.contains("Banco: SQLite"), "{show}");
    assert!(!show.contains("Banco: Postgres"), "{show}");

    assert!(
        !e.run(&["search", "postgres"])
            .stdout
            .contains("Banco: Postgres")
    );
    let all = e.run(&["search", "postgres", "--all"]).stdout;
    assert!(all.contains("Banco: Postgres"), "{all}");

    let undo = e.run(&["undo", &second_id]);
    assert_eq!(undo.code, 0, "{}", undo.stderr);
    let show = e.run(&["show", "notas"]).stdout;
    assert!(show.contains("Banco: Postgres"), "{show}");
    assert!(!show.contains("SQLite"), "{show}");
}

#[test]
fn undo_then_redo_brings_the_note_back() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let (_, id) = e.note("banco vai ser postgres #notas");
    assert_eq!(e.run(&["undo", &id]).code, 0);
    assert!(!e.run(&["show", "notas"]).stdout.contains("Postgres"));
    let redo = e.run(&["redo", &id]);
    assert_eq!(redo.code, 0, "{}", redo.stderr);
    assert!(e.run(&["show", "notas"]).stdout.contains("Banco: Postgres"));
}

/// `delete` and `restore` are the documented names; `undo` and `redo` keep working as aliases.
#[test]
fn delete_then_restore_say_so_and_show_marks_the_item_excluded() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let (_, id) = e.note("banco vai ser postgres #notas");
    let deleted = e.run(&["delete", &id]);
    assert_eq!(deleted.code, 0, "{}", deleted.stderr);
    assert_eq!(
        deleted.stdout.trim(),
        "Excluída: os itens dessa nota não aparecem mais nos projetos."
    );
    assert!(!e.run(&["show", "notas"]).stdout.contains("Postgres"));
    let found = e.run(&["search", "postgres", "--all"]).stdout;
    assert!(found.contains("excluído"), "{found}");
    assert!(!found.contains("desfeito"), "{found}");
    let again = e.run(&["delete", &id]);
    assert_ne!(again.code, 0);
    assert_eq!(again.stderr.trim(), "Essa nota não tem nada para excluir.");
    let restored = e.run(&["restore", &id]);
    assert_eq!(restored.code, 0, "{}", restored.stderr);
    assert_eq!(
        restored.stdout.trim(),
        "Restaurada: os itens dessa nota voltaram a aparecer nos projetos."
    );
    assert!(e.run(&["show", "notas"]).stdout.contains("Banco: Postgres"));
}

#[test]
fn note_without_provider_is_kept() {
    let e = Env::new();
    let o = e.run_without_model(&["note", "não é só uma ação #notas"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.contains("ainda não foi organizada"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("ibid retry"), "{}", o.stdout);
    let id = id_of(&o.stdout);
    // It was kept and is waiting: with a model, `retry` structures it.
    e.model_says(POSTGRES);
    let r = e.run(&["retry", &id]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(e.run(&["show", "notas"]).stdout.contains("Banco: Postgres"));
}

#[test]
fn configured_claude_missing_from_path_keeps_the_note() {
    let e = Env::new();
    assert_eq!(e.run(&["config", "provider", "claude"]).code, 0);
    let o = e.run_without_model(&["note", "uma ideia"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.contains("ainda não foi organizada"),
        "{}",
        o.stdout
    );
}

#[test]
fn failed_organizing_keeps_the_note_and_retry_fixes_it() {
    let e = Env::new();
    // Without a response file the fake model is unavailable.
    let o = e.run(&["note", "banco vai ser postgres #notas"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("não consegui organizar"), "{}", o.stdout);
    assert!(o.stdout.contains("ibid retry"), "{}", o.stdout);
    let id = id_of(&o.stdout);
    e.model_says(POSTGRES);
    assert_eq!(e.run(&["retry", &id]).code, 0);
    assert!(e.run(&["show", "notas"]).stdout.contains("Banco: Postgres"));
    // Already structured: trying again is a clear error.
    let again = e.run(&["retry", &id]);
    assert_ne!(again.code, 0);
    assert!(
        again.stderr.contains("já foi organizada"),
        "{}",
        again.stderr
    );
}

#[test]
fn purge_requires_yes() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let (_, id) = e.note("banco vai ser postgres #notas");
    let o = e.run(&["purge", &id]);
    assert_eq!(o.code, 3);
    assert!(o.stdout.contains("rode de novo com --yes"), "{}", o.stdout);
    assert!(
        o.stdout.contains("«banco vai ser postgres #notas»"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("o 1 item que veio dela"), "{}", o.stdout);
    assert!(e.run(&["show", "notas"]).stdout.contains("Banco: Postgres"));
}

#[test]
fn purge_with_yes_removes_the_text_everywhere() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let (_, id) = e.note("banco vai ser postgres #notas");
    let o = e.run(&["purge", &id, "--yes"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.contains(
            "Apaguei para sempre a nota «banco vai ser postgres #notas» e 1 item que veio dela."
        ),
        "{}",
        o.stdout
    );
    assert!(!o.stdout.contains("rastro"));
    assert!(!e.run(&["show", "notas"]).stdout.contains("Postgres"));
    assert!(
        !e.run(&["search", "postgres", "--all"])
            .stdout
            .contains("Postgres")
    );
    assert_ne!(e.run(&["undo", &id]).code, 0);
}

#[test]
fn accents_round_trip_to_show_and_search_ignores_them() {
    let e = Env::new();
    e.model_says(r#"{"claims":[{"label":"c1","kind":"task","text":"Revisar a migração e a ação","entities":[{"kind":"project","name":"notas"}],"due":"2026-12-25","needs_answer":false}],"relations":[],"question":null}"#);
    let (o, _) = e.note("revisar a migração #notas");
    assert!(
        o.stdout
            .contains("tarefa · notas · Revisar a migração e a ação"),
        "{}",
        o.stdout
    );
    let show = e.run(&["show", "notas"]).stdout;
    assert!(show.contains("Revisar a migração e a ação"), "{show}");
    assert!(show.contains("2026-12-25"), "{show}");
    for q in ["migração", "migracao", "ação"] {
        let s = e.run(&["search", q]).stdout;
        assert!(s.contains("Revisar a migração e a ação"), "{q}: {s}");
    }
    assert!(
        e.run(&["search", "inexistente"])
            .stdout
            .contains("Nenhum item")
    );
    // Every word must be in the item: "migração" alone is not enough.
    let none = e.run(&["search", "migração de dados"]);
    assert_eq!(none.code, 0, "{}", none.stderr);
    assert!(
        !none.stdout.contains("Revisar a migração"),
        "{}",
        none.stdout
    );
    assert!(
        e.run(&["search", "revisar ação"])
            .stdout
            .contains("Revisar a migração e a ação")
    );
}

#[test]
fn a_question_is_answered_and_completes_the_item() {
    let e = Env::new();
    e.model_says(ASKS);
    let (o, _) = e.note("remarca a apresentação #notas");
    assert!(
        o.stdout.contains("Qual apresentação você quer remarcar?"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("ibid answer"), "{}", o.stdout);
    let q = o
        .stdout
        .split("ibid answer ")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    // While it waits, the pending item does not show.
    assert!(
        !e.run(&["show", "notas"])
            .stdout
            .contains("Remarcar a apresentação")
    );
    e.model_says(COMPLETED);
    let a = e.run(&["answer", &q, "Migração do banco"]);
    assert_eq!(a.code, 0, "{}", a.stderr);
    assert!(a.stdout.contains("Resposta salva."), "{}", a.stdout);
    assert!(
        a.stdout
            .contains("tarefa · notas · Remarcar a apresentação da migração do banco"),
        "{}",
        a.stdout
    );
    assert!(!a.stdout.contains("aguarda a sua resposta"), "{}", a.stdout);
    assert!(
        !a.stdout.contains("Remarcar a apresentação ("),
        "{}",
        a.stdout
    );
    let show = e.run(&["show", "notas"]).stdout;
    assert!(
        show.contains("Remarcar a apresentação da migração do banco"),
        "{show}"
    );
    assert!(show.contains("A reunião mudou de dia"), "{show}");
    // Answered: it cannot be answered twice.
    assert_ne!(e.run(&["answer", &q, "outra"]).code, 0);
}

#[test]
fn a_question_can_be_dismissed() {
    let e = Env::new();
    e.model_says(ASKS);
    let (o, _) = e.note("remarca a apresentação #notas");
    let q = o
        .stdout
        .split("ibid dismiss ")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    let d = e.run(&["dismiss", &q]);
    assert_eq!(d.code, 0, "{}", d.stderr);
    let show = e.run(&["show", "notas"]).stdout;
    assert!(show.contains("A reunião mudou de dia"), "{show}");
    assert!(!show.contains("Remarcar a apresentação"), "{show}");
}

#[test]
fn notes_without_project_show_under_their_own_name() {
    let e = Env::new();
    e.model_says(r#"{"claims":[{"label":"c1","kind":"idea","text":"Ação em lote","entities":[{"kind":"project","name":"inbox"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#);
    let (o, _) = e.note("uma ideia solta");
    assert!(!o.stdout.contains("inbox"), "{}", o.stdout);
    assert!(
        o.stdout
            .contains("ideia · Notas sem projeto · Ação em lote"),
        "{}",
        o.stdout
    );
    let show = e.run(&["show", "Notas sem projeto"]).stdout;
    assert!(show.contains("Ação em lote"), "{show}");
}

#[test]
fn codes_need_eight_characters_and_must_exist() {
    let e = Env::new();
    e.model_says(POSTGRES);
    e.note("um #notas");
    let short = e.run(&["undo", "abc"]);
    assert_eq!(short.code, 1);
    assert!(short.stderr.contains("8 caracteres"), "{}", short.stderr);
    let none = e.run(&["undo", "deadbeef"]);
    assert_eq!(none.code, 1);
    assert!(
        none.stderr
            .contains("Não encontrei nenhuma nota com o código «deadbeef»"),
        "{}",
        none.stderr
    );
    assert!(none.stderr.contains("ibid log"), "{}", none.stderr);
    assert!(none.stdout.is_empty());
}

#[test]
fn errors_are_one_sentence_on_stderr() {
    let e = Env::new();
    let dup = e.run(&["project", "add", "NOTAS"]);
    assert_eq!(dup.code, 1);
    assert!(dup.stderr.contains("já existe"), "{}", dup.stderr);
    let unknown = e.run(&["show", "nada"]);
    assert_eq!(unknown.code, 1);
    assert!(
        unknown.stderr.contains("Não existe o projeto"),
        "{}",
        unknown.stderr
    );
    for o in [&dup, &unknown] {
        assert!(o.stdout.is_empty(), "{}", o.stdout);
        assert_eq!(o.stderr.trim_end().lines().count(), 1, "{}", o.stderr);
        assert!(
            !o.stderr.contains("Err(") && !o.stderr.contains("Store("),
            "{}",
            o.stderr
        );
    }
    for name in ["inbox", "Notas sem projeto"] {
        let r = e.run(&["project", "add", name]);
        assert_eq!(r.code, 1, "{name}");
        assert!(r.stderr.contains("reservado"), "{}", r.stderr);
    }
}

#[test]
fn providers_lists_all_three_and_refuses_unsupported_ones() {
    let e = Env::new();
    let p = e.run_without_model(&["providers"]);
    assert_eq!(p.code, 0, "{}", p.stderr);
    assert!(
        p.stdout
            .contains("claude: não encontrei o programa `claude` neste computador."),
        "{}",
        p.stdout
    );
    for name in ["opencode", "cursor-agent"] {
        let want = format!(
            "{name}: não pode ser usado, porque não há como impedir que ele altere arquivos ou rode comandos no seu computador."
        );
        assert!(p.stdout.contains(&want), "{}", p.stdout);
    }
    assert!(
        !p.stdout.contains("--mode") && !p.stdout.contains("--help"),
        "{}",
        p.stdout
    );
    let c = e.run(&["config", "provider", "opencode"]);
    assert_eq!(c.code, 1);
    assert!(c.stderr.contains("não há como impedir"), "{}", c.stderr);
    let ok = e.run(&["config", "provider", "claude"]);
    assert_eq!(ok.stdout.trim(), "Provedor salvo: claude.");
    assert_ne!(e.run(&["config", "model", "gpt"]).code, 0);
    assert_eq!(
        e.run(&["config", "model", "sonnet"]).stdout.trim(),
        "Modelo salvo: sonnet."
    );
    assert!(
        e.run_without_model(&["providers"])
            .stdout
            .contains("Configurado: claude (sonnet).")
    );
}

// ---- fixes round 1 ----

#[test]
fn failures_to_organize_by_answer_and_retry_follow_one_rule() {
    let e = Env::new();
    e.model_says(ASKS);
    let (o, id) = e.note("remarca a apresentação #notas");
    let q = o
        .stdout
        .split("ibid answer ")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    std::fs::remove_file(e.fake_path()).unwrap();
    // `answer`: the answer was saved, so it exits 0 and says how to go on.
    let a = e.run(&["answer", &q, "Migração do banco"]);
    assert_eq!(a.code, 0, "{}", a.stderr);
    assert!(a.stdout.contains("Resposta salva."), "{}", a.stdout);
    assert!(a.stdout.contains("não consegui organizar"), "{}", a.stdout);
    assert!(
        a.stdout.contains(&format!("ibid retry {id}")),
        "{}",
        a.stdout
    );
    // `retry`: the whole job is structuring, so the failure goes to stderr with code 1.
    let r = e.run(&["retry", &id]);
    assert_eq!(r.code, 1);
    assert!(r.stdout.is_empty(), "{}", r.stdout);
    assert!(r.stderr.contains("não consegui organizar"), "{}", r.stderr);
    e.model_says(COMPLETED);
    assert_eq!(e.run(&["retry", &id]).code, 0);
    assert!(
        e.run(&["show", "notas"])
            .stdout
            .contains("Remarcar a apresentação da migração do banco")
    );
}

#[test]
fn retry_of_a_note_that_awaits_an_answer_points_to_answer() {
    let e = Env::new();
    e.model_says(ASKS);
    let (_, id) = e.note("remarca a apresentação #notas");
    let r = e.run(&["retry", &id]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr
            .contains("Essa nota espera a sua resposta; use `ibid answer`."),
        "{}",
        r.stderr
    );
}

#[test]
fn a_closed_pipe_ends_quietly() {
    let e = Env::new();
    e.model_says(POSTGRES);
    e.note("banco vai ser postgres #notas");
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader); // nobody reads: the first write already fails, with no race
    let mut c = e.command(&["search", "banco", "--all"]);
    c.stdout(writer);
    let (code, stderr) = out_status(c);
    assert_eq!(code, 0, "{stderr}");
    assert!(stderr.is_empty(), "{stderr}");
}

#[test]
fn items_show_projects_and_the_note_code() {
    let e = Env::new();
    assert_eq!(e.run(&["project", "add", "api"]).code, 0);
    e.model_says(r#"{"claims":[{"label":"c1","kind":"decision","text":"Banco: Postgres","entities":[{"kind":"project","name":"notas"},{"kind":"project","name":"api"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#);
    let (o, id) = e.note("banco #notas #api");
    assert!(
        o.stdout.contains("decisão · notas, api · Banco: Postgres"),
        "{}",
        o.stdout
    );
    let want = format!("decisão · notas, api · Banco: Postgres  (nota {id})");
    assert!(e.run(&["show", "api"]).stdout.contains(&want));
    assert!(e.run(&["search", "postgres"]).stdout.contains(&want));
}

#[test]
fn log_lists_notes_with_code_date_and_state() {
    let e = Env::new();
    assert!(e.run(&["log"]).stdout.contains("Ainda não há notas."));
    e.model_says(POSTGRES);
    let (_, first) = e.note("banco vai ser postgres #notas");
    std::fs::remove_file(e.fake_path()).unwrap();
    let (_, second) =
        e.note("outra nota com ação e migração, bem longa, passando de quarenta caracteres #notas");
    let log = e.run(&["log"]);
    assert_eq!(log.code, 0, "{}", log.stderr);
    let lines: Vec<&str> = log.stdout.lines().collect();
    assert_eq!(lines.len(), 2, "{}", log.stdout);
    assert!(
        lines[0].contains(&first)
            && lines[0].contains("«banco vai ser postgres #notas»")
            && lines[0].contains("organizada"),
        "{}",
        lines[0]
    );
    assert!(
        lines[1].contains(&second)
            && lines[1].contains("outra nota com ação e migração")
            && lines[1].contains('…'),
        "{}",
        lines[1]
    );
    assert!(
        lines[1].contains("não consegui organizar: o modelo não está disponível"),
        "{}",
        lines[1]
    );
    let today = chrono::Local::now().format("%d/%m/%Y").to_string();
    assert!(lines[0].contains(&today), "{}", lines[0]);
    // -n limits to the most recent.
    let one = e.run(&["log", "-n", "1"]).stdout;
    assert_eq!(one.lines().count(), 1);
    assert!(one.contains(&second));
}

#[test]
fn log_shows_awaiting_answer_with_the_question_code() {
    let e = Env::new();
    e.model_says(ASKS);
    let (o, id) = e.note("remarca a apresentação #notas");
    let q = o
        .stdout
        .split("ibid answer ")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    let log = e.run(&["log"]).stdout;
    assert!(log.contains(&id), "{log}");
    assert!(
        log.contains(&format!(
            "aguarda a sua resposta: «Qual apresentação você quer remarcar?» (código {q})"
        )),
        "{log}"
    );
}

#[test]
fn log_shows_a_note_still_waiting() {
    let e = Env::new();
    let w = e.run_without_model(&["note", "sem modelo"]);
    let log = e.run_without_model(&["log"]).stdout;
    assert!(
        log.contains(&id_of(&w.stdout)) && log.contains("esperando para organizar"),
        "{log}"
    );
}

#[test]
fn hyphen_text_is_a_note_not_an_option() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let o = e.run(&["note", "-1 ponto pro time #notas"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        e.run(&["log"])
            .stdout
            .contains("«-1 ponto pro time #notas»")
    );
}

fn tiny_png() -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
    b.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R']);
    b
}

fn assert_image_refused(e: &Env, path: &std::path::Path, why: &str) {
    let o = e.run(&["note", "com imagem", "--image", path.to_str().unwrap()]);
    assert_eq!(o.code, 1, "{why}");
    assert!(o.stdout.is_empty(), "{}", o.stdout);
    assert!(
        o.stderr
            .contains("A nota não foi salva: não consegui usar a imagem"),
        "{}",
        o.stderr
    );
    assert!(o.stderr.contains(why), "{}: {}", why, o.stderr);
    assert!(!o.stderr.contains("os error"), "{}", o.stderr);
    assert!(
        e.run(&["log"]).stdout.contains("Ainda não há notas."),
        "the note was saved"
    );
}

#[test]
fn bad_images_refuse_the_whole_note() {
    let e = Env::new();
    let d = e.dir.path();
    assert_image_refused(&e, &d.join("nao-existe.png"), "o arquivo não existe");
    std::fs::create_dir(d.join("pasta.png")).unwrap();
    assert_image_refused(&e, &d.join("pasta.png"), "é uma pasta");
    std::fs::write(d.join("a.bmp"), b"BM\x36\0\0\0").unwrap();
    assert_image_refused(&e, &d.join("a.bmp"), "não é png, jpg, gif ou webp");
    std::fs::write(d.join("texto.png"), "isto não é uma imagem").unwrap();
    assert_image_refused(&e, &d.join("texto.png"), "não é png, jpg, gif ou webp");
    std::fs::write(d.join("vazia.png"), "").unwrap();
    assert_image_refused(&e, &d.join("vazia.png"), "o arquivo está vazio");
    let big = std::fs::File::create(d.join("grande.png")).unwrap();
    big.set_len(21 * 1024 * 1024).unwrap();
    assert_image_refused(&e, &d.join("grande.png"), "é maior que 20 MB");
}

#[test]
fn the_bytes_decide_the_type_whatever_the_name() {
    let e = Env::new();
    for name in ["foto", "x.pdf", "a.bmp"] {
        let img = e.dir.path().join(name);
        std::fs::write(&img, tiny_png()).unwrap();
        let o = e.run(&["note", "print da ação", "--image", img.to_str().unwrap()]);
        assert_eq!(o.code, 0, "{name}: {}", o.stderr);
    }
}

#[test]
fn a_good_image_is_attached_and_purge_removes_it() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let img = e.dir.path().join("foto.png");
    std::fs::write(&img, tiny_png()).unwrap();
    let o = e.run(&["note", "banco #notas", "--image", img.to_str().unwrap()]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.contains(
            "A imagem foi salva com a nota, mas não foi lida: o modelo ainda não lê imagens."
        ),
        "{}",
        o.stdout
    );
    let files = e.dir.path().join("ibid.db.files");
    let stored: Vec<_> = std::fs::read_dir(&files).unwrap().collect();
    assert_eq!(stored.len(), 1);
    assert_eq!(
        std::fs::read(stored[0].as_ref().unwrap().path()).unwrap(),
        tiny_png()
    );
    assert_eq!(e.run(&["purge", &id_of(&o.stdout), "--yes"]).code, 0);
    assert_eq!(std::fs::read_dir(&files).unwrap().count(), 0);
}

/// `read` gives the whole text, the file of each image numbered like its marker, and the items.
#[test]
fn read_shows_the_whole_note_its_image_files_and_its_items() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let img = e.dir.path().join("foto.png");
    std::fs::write(&img, tiny_png()).unwrap();
    let text = "a migração do banco quebrou aqui: [imagem 1] e não é só o índice; vamos de postgres #notas";
    let o = e.run(&["note", text, "--image", img.to_str().unwrap()]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let r = e.run(&["read", &id_of(&o.stdout)]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains(text), "the whole text: {}", r.stdout);
    let line = r
        .stdout
        .lines()
        .find(|l| l.trim_start().starts_with("[imagem 1]"))
        .unwrap_or_else(|| panic!("no image line: {}", r.stdout));
    let file = line.split_whitespace().nth(2).unwrap();
    assert_eq!(
        std::fs::read(file).unwrap(),
        tiny_png(),
        "the path opens the image"
    );
    assert!(line.ends_with("(image/png)"), "{line}");
    assert!(
        r.stdout.contains("  decisão · notas · Banco: Postgres"),
        "{}",
        r.stdout
    );
}

#[test]
fn config_refuses_an_empty_prompt_resets_and_shows() {
    let e = Env::new();
    let shown = e.run(&["config"]);
    assert_eq!(shown.code, 0, "{}", shown.stderr);
    assert!(
        shown.stdout.contains("Provedor: nenhum"),
        "{}",
        shown.stdout
    );
    assert!(
        shown.stdout.contains("Orientações do prompt: as do ibid"),
        "{}",
        shown.stdout
    );
    for empty in ["", "   "] {
        let r = e.run(&["config", "prompt", empty]);
        assert_eq!(r.code, 1);
        assert!(r.stderr.contains("vazio"), "{}", r.stderr);
    }
    assert_eq!(
        e.run(&["config", "prompt", "Organize com cuidado."])
            .stdout
            .trim(),
        "Orientações do prompt salvas; o formato da resposta continua o do ibid."
    );
    assert!(
        e.run(&["config"])
            .stdout
            .contains("Orientações do prompt: personalizadas")
    );
    assert_eq!(e.run(&["config", "prompt", "--reset"]).code, 0);
    assert!(
        e.run(&["config"])
            .stdout
            .contains("Orientações do prompt: as do ibid")
    );
    e.run(&["config", "provider", "claude"]);
    e.run(&["config", "model", "haiku"]);
    let shown = e.run(&["config"]).stdout;
    assert!(
        shown.contains("Provedor: claude") && shown.contains("Modelo: haiku"),
        "{shown}"
    );
}

#[test]
fn usage_errors_are_portuguese_with_exit_2_and_help_too() {
    let e = Env::new();
    let o = e.run(&["undo"]);
    assert_eq!(o.code, 2);
    assert!(o.stdout.is_empty());
    assert_eq!(
        o.stderr.trim(),
        "Não entendi o comando. Rode `ibid --help` para ver os comandos."
    );
    let o = e.run(&["bobagem"]);
    assert_eq!(o.code, 2);
    for args in [&["--help"][..], &["note", "--help"], &["config", "--help"]] {
        let h = e.run(args);
        assert_eq!(h.code, 0, "{args:?}");
        assert!(h.stdout.contains("Uso:"), "{}", h.stdout);
        for english in ["Usage", "Options:", "Print help", "Commands:", "Arguments:"] {
            assert!(!h.stdout.contains(english), "{english}: {}", h.stdout);
        }
    }
    let h = e.run(&["--help"]).stdout;
    for word in ["log", "purge", "delete", "restore", "providers"] {
        assert!(h.contains(word), "{h}");
    }
}

#[test]
fn a_newer_database_is_reported_with_the_right_advice() {
    let e = Env::new();
    let db = e.dir.path().join("ibid.db");
    let mut bytes = std::fs::read(&db).unwrap();
    bytes[60..64].copy_from_slice(&99u32.to_be_bytes()); // `user_version` in the header
    std::fs::write(&db, &bytes).unwrap();
    let _ = std::fs::remove_file(e.dir.path().join("ibid.db-wal"));
    let _ = std::fs::remove_file(e.dir.path().join("ibid.db-shm"));
    let o = e.run(&["log"]);
    assert_eq!(o.code, 1);
    assert_eq!(
        o.stderr.trim(),
        "Este banco foi criado por uma versão mais nova do ibid. Atualize o ibid para abrir."
    );
}

#[test]
fn a_file_that_is_not_a_database_is_never_touched() {
    let dir = TempDir::new().unwrap();
    let f = dir.path().join("a.txt");
    std::fs::write(&f, "x").unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_ibid"));
    c.args(["log"]).env("IBID_DB", &f);
    let o = out(c);
    assert_eq!(o.code, 1);
    assert!(
        o.stderr
            .contains("existe e não é um banco do ibid. Não mexi nele."),
        "{}",
        o.stderr
    );
    assert!(o.stderr.contains("a.txt"), "{}", o.stderr);
    assert_eq!(std::fs::read(&f).unwrap(), b"x");
}

#[test]
fn the_default_database_lives_in_the_user_data_dir() {
    let dir = TempDir::new().unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_ibid"));
    c.args(["project", "add", "notas"])
        .env_remove("IBID_DB")
        .env("XDG_DATA_HOME", dir.path());
    assert_eq!(out(c).code, 0);
    assert!(dir.path().join("ibid").join("ibid.db").is_file());
}

#[test]
fn another_waiting_note_is_organized_first_and_said_so() {
    let e = Env::new();
    e.run_without_model(&["note", "primeira nota"]);
    e.model_says(POSTGRES);
    let o = e.run(&["note", "segunda nota #notas"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout
            .contains("Antes, organizei uma nota que estava esperando («primeira nota»):"),
        "{}",
        o.stdout
    );
}

// ---- fixes round 2 ----

fn help_of(e: &Env, args: &[&str]) -> String {
    let mut a = args.to_vec();
    a.push("--help");
    let h = e.run(&a);
    assert_eq!(h.code, 0, "{args:?}: {}", h.stderr);
    h.stdout
}

#[test]
fn every_help_screen_is_free_of_english_placeholders() {
    let e = Env::new();
    let screens: &[&[&str]] = &[
        &[],
        &["project"],
        &["project", "add"],
        &["note"],
        &["log"],
        &["retry"],
        &["undo"],
        &["redo"],
        &["delete"],
        &["restore"],
        &["answer"],
        &["dismiss"],
        &["show"],
        &["search"],
        &["purge"],
        &["providers"],
        &["config"],
        &["config", "provider"],
        &["config", "model"],
        &["config", "prompt"],
        &["github"],
        &["github", "repos"],
        &["github", "import"],
        &["github", "link"],
        &["github", "unlink"],
        &["github", "read"],
    ];
    for args in screens {
        let h = help_of(&e, args);
        for english in [
            "COMMAND", "OPTIONS", "TEXT", "MESSAGE", "QUESTION", "VALUE", "COUNT", "NAME",
            "PROJECT", "FILE", "default", "ACTION",
        ] {
            assert!(
                !h.split(|c: char| !c.is_alphabetic()).any(|w| w == english),
                "{args:?} has «{english}»:\n{h}"
            );
        }
        assert!(h.contains("Uso: ibid"), "{args:?}:\n{h}");
    }
    assert!(help_of(&e, &["log"]).contains("(padrão: 20)"));
    assert!(help_of(&e, &["note"]).contains("--image <ARQUIVO>"));
    assert!(help_of(&e, &["note"]).contains("`--`"));
    assert!(help_of(&e, &[]).contains("<COMANDO>"));
}

#[test]
fn reset_prompt_stores_blank_and_shows_the_built_in() {
    let e = Env::new();
    e.run(&["config", "prompt", "Organize com cuidado."]);
    assert!(
        e.run(&["config"])
            .stdout
            .contains("Orientações do prompt: personalizadas")
    );
    assert_eq!(e.run(&["config", "prompt", "--reset"]).code, 0);
    assert!(
        e.run(&["config"])
            .stdout
            .contains("Orientações do prompt: as do ibid")
    );
    // With the prompt restored the note is still structured normally.
    e.model_says(POSTGRES);
    e.note("banco #notas");
    assert!(e.run(&["show", "notas"]).stdout.contains("Banco: Postgres"));
}

#[test]
fn an_item_without_project_is_listed_in_the_inbox_view() {
    let e = Env::new();
    e.model_says(r#"{"claims":[{"label":"c1","kind":"task","text":"Comprar pão","entities":[],"due":null,"needs_answer":false}],"relations":[],"question":null}"#);
    let (o, _) = e.note("comprar pão");
    assert!(
        o.stdout
            .contains("tarefa · Notas sem projeto · Comprar pão"),
        "{}",
        o.stdout
    );
    let show = e.run(&["show", "Notas sem projeto"]).stdout;
    assert!(show.contains("Comprar pão"), "{show}");
    assert!(
        e.run(&["search", "pão"])
            .stdout
            .contains("Notas sem projeto")
    );
}

#[test]
fn an_empty_claims_list_is_a_saved_note_with_no_items() {
    let e = Env::new();
    e.model_says(r#"{"claims":[],"relations":[],"question":null}"#);
    let o = e.run(&["note", "só um oi"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert_eq!(lines.len(), 2, "{}", o.stdout);
    assert!(lines[0].starts_with("Nota salva (código "), "{}", o.stdout);
    let id = id_of(&o.stdout);
    assert_eq!(
        lines[1],
        format!("Não encontrei nenhum item nela. Para tentar de novo, rode `ibid retry {id}`.")
    );
    assert!(e.run(&["log"]).stdout.contains("organizada"));
    // Zero items is not a dead end: `retry` calls the model again.
    let r = e.run(&["retry", &id]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        r.stdout.trim(),
        format!(
            "Organizei a nota, mas não encontrei nenhum item nela. Para tentar de novo, rode `ibid retry {id}`."
        )
    );
    e.model_says(POSTGRES);
    let r = e.run(&["retry", &id]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("Banco: Postgres"), "{}", r.stdout);
    let again = e.run(&["retry", &id]);
    assert_eq!(again.code, 1);
    assert!(
        again.stderr.contains("já foi organizada"),
        "{}",
        again.stderr
    );
}

#[test]
fn a_note_with_only_an_image_is_allowed() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let img = e.dir.path().join("foto.png");
    std::fs::write(&img, tiny_png()).unwrap();
    let o = e.run(&["note", "--image", img.to_str().unwrap()]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.contains(
            "A nota e a imagem foram salvas. O modelo ainda não lê imagens, então nada foi organizado."
        ),
        "{}",
        o.stdout
    );
    assert!(!o.stdout.contains("ibid retry"), "{}", o.stdout);
    assert!(e.run(&["log"]).stdout.contains("(só imagem)"));
    // Without text and without an image the note is empty.
    let empty = e.run(&["note", ""]);
    assert_eq!(empty.code, 1);
    assert!(
        empty
            .stderr
            .contains("A nota está vazia. Escreva um texto ou passe uma imagem com --image."),
        "{}",
        empty.stderr
    );
}

#[test]
fn a_note_that_is_exactly_help_needs_the_double_dash() {
    let e = Env::new();
    e.model_says(POSTGRES);
    assert!(e.run(&["note", "--help"]).stdout.contains("Uso:"));
    let o = e.run(&["note", "--", "--help"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(e.run(&["log"]).stdout.contains("«--help»"));
}

#[test]
fn unknown_provider_and_image_messages() {
    let e = Env::new();
    let o = e.run(&["config", "provider", "gpt"]);
    assert_eq!(o.code, 1);
    assert_eq!(
        o.stderr.trim(),
        "Não conheço o provedor «gpt». O único que pode ser usado é claude."
    );
}

#[test]
fn log_full_prints_whole_ids_that_work_as_codes() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let (_, code) = e.note("banco #notas");
    let full = e.run(&["log", "--full"]).stdout;
    let id = full.split_whitespace().next().unwrap().to_string();
    assert_eq!(id.len(), 36, "{full}");
    assert!(id.ends_with(&code), "{full}");
    assert_eq!(e.run(&["undo", &id]).code, 0);
    assert_eq!(e.run(&["redo", &id.replace('-', "")]).code, 0);
}

#[test]
fn a_note_is_organized_even_if_stdout_is_already_closed() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader); // nobody reads: every write fails with a broken pipe
    let mut c = e.command(&["note", "banco #notas"]);
    c.stdout(writer);
    let o = out_status(c);
    assert_eq!(o.0, 0, "{}", o.1);
    assert!(o.1.is_empty(), "{}", o.1);
    let log = e.run(&["log"]).stdout;
    assert!(log.contains("organizada"), "{log}");
}

fn out_status(mut c: Command) -> (i32, String) {
    let o = c.stderr(std::process::Stdio::piped()).output().unwrap();
    (
        o.status.code().unwrap(),
        String::from_utf8(o.stderr).unwrap(),
    )
}

#[cfg(target_os = "linux")]
#[test]
fn a_write_error_other_than_a_closed_pipe_is_one_sentence() {
    let e = Env::new();
    let mut c = e.command(&["log"]);
    c.stdout(
        std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap(),
    );
    let (code, stderr) = out_status(c);
    assert_eq!(code, 1);
    assert_eq!(stderr.trim(), "Não consegui escrever a saída.");
}

#[test]
fn an_empty_ibid_db_counts_as_unset() {
    let dir = TempDir::new().unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_ibid"));
    c.args(["project", "add", "notas"])
        .env("IBID_DB", "")
        .env("XDG_DATA_HOME", dir.path());
    assert_eq!(out(c).code, 0);
    assert!(dir.path().join("ibid").join("ibid.db").is_file());
}

#[test]
fn retry_without_a_provider_leaves_the_note_as_it_was() {
    let e = Env::new();
    // Without a response file: the note ends up "não consegui organizar".
    let (_, id) = e.note("banco vai ser postgres #notas");
    let before = e.run(&["log"]).stdout;
    assert!(
        before.contains("não consegui organizar: o modelo não está disponível"),
        "{before}"
    );
    let r = e.run_without_model(&["retry", &id]);
    assert_eq!(r.code, 1);
    assert!(r.stdout.is_empty());
    assert!(
        r.stderr.contains("nenhum modelo está configurado"),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr.contains("ibid config provider claude"),
        "{}",
        r.stderr
    );
    assert_eq!(e.run(&["log"]).stdout, before);
}

#[test]
fn a_pending_item_has_one_tag_in_search_and_one_in_the_note_output() {
    let e = Env::new();
    e.model_says(ASKS);
    let (o, _) = e.note("remarca a apresentação #notas");
    assert!(
        o.stdout
            .contains("tarefa · notas · Remarcar a apresentação (aguarda a sua resposta)"),
        "{}",
        o.stdout
    );
    let s = e.run(&["search", "Remarcar", "--all"]).stdout;
    assert!(s.contains("[aguarda resposta]"), "{s}");
    assert!(!s.contains("(aguarda a sua resposta)"), "{s}");
}

#[test]
fn a_database_of_another_application_is_refused_untouched() {
    let e = Env::new();
    let db = e.dir.path().join("outro.db");
    // A SQLite database that is not ibid's: the same folder, created by ibid itself and emptied of
    // its version.
    let mut bytes = std::fs::read(e.dir.path().join("ibid.db")).unwrap();
    bytes[60..64].copy_from_slice(&0u32.to_be_bytes());
    std::fs::write(&db, &bytes).unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_ibid"));
    c.args(["log"]).env("IBID_DB", &db);
    let o = out(c);
    assert_eq!(o.code, 1);
    assert!(
        o.stderr
            .contains("existe e não é um banco do ibid. Não mexi nele."),
        "{}",
        o.stderr
    );
    assert_eq!(std::fs::read(&db).unwrap(), bytes);
}

#[test]
fn an_empty_follow_up_after_answer_keeps_the_item_and_retry_completes_it() {
    let e = Env::new();
    e.model_says(ASKS);
    let (o, id) = e.note("remarca a apresentação #notas");
    let q = o
        .stdout
        .split("ibid answer ")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    e.model_says(r#"{"claims":[],"relations":[],"question":null}"#);
    let a = e.run(&["answer", &q, "Migração do banco"]);
    assert_eq!(a.code, 0, "{}", a.stderr);
    assert!(a.stdout.contains("Resposta salva."), "{}", a.stdout);
    assert!(a.stdout.contains("não consegui organizar"), "{}", a.stdout);
    assert!(
        a.stdout.contains(&format!("ibid retry {id}")),
        "{}",
        a.stdout
    );
    assert!(e.run(&["log"]).stdout.contains("não consegui organizar"));
    e.model_says(COMPLETED);
    let r = e.run(&["retry", &id]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let show = e.run(&["show", "notas"]).stdout;
    assert!(
        show.contains("Remarcar a apresentação da migração do banco"),
        "{show}"
    );
}

#[test]
fn an_answer_with_nothing_pending_and_no_new_items_organizes_the_note() {
    let e = Env::new();
    e.model_says(r#"{"claims":[{"label":"c1","kind":"fact","text":"A migração começou","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],"relations":[],"question":{"text":"Quer lembrar do prazo?","options":["sim","não"]}}"#);
    let (o, id) = e.note("a migração começou #notas");
    let q = o
        .stdout
        .split("ibid answer ")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    e.model_says(r#"{"claims":[],"relations":[],"question":null}"#);
    let a = e.run(&["answer", &q, "não"]);
    assert_eq!(a.code, 0, "{}", a.stderr);
    assert_eq!(
        a.stdout,
        "Resposta salva.\nOrganizei a nota:\n  fato · notas · A migração começou\n"
    );
    assert!(!a.stdout.contains("não consegui organizar"), "{}", a.stdout);
    let log = e.run(&["log"]).stdout;
    assert!(log.contains(&id) && log.contains("organizada"), "{log}");
}

#[test]
fn the_saved_line_comes_first_and_help_to_a_full_disk_fails() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let o = e.run(&["note", "banco #notas"]);
    assert!(
        o.stdout
            .lines()
            .next()
            .unwrap()
            .starts_with("Nota salva (código "),
        "{}",
        o.stdout
    );
    #[cfg(target_os = "linux")]
    {
        let mut c = e.command(&["--help"]);
        c.stdout(
            std::fs::OpenOptions::new()
                .write(true)
                .open("/dev/full")
                .unwrap(),
        );
        let (code, stderr) = out_status(c);
        assert_eq!(code, 1);
        assert_eq!(stderr.trim(), "Não consegui escrever a saída.");
    }
}

// ---- final review ----

#[test]
fn a_provider_error_shows_its_text_and_an_empty_one_says_so() {
    let e = Env::new();
    let mut c = e.command(&["note", "banco vai ser postgres #notas"]);
    c.env("IBID_FAKE_ERROR", "Error: You have hit your usage limit");
    let o = out(c);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout
            .contains("(Detalhe do provedor: Error: You have hit your usage limit)"),
        "{}",
        o.stdout
    );
    assert!(!o.stdout.contains("não pôde ser lida"), "{}", o.stdout);
    let id = id_of(&o.stdout);
    let mut c = e.command(&["retry", &id]);
    c.env("IBID_FAKE_ERROR", "");
    let r = out(c);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.contains("terminou com erro sem dizer o motivo"),
        "{}",
        r.stderr
    );
    assert!(r.stdout.is_empty(), "{}", r.stdout);
}

#[test]
fn a_malformed_response_says_what_was_wrong() {
    let e = Env::new();
    e.model_says("isto não é json");
    let o = e.run(&["note", "banco vai ser postgres #notas"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout
            .contains("a resposta do modelo não veio no formato combinado"),
        "{}",
        o.stdout
    );
    e.model_says(r#"{"claims":[{"label":"c1","kind":"decision","text":"Banco: Postgres","entities":[{"kind":"project","name":"financeiro"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#);
    let id = id_of(&o.stdout);
    let r = e.run(&["retry", &id]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr
            .contains("a resposta do modelo usou um projeto que não existe («financeiro»)"),
        "{}",
        r.stderr
    );
}

#[test]
fn two_retries_of_the_same_note_at_once_store_one_set_of_items() {
    let e = Env::new();
    for round in 0..10 {
        // Without a response file: the note stays unstructured.
        let _ = std::fs::remove_file(e.fake_path());
        let o = e.run(&[
            "note",
            &format!("banco vai ser postgres, rodada {round} #notas"),
        ]);
        assert_eq!(o.code, 0, "{}", o.stderr);
        let id = id_of(&o.stdout);
        e.model_says(&POSTGRES.replace("Banco: Postgres", &format!("Banco: Postgres {round}")));
        // Both start together, before either finishes.
        let spawn = || {
            e.command(&["retry", &id])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        };
        let (a, b) = (spawn(), spawn());
        let both = [a.wait_with_output().unwrap(), b.wait_with_output().unwrap()];
        let wanted = format!("Banco: Postgres {round}");
        for o in &both {
            let err = String::from_utf8_lossy(&o.stderr);
            let stdout = String::from_utf8_lossy(&o.stdout);
            match o.status.code() {
                // Whoever exits 0 says what was saved, even if the other one saved first.
                Some(0) => assert!(err.is_empty() && stdout.contains(&wanted), "{stdout}{err}"),
                Some(1) => assert_eq!(err.trim().lines().count(), 1, "{err}"),
                c => panic!("code {c:?}: {err}"),
            }
        }
        let all = e.run(&["search", "postgres", "--all"]).stdout;
        assert_eq!(all.matches(&format!("{wanted} ")).count(), 1, "{all}");
    }
}

// ---- GitHub, with a fake `gh` ----

/// A fake `gh`: records each call (the argv on one line) in `argv` and answers by the last
/// argument, with the file `answers/<key>` (exit 0) or `answers/<key>.err` (exit 1); without
/// one, by the last argument with its `since=…&` taken out.
/// Without an answer, it does what `gh` does on a 404. The child's PATH is only its own folder:
/// the real `gh` is never found.
struct Gh {
    dir: TempDir,
}

const OPEN_SITE: &str =
    "repos/acme/site/issues?state=open&sort=updated&direction=desc&per_page=100&page=1";
const OPEN_API: &str =
    "repos/acme/api-de-notas/issues?state=open&sort=updated&direction=desc&per_page=100&page=1";
/// A later read of acme/site, as the fake `gh` keys it: without the `since=…` that changes each
/// run.
const CHANGED_SITE: &str = "repos/acme/site/issues?state=all&sort=updated&per_page=100&page=1";
const ISSUE_12: &str = "repos/acme/site/issues/12";
const USER_REPOS: &str = "user/repos?per_page=100&sort=pushed";
const CITES_12: &str = r#"{"claims":[{"label":"c1","kind":"task","text":"Revisar a migração antes de fechar","entities":[{"kind":"project","name":"site"},{"kind":"issue","name":"acme/site#12"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#;

fn key(endpoint: &str) -> String {
    endpoint.replace(['/', '?', '&', '='], "_")
}

impl Gh {
    fn new() -> Self {
        let g = Gh {
            dir: TempDir::new().unwrap(),
        };
        let d = g.dir.path();
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::create_dir_all(d.join("answers")).unwrap();
        let script = format!(
            r#"#!/bin/sh
PATH=/usr/bin:/bin
d='{}'
printf '%s\n' "$*" >> "$d/argv"
for a; do last=$a; done
k=$(printf '%s' "$last" | tr '/?&=' '____')
[ -f "$d/answers/$k" ] || [ -f "$d/answers/$k.err" ] || k=$(printf '%s' "$last" | sed 's/since=[^&]*&//' | tr '/?&=' '____')
if [ -f "$d/answers/$k.err" ]; then cat "$d/answers/$k.err" >&2; exit 1; fi
if [ -f "$d/answers/$k" ]; then cat "$d/answers/$k"; exit 0; fi
if [ -f "$d/answers/default.err" ]; then cat "$d/answers/default.err" >&2; exit 4; fi
echo 'gh: Not Found (HTTP 404)' >&2
exit 1
"#,
            d.display()
        );
        let gh = d.join("bin").join("gh");
        std::fs::write(&gh, script).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
        g.answer("--active", "");
        g.answer(
            USER_REPOS,
            r#"[{"full_name":"acme/site"},{"full_name":"Acme/Api-De-Notas"}]"#,
        );
        g
    }

    fn answer(&self, endpoint: &str, body: &str) {
        let a = self.dir.path().join("answers");
        let _ = std::fs::remove_file(a.join(format!("{}.err", key(endpoint))));
        std::fs::write(a.join(key(endpoint)), body).unwrap();
    }

    fn fail(&self, endpoint: &str, stderr: &str) {
        let a = self.dir.path().join("answers");
        let _ = std::fs::remove_file(a.join(key(endpoint)));
        std::fs::write(a.join(format!("{}.err", key(endpoint))), stderr).unwrap();
    }

    /// `gh` answers like someone who never logged in.
    fn log_out(&self) {
        let a = self.dir.path().join("answers");
        std::fs::remove_file(a.join("--active")).unwrap();
        std::fs::write(
            a.join("default.err"),
            "To get started with GitHub CLI, please run:  gh auth login",
        )
        .unwrap();
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.path().join("argv"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

/// An issue (or PR) of acme/site in the REST API format. `state`: open, closed or merged.
fn item_json(n: u64, title: &str, state: &str, pr: bool) -> String {
    let closed_at = match state {
        // It closed after any note of the test.
        "open" => "null".to_owned(),
        _ => format!(
            "\"{}\"",
            (chrono::Utc::now() + chrono::Duration::hours(1))
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
        ),
    };
    let pull = if pr {
        let merged = if state == "merged" {
            &closed_at
        } else {
            "null"
        };
        format!(r#","pull_request":{{"merged_at":{merged}}}"#)
    } else {
        String::new()
    };
    let raw_state = if state == "open" { "open" } else { "closed" };
    let path = if pr { "pull" } else { "issues" };
    format!(
        r#"{{"repository_url":"https://api.github.com/repos/acme/site","html_url":"https://github.com/acme/site/{path}/{n}","number":{n},"title":"{title}","state":"{raw_state}","updated_at":"2026-12-16T12:00:00Z","closed_at":{closed_at}{pull}}}"#
    )
}

fn open_site_both() -> String {
    format!(
        "[{},{}]",
        item_json(15, "feat: ação de exportar", "open", true),
        item_json(12, "Migração do banco", "open", false)
    )
}

impl Env {
    /// With a PATH holding only the fake `gh`.
    fn gh(&self, gh: &Gh, args: &[&str]) -> Out {
        let mut c = self.command(args);
        c.env("PATH", gh.dir.path().join("bin"));
        out(c)
    }

    /// With a PATH without any `gh`.
    fn no_gh(&self, args: &[&str]) -> Out {
        let mut c = self.command(args);
        c.env("PATH", "");
        out(c)
    }
}

const NO_GH: &str = "O programa gh não está instalado. O ibid usa o gh para ler issues e PRs do GitHub; sem ele, o resto funciona normalmente.";
const NO_LOGIN: &str = "O gh está instalado, mas sem login. Rode `gh auth login` e tente de novo.";

#[test]
fn without_gh_everything_else_works() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let o = e.no_gh(&["note", "banco vai ser postgres #notas"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.contains("decisão · notas · Banco: Postgres"),
        "{}",
        o.stdout
    );
    let show = e.no_gh(&["show", "notas"]);
    assert!(show.stdout.contains("Banco: Postgres"), "{}", show.stdout);
    assert!(!show.stdout.contains("Issues e PRs"), "{}", show.stdout);
    assert!(
        e.no_gh(&["search", "postgres"])
            .stdout
            .contains("Banco: Postgres")
    );

    let status = e.no_gh(&["github"]);
    assert_eq!(status.code, 0, "{}", status.stderr);
    assert!(status.stdout.contains(NO_GH), "{}", status.stdout);
    let read = e.no_gh(&["github", "read"]);
    assert_eq!(read.code, 1);
    assert_eq!(read.stderr.trim(), NO_GH);
    let repos = e.no_gh(&["github", "repos"]);
    assert_eq!(repos.code, 1);
    assert_eq!(repos.stderr.trim(), NO_GH);
    // Linking does not need gh; only the read that comes after.
    let link = e.no_gh(&["github", "link", "notas", "acme/site"]);
    assert_eq!(link.code, 1);
    assert!(
        link.stdout.contains("acme/site ligado ao projeto «notas»."),
        "{}",
        link.stdout
    );
    assert!(link.stderr.contains(NO_GH), "{}", link.stderr);
}

#[test]
fn gh_without_login_says_how_to_log_in() {
    let e = Env::new();
    let gh = Gh::new();
    gh.log_out();
    let status = e.gh(&gh, &["github"]);
    assert_eq!(status.code, 0, "{}", status.stderr);
    assert!(
        status.stdout.contains("não confirmou o login"),
        "{}",
        status.stdout
    );
    assert!(status.stdout.contains("gh auth login"), "{}", status.stdout);
    let link = e.gh(&gh, &["github", "link", "notas", "acme/site"]);
    assert_eq!(link.code, 1);
    assert!(link.stdout.contains("acme/site ligado"), "{}", link.stdout);
    assert!(link.stderr.contains(NO_LOGIN), "{}", link.stderr);
}

#[test]
fn import_creates_links_and_reads() {
    let e = Env::new();
    let gh = Gh::new();
    gh.answer(OPEN_SITE, &open_site_both());
    let o = e.gh(&gh, &["github", "import", "Acme/Site"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout
            .contains("Projeto «site» criado e ligado a acme/site."),
        "{}",
        o.stdout
    );
    assert!(
        o.stdout.contains("1 issue e 1 PR lidos de acme/site."),
        "{}",
        o.stdout
    );
    let status = e.gh(&gh, &["github"]).stdout;
    assert!(
        status.contains("  acme/site · projeto «site» · lido em "),
        "{status}"
    );
    let show = e.gh(&gh, &["show", "site"]).stdout;
    assert!(show.contains("Issues e PRs abertos"), "{show}");
    assert!(
        show.contains("  acme/site#12 · issue · Migração do banco"),
        "{show}"
    );
    assert!(
        show.contains("  acme/site#15 · PR · feat: ação de exportar"),
        "{show}"
    );

    for bad in ["acme", "../x", "acme/site/extra"] {
        let o = e.gh(&gh, &["github", "import", bad]);
        assert_eq!(o.code, 2, "{bad}");
        assert!(o.stderr.contains("dono/repo"), "{}", o.stderr);
    }
}

#[test]
fn import_with_a_taken_name_points_to_link() {
    let e = Env::new();
    let gh = Gh::new();
    assert_eq!(e.run(&["project", "add", "site"]).code, 0);
    let o = e.gh(&gh, &["github", "import", "acme/site"]);
    assert_eq!(o.code, 1);
    assert!(
        o.stderr.contains("`ibid github link site acme/site`"),
        "{}",
        o.stderr
    );
}

/// Brings in acme/site with #12 and #15 open and saves a note that cites #12.
fn site_with_a_note_citing_12(e: &Env, gh: &Gh) {
    gh.answer(OPEN_SITE, &open_site_both());
    assert_eq!(e.gh(gh, &["github", "import", "acme/site"]).code, 0);
    e.model_says(CITES_12);
    let o = e.gh(gh, &["note", "revisar a migração antes de fechar #site"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
}

#[test]
fn a_note_citing_an_issue_shows_under_it() {
    let e = Env::new();
    let gh = Gh::new();
    site_with_a_note_citing_12(&e, &gh);
    let show = e.gh(&gh, &["show", "site"]).stdout;
    let lines: Vec<&str> = show.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with("  acme/site#12 · issue"))
        .expect(&show);
    assert!(
        lines[at + 1].starts_with("    tarefa · site · Revisar a migração antes de fechar"),
        "{show}"
    );
    assert!(!show.contains("possivelmente vencido"), "{show}");
}

#[test]
fn closing_an_issue_marks_the_item() {
    let e = Env::new();
    let gh = Gh::new();
    site_with_a_note_citing_12(&e, &gh);
    // A later read brings only what changed: #12 closed; #15 stays open as it was.
    gh.answer(
        CHANGED_SITE,
        &format!("[{}]", item_json(12, "Migração do banco", "closed", false)),
    );
    let o = e.gh(&gh, &["github", "read"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout
            .contains("1 PR lido de acme/site (nenhuma issue aberta)."),
        "{}",
        o.stdout
    );
    assert!(
        o.stdout
            .contains("Fecharam desde a última leitura: acme/site#12 (Migração do banco)."),
        "{}",
        o.stdout
    );
    let show = e.gh(&gh, &["show", "site"]).stdout;
    assert!(
        show.contains(
            "tarefa · site · Revisar a migração antes de fechar [possivelmente vencido: acme/site#12 fechou]"
        ),
        "{show}"
    );
    assert!(!show.contains("acme/site#12 · issue"), "{show}");
}

#[test]
fn read_reports_a_repo_it_could_not_read_and_keeps_going() {
    let e = Env::new();
    let gh = Gh::new();
    gh.answer(OPEN_SITE, &open_site_both());
    assert_eq!(e.gh(&gh, &["github", "import", "acme/site"]).code, 0);
    // acme/api-de-notas has no answer: the fake gh returns 404.
    let link = e.gh(&gh, &["github", "link", "notas", "acme/api-de-notas"]);
    assert_eq!(link.code, 1);
    // Right after linking, the typed name is the suspect, not a rename.
    assert!(
        link.stderr.contains(
            "acme/api-de-notas não foi lido: o repositório não existe ou a sua conta não tem acesso. Confira o nome."
        ),
        "{}",
        link.stderr
    );
    assert!(!link.stderr.contains("mudou de nome"), "{}", link.stderr);
    let show = e.gh(&gh, &["show", "notas"]).stdout;
    assert!(
        show.contains("  acme/api-de-notas ainda não foi lido. Rode `ibid github read notas`."),
        "{show}"
    );
    let status = e.gh(&gh, &["github"]).stdout;
    assert!(
        status.contains("  acme/api-de-notas · projeto «notas» · ainda não lido"),
        "{status}"
    );
    gh.answer(CHANGED_SITE, "[]");
    let o = e.gh(&gh, &["github", "read"]);
    assert_eq!(o.code, 1);
    assert!(
        o.stdout.contains("1 issue e 1 PR lidos de acme/site."),
        "{}",
        o.stdout
    );
    assert!(
        o.stderr.contains(
            "acme/api-de-notas não foi lido: o repositório não existe ou a sua conta não tem acesso."
        ),
        "{}",
        o.stderr
    );
    assert!(
        o.stderr
            .contains("Se ele mudou de nome no GitHub, desligue o nome antigo e ligue o novo."),
        "{}",
        o.stderr
    );
    gh.fail(OPEN_API, "gh: API rate limit exceeded for user (HTTP 403)");
    let o = e.gh(&gh, &["github", "read", "notas"]);
    assert_eq!(o.code, 1);
    assert!(o.stderr.contains("limitou"), "{}", o.stderr);
    assert!(o.stdout.is_empty(), "{}", o.stdout);
    let o = e.gh(&gh, &["github", "read", "nada"]);
    assert_eq!(o.code, 1);
    assert!(
        o.stderr.contains("Não existe o projeto «nada»"),
        "{}",
        o.stderr
    );
}

#[test]
fn unlink_keeps_notes_and_items() {
    let e = Env::new();
    let gh = Gh::new();
    site_with_a_note_citing_12(&e, &gh);
    let o = e.gh(&gh, &["github", "unlink", "site", "acme/site"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.contains("acme/site desligado do projeto «site»."),
        "{}",
        o.stdout
    );
    let show = e.gh(&gh, &["show", "site"]).stdout;
    assert!(
        show.contains("Revisar a migração antes de fechar"),
        "{show}"
    );
    assert!(!show.contains("Issues e PRs abertos"), "{show}");
    let again = e.gh(&gh, &["github", "unlink", "site", "acme/site"]);
    assert_eq!(again.code, 1);
    assert!(again.stderr.contains("não está ligado"), "{}", again.stderr);
}

#[test]
fn no_command_writes_to_github() {
    let e = Env::new();
    let gh = Gh::new();
    gh.answer(OPEN_SITE, &open_site_both());
    let script: &[&[&str]] = &[
        &["github"],
        &["github", "repos"],
        &["github", "import", "acme/site"],
        &["github", "link", "notas", "acme/api-de-notas"],
        &["github", "read"],
        &["github", "read", "site"],
        &["github", "unlink", "notas", "acme/api-de-notas"],
        &["github"],
        &["show", "site"],
    ];
    for args in script {
        e.gh(&gh, args);
    }
    let repos = e.gh(&gh, &["github", "repos"]).stdout;
    assert!(repos.contains("acme/site (ligado)"), "{repos}");
    assert!(repos.contains("acme/api-de-notas\n"), "{repos}");
    gh.answer(OPEN_SITE, "[]");
    gh.answer(
        ISSUE_12,
        &item_json(12, "Migração do banco", "closed", false),
    );
    gh.answer(
        "repos/acme/site/issues/15",
        &item_json(15, "feat: ação de exportar", "merged", true),
    );
    e.gh(&gh, &["github", "read", "site"]);
    let calls = gh.calls();
    assert!(calls.len() > 8, "{calls:?}");
    for c in &calls {
        let ok = c == "auth status --active"
            || c == &format!("api --paginate {USER_REPOS}")
            || paged_read(c)
            || c == "api repos/acme/site"
            || c == "api repos/acme/api-de-notas"
            || (c.starts_with("api repos/acme/site/issues/")
                && c["api repos/acme/site/issues/".len()..]
                    .bytes()
                    .all(|b| b.is_ascii_digit()));
        assert!(ok, "call outside the read-only forms: {c}");
    }
}

/// `api repos/acme/<name>/issues?…&page=<n>`: a first read (open ones, newest first) or a later
/// one (what changed since an instant), one page at a time.
fn paged_read(c: &str) -> bool {
    let Some(rest) = [
        "api repos/acme/site/issues?",
        "api repos/acme/api-de-notas/issues?",
    ]
    .iter()
    .find_map(|p| c.strip_prefix(p)) else {
        return false;
    };
    let Some((query, page)) = rest.rsplit_once("&per_page=100&page=") else {
        return false;
    };
    let since_ok = |s: &str| {
        s.len() == 20
            && s.bytes()
                .all(|b| b.is_ascii_digit() || b"-:TZ".contains(&b))
    };
    let query_ok = query == "state=open&sort=updated&direction=desc"
        || query
            .strip_prefix("state=all&since=")
            .and_then(|q| q.strip_suffix("&sort=updated"))
            .is_some_and(since_ok);
    query_ok && !page.is_empty() && page.bytes().all(|b| b.is_ascii_digit())
}

#[test]
fn import_of_a_missing_repo_creates_nothing() {
    let e = Env::new();
    let gh = Gh::new();
    let o = e.gh(&gh, &["github", "import", "acme/sitee"]);
    assert_eq!(o.code, 1);
    assert_eq!(o.stdout, "");
    assert_eq!(
        o.stderr.trim(),
        "acme/sitee não foi lido: o repositório não existe ou a sua conta não tem acesso. Confira o nome."
    );
    let status = e.gh(&gh, &["github"]).stdout;
    assert!(status.contains("Nenhum repositório ligado"), "{status}");
    let show = e.run(&["show", "sitee"]);
    assert_ne!(show.code, 0, "{}", show.stdout);
    // With the right name, the same command creates the project.
    gh.answer(OPEN_SITE, &open_site_both());
    assert_eq!(e.gh(&gh, &["github", "import", "acme/site"]).code, 0);
}

#[test]
fn link_says_check_the_name_only_for_the_repo_just_typed() {
    let e = Env::new();
    let gh = Gh::new();
    gh.answer(OPEN_SITE, &open_site_both());
    assert_eq!(e.gh(&gh, &["github", "link", "notas", "acme/site"]).code, 0);
    gh.fail(OPEN_SITE, "gh: Not Found (HTTP 404)");
    gh.answer(OPEN_API, "[]");
    let o = e.gh(&gh, &["github", "link", "notas", "acme/api-de-notas"]);
    assert_eq!(o.code, 1);
    assert_eq!(
        o.stderr.trim(),
        "acme/site não foi lido: o repositório não existe ou a sua conta não tem acesso. Se ele mudou de nome no GitHub, desligue o nome antigo e ligue o novo."
    );
}

#[test]
fn read_failures_say_what_to_do() {
    let e = Env::new();
    let gh = Gh::new();
    gh.answer(OPEN_SITE, &open_site_both());
    assert_eq!(e.gh(&gh, &["github", "import", "acme/site"]).code, 0);
    gh.answer(CHANGED_SITE, "[]");
    let again = e.gh(&gh, &["github", "link", "site", "acme/site"]);
    assert_eq!(again.code, 0, "{}", again.stderr);
    assert!(
        again
            .stdout
            .contains("acme/site já estava ligado ao projeto «site»."),
        "{}",
        again.stdout
    );
    let cases = [
        (
            "error connecting to api.github.com",
            "o GitHub não respondeu. Confira a internet e tente de novo.",
        ),
        (
            "something odd happened",
            "o gh devolveu um erro (Detalhe do gh: something odd happened). Tente de novo; se continuar, rode `gh auth status`.",
        ),
        (
            "",
            "o gh terminou com erro e não disse o motivo. Tente de novo; se continuar, rode `gh auth status`.",
        ),
    ];
    for (stderr, said) in cases {
        gh.fail(CHANGED_SITE, stderr);
        let o = e.gh(&gh, &["github", "read", "site"]);
        assert_eq!(o.code, 1);
        assert_eq!(o.stderr.trim(), format!("acme/site não foi lido: {said}"));
    }
    gh.answer(CHANGED_SITE, "<html>Unicorn!</html>");
    let o = e.gh(&gh, &["github", "read", "site"]);
    assert_eq!(
        o.stderr.trim(),
        "acme/site não foi lido: a resposta do gh veio num formato inesperado. Tente de novo; se continuar, confira a versão com `gh --version`."
    );
    let moved = item_json(12, "Migração do banco", "open", false)
        .replace("/repos/acme/site", "/repos/Acme/Site-Novo");
    gh.answer(CHANGED_SITE, &format!("[{moved}]"));
    let o = e.gh(&gh, &["github", "read", "site"]);
    assert_eq!(
        o.stderr.trim(),
        "acme/site não foi lido: o GitHub respondeu com outro repositório (acme/site-novo): ele deve ter mudado de nome. Desligue o nome antigo com `ibid github unlink site acme/site` e ligue o novo com `ibid github link site acme/site-novo`."
    );
    let o = e.gh(&gh, &["github", "read"]);
    assert!(
        o.stderr.contains(
            "`ibid github unlink <projeto> acme/site` e ligue o novo com `ibid github link <projeto> acme/site-novo`."
        ),
        "{}",
        o.stderr
    );
}

#[test]
fn repos_reads_every_page_and_a_refusal_says_to_check_access() {
    let e = Env::new();
    let gh = Gh::new();
    gh.answer(
        USER_REPOS,
        "[{\"full_name\":\"acme/site\"}]\n[{\"full_name\":\"acme/api-de-notas\"}]",
    );
    let o = e.gh(&gh, &["github", "repos"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(o.stdout, "  acme/site\n  acme/api-de-notas\n");
    gh.fail(
        USER_REPOS,
        "gh: Resource not accessible by integration (HTTP 403)",
    );
    let o = e.gh(&gh, &["github", "repos"]);
    assert_eq!(o.code, 1);
    assert_eq!(
        o.stderr.trim(),
        "Os seus repositórios não foram listados: o GitHub recusou o pedido. Rode `gh auth status` para conferir o acesso da sua conta."
    );
}

#[test]
fn a_gh_that_cannot_run_is_reported() {
    let e = Env::new();
    let gh = Gh::new();
    let bin = gh.dir.path().join("bin").join("gh");
    std::fs::write(&bin, "#!/caminho/que/nao/existe\n").unwrap();
    let o = e.gh(&gh, &["github"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.contains(
            "O gh foi encontrado, mas não pôde ser rodado. Confira a instalação com `gh --version`."
        ),
        "{}",
        o.stdout
    );
}

const CITES_ALL: &str = r#"{"claims":[{"label":"c1","kind":"task","text":"Revisar a migração antes de fechar","entities":[{"kind":"project","name":"site"},{"kind":"issue","name":"acme/site#12"},{"kind":"pull_request","name":"acme/site#15"}],"due":null,"needs_answer":false},{"label":"c2","kind":"fact","text":"O PR das datas resolve o fuso","entities":[{"kind":"project","name":"site"},{"kind":"pull_request","name":"acme/site#14"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#;

#[test]
fn merged_and_closed_prs_have_their_own_tags_in_one_group() {
    let e = Env::new();
    let gh = Gh::new();
    gh.answer(
        OPEN_SITE,
        &format!(
            "[{},{},{}]",
            item_json(15, "feat: ação de exportar", "open", true),
            item_json(14, "fix: migração das datas", "open", true),
            item_json(12, "Migração do banco", "open", false)
        ),
    );
    assert_eq!(e.gh(&gh, &["github", "import", "acme/site"]).code, 0);
    e.model_says(CITES_ALL);
    // The prompt lists only the open items whose titles share words with the note: all three.
    assert_eq!(
        e.gh(&gh, &["note", "migração, datas e exportar #site"])
            .code,
        0
    );
    gh.answer(
        CHANGED_SITE,
        &format!(
            "[{},{},{}]",
            item_json(12, "Migração do banco", "closed", false),
            item_json(14, "fix: migração das datas", "merged", true),
            item_json(15, "feat: ação de exportar", "closed", true)
        ),
    );
    let o = e.gh(&gh, &["github", "read"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout
            .contains("acme/site não tem issues nem PRs abertos."),
        "{}",
        o.stdout
    );
    let show = e.gh(&gh, &["show", "site"]).stdout;
    assert!(
        show.contains(
            "Revisar a migração antes de fechar [possivelmente vencido: acme/site#12 fechou, acme/site#15 foi fechado]"
        ),
        "{show}"
    );
    assert!(
        show.contains("O PR das datas resolve o fuso [possivelmente vencido: acme/site#14 entrou]"),
        "{show}"
    );
    assert!(show.contains("  Nenhuma issue ou PR aberto."), "{show}");
}

#[test]
fn a_note_cancelled_in_the_window_says_so_in_log_and_retry_organizes_it() {
    use ibid_core::model::{MessageState, StructureFailure};
    use ibid_core::ports::Store;
    let e = Env::new();
    let o = e.run_without_model(&["note", "banco vai ser postgres #notas"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let id = id_of(&o.stdout);
    // The window cancelled the structuring of this note.
    {
        let s = ibid_store_sqlite::SqliteStore::open(&e.dir.path().join("ibid.db")).unwrap();
        let m = pollster::block_on(s.oldest_waiting())
            .unwrap()
            .expect("the note");
        let cancelled = MessageState::Unstructured(StructureFailure::Cancelled);
        pollster::block_on(s.set_message_state(m.id, cancelled, chrono::Utc::now())).unwrap();
    }
    let log = e.run(&["log"]);
    assert!(
        log.stdout
            .contains("não organizada: você cancelou na janela"),
        "{}",
        log.stdout
    );
    e.model_says(POSTGRES);
    let r = e.run(&["retry", &id]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(e.run(&["show", "notas"]).stdout.contains("Banco: Postgres"));
}

/// The person's own clock, for the steps the command line has no command for.
struct Now;

impl ibid_core::ports::Clock for Now {
    fn now(&self) -> chrono::DateTime<chrono::Utc> {
        chrono::Utc::now()
    }
    fn local_date(&self, at: chrono::DateTime<chrono::Utc>) -> chrono::NaiveDate {
        at.date_naive()
    }
}

impl Env {
    /// The database the commands use, opened beside them.
    fn store(&self) -> ibid_store_sqlite::SqliteStore {
        ibid_store_sqlite::SqliteStore::open(&self.dir.path().join("ibid.db")).unwrap()
    }
}

/// A note whose only item was completed by hand shows nothing in the project, before the undo and
/// after the redo: the sentences say so instead of «não aparecem mais» / «voltaram a aparecer».
#[test]
fn undo_and_redo_of_a_note_with_nothing_shown_say_so() {
    use ibid_core::ports::Store;
    let e = Env::new();
    e.model_says(COMPLETED);
    let (_, code) = e.note("remarcar a apresentação da migração #notas");
    let s = e.store();
    let c = pollster::block_on(s.search_text("remarcar", ibid_core::ports::SearchMode::All, 1))
        .unwrap()
        .remove(0);
    pollster::block_on(ibid_core::usecases::conclude_item(&s, &Now, c.id)).unwrap();
    drop(s);
    let empty = "Nenhum item em notas por enquanto.";
    assert!(e.run(&["show", "notas"]).stdout.contains(empty));
    let undo = e.run(&["undo", &code]);
    assert_eq!(undo.code, 0, "{}", undo.stderr);
    assert_eq!(
        undo.stdout.trim(),
        "Excluída. Nenhum item dessa nota aparecia nos projetos."
    );
    let redo = e.run(&["redo", &code]);
    assert_eq!(redo.code, 0, "{}", redo.stderr);
    assert_eq!(
        redo.stdout.trim(),
        "Restaurada. Nenhum item dessa nota aparece nos projetos agora."
    );
    assert!(e.run(&["show", "notas"]).stdout.contains(empty));
}

/// `show` of a merged project, by its old name or the survivor's: the survivor's name, on the head
/// and on the items, as the window shows it.
#[test]
fn show_of_a_merged_project_uses_the_surviving_name() {
    let e = Env::new();
    assert_eq!(e.run(&["project", "add", "migração"]).code, 0);
    e.model_says(r#"{"claims":[{"label":"c1","kind":"task","text":"Revisar a ação de cobrança","entities":[{"kind":"project","name":"migração"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#);
    let (_, code) = e.note("revisar a ação #migração");
    let s = e.store();
    let [from, into] = ["migração", "notas"].map(|n| {
        pollster::block_on(ibid_core::ports::Store::entity_by_name(
            &s,
            ibid_core::model::EntityKind::Project,
            n,
        ))
        .unwrap()
        .unwrap()
        .id
    });
    pollster::block_on(ibid_core::usecases::merge(&s, &Now, from, into)).unwrap();
    drop(s);
    let want = format!("tarefa · notas · Revisar a ação de cobrança  (nota {code})");
    for typed in ["notas", "migração"] {
        let show = e.run(&["show", typed]).stdout;
        assert!(show.starts_with("notas\n"), "{show}");
        assert!(show.contains(&want), "{show}");
    }
}

#[test]
fn project_rename_changes_the_name_and_refuses_like_add() {
    let e = Env::new();
    assert_eq!(e.run(&["project", "add", "ação"]).code, 0);
    let ok = e.run(&["project", "rename", "notas", "Caderno de migração"]);
    assert_eq!(ok.code, 0, "{}", ok.stderr);
    assert!(
        ok.stdout
            .contains("Projeto «notas» agora se chama «Caderno de migração»."),
        "{}",
        ok.stdout
    );
    let taken = e.run(&["project", "rename", "caderno de migração", "AÇÃO"]);
    assert_ne!(taken.code, 0);
    assert!(
        taken.stderr.contains("O projeto «AÇÃO» já existe."),
        "{}",
        taken.stderr
    );
    let reserved = e.run(&["project", "rename", "ação", "Notas sem projeto"]);
    assert!(
        reserved.stderr.contains("é reservado"),
        "{}",
        reserved.stderr
    );
    let invalid = e.run(&["project", "rename", "ação", "o \"novo\""]);
    assert!(invalid.stderr.contains("aspas"), "{}", invalid.stderr);
    let empty = e.run(&["project", "rename", "ação", " "]);
    assert!(
        empty.stderr.contains("O novo nome está vazio."),
        "{}",
        empty.stderr
    );
    let missing = e.run(&["project", "rename", "não é só", "água viva"]);
    assert!(
        missing.stderr.contains("Não existe o projeto «não é só»."),
        "{}",
        missing.stderr
    );
    // The old name is free again.
    assert_eq!(e.run(&["project", "add", "notas"]).code, 0);
}
