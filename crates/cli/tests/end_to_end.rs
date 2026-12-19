//! Roda o binário `ibid` de verdade: um banco novo por teste e um arquivo no lugar do modelo.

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

    /// O que o "modelo" responde daqui em diante.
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

    /// Sem o modelo de mentira e com o PATH vazio: nenhum provedor à vista.
    fn run_without_model(&self, args: &[&str]) -> Out {
        let mut c = self.command(args);
        c.env_remove("IBID_FAKE_RESPONSE").env("PATH", "");
        out(c)
    }

    /// Grava uma nota e devolve o código curto impresso.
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

/// O que vem depois de "código " na saída.
fn id_of(stdout: &str) -> String {
    let rest = stdout.split("código ").nth(1).expect("sem código na saída");
    rest.chars()
        .take_while(|c| c.is_ascii_hexdigit() || *c == '-')
        .collect()
}

#[test]
fn a_decision_replaces_the_old_one_and_can_be_undone() {
    let e = Env::new();
    e.model_says(POSTGRES);
    e.note("banco vai ser postgres #notas");
    e.model_says(SQLITE);
    let (second, second_id) = e.note("mudamos pra sqlite, postgres era exagero #notas");
    assert!(
        second.stdout.contains("- decisão · Banco: Postgres"),
        "{}",
        second.stdout
    );
    assert!(
        second.stdout.contains("+ decisão · Banco: SQLite"),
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
    // Ficou guardada e esperando: com um modelo, `retry` organiza.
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
    // Sem arquivo de resposta o modelo de mentira fica indisponível.
    let o = e.run(&["note", "banco vai ser postgres #notas"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("não consegui organizar"), "{}", o.stdout);
    assert!(o.stdout.contains("ibid retry"), "{}", o.stdout);
    let id = id_of(&o.stdout);
    e.model_says(POSTGRES);
    assert_eq!(e.run(&["retry", &id]).code, 0);
    assert!(e.run(&["show", "notas"]).stdout.contains("Banco: Postgres"));
    // Já organizada: tentar de novo é erro claro.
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
    assert_eq!(o.code, 2);
    assert!(o.stdout.contains("--yes"), "{}", o.stdout);
    assert!(e.run(&["show", "notas"]).stdout.contains("Banco: Postgres"));
}

#[test]
fn purge_with_yes_removes_the_text_everywhere() {
    let e = Env::new();
    e.model_says(POSTGRES);
    let (_, id) = e.note("banco vai ser postgres #notas");
    let o = e.run(&["purge", &id, "--yes"]);
    assert_eq!(o.code, 0, "{}", o.stderr);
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
        o.stdout.contains("tarefa · Revisar a migração e a ação"),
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
    // Enquanto espera, o item pendente não aparece.
    assert!(
        !e.run(&["show", "notas"])
            .stdout
            .contains("Remarcar a apresentação")
    );
    e.model_says(COMPLETED);
    let a = e.run(&["answer", &q, "Migração do banco"]);
    assert_eq!(a.code, 0, "{}", a.stderr);
    let show = e.run(&["show", "notas"]).stdout;
    assert!(
        show.contains("Remarcar a apresentação da migração do banco"),
        "{show}"
    );
    assert!(show.contains("A reunião mudou de dia"), "{show}");
    // Respondida: não dá para responder duas vezes.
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
    let show = e.run(&["show", "Notas sem projeto"]).stdout;
    assert!(show.contains("Ação em lote"), "{show}");
}

#[test]
fn ambiguous_and_unknown_prefixes_are_errors() {
    let e = Env::new();
    e.model_says(POSTGRES);
    e.note("um #notas");
    e.model_says(SQLITE);
    e.note("dois #notas");
    let amb = e.run(&["undo", "0"]);
    assert_ne!(amb.code, 0);
    assert!(amb.stderr.contains("Mais de uma"), "{}", amb.stderr);
    let none = e.run(&["undo", "zzzz"]);
    assert_ne!(none.code, 0);
    assert!(none.stderr.contains("Não encontrei"), "{}", none.stderr);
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
    for s in [&dup.stderr, &unknown.stderr] {
        assert!(!s.contains("Err(") && !s.contains("Store("), "{s}");
    }
}

#[test]
fn providers_lists_all_three_and_refuses_unsupported_ones() {
    let e = Env::new();
    let p = e.run_without_model(&["providers"]);
    assert_eq!(p.code, 0, "{}", p.stderr);
    for name in ["claude", "opencode", "cursor"] {
        assert!(p.stdout.contains(name), "{}", p.stdout);
    }
    assert!(p.stdout.contains("desligar ferramentas"), "{}", p.stdout);
    let c = e.run(&["config", "provider", "opencode"]);
    assert_ne!(c.code, 0);
    assert!(c.stderr.contains("desligar ferramentas"), "{}", c.stderr);
    assert_eq!(e.run(&["config", "provider", "claude"]).code, 0);
    assert_ne!(e.run(&["config", "model", "gpt"]).code, 0);
    assert_eq!(e.run(&["config", "model", "sonnet"]).code, 0);
    assert_eq!(
        e.run(&["config", "prompt", "Organize com cuidado."]).code,
        0
    );
}
