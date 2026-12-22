//! Sample notes, written by the core use cases over the `MemStore` with a fake model: the `--snap`
//! scenes and the screen tests read the same data. Nothing here touches disk.

use chrono::{DateTime, FixedOffset};
use ibid_core::ids::{DeviceId, MessageId};
use ibid_core::ports::{Clock, Structurer, StructurerError};
use ibid_core::testing::{FakeStructurer, FixedClock, MemStore};
use ibid_core::usecases::{capture, create_project, structure_next, undo_message};
use pollster::block_on;

use crate::load::{PAGE, load_chat};
use crate::state::Chat;

/// The time zone of the sample notes: Brasília, 3 h west.
const TZ_SECS: i32 = -3 * 3600;

/// An in-memory database with a clock that only moves forward.
pub struct Notes {
    store: std::sync::Arc<MemStore>,
    clock: FixedClock,
}

/// An item of the fake model's answer.
pub struct Item<'a> {
    pub kind: &'a str,
    pub text: &'a str,
    pub projects: &'a [&'a str],
    pub people: &'a [&'a str],
    pub due: Option<&'a str>,
    /// Waits for the answer to the question.
    pub pending: bool,
    /// The issues and PRs the item cites (`dono/repo#12`, `pr:dono/repo#3` for a PR).
    pub cites: &'a [&'a str],
}

pub const fn item<'a>(kind: &'a str, text: &'a str, projects: &'a [&'a str]) -> Item<'a> {
    Item {
        kind,
        text,
        projects,
        people: &[],
        due: None,
        pending: false,
        cites: &[],
    }
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The model's answer as JSON: items, relations (`(kind, item index, "k1")`) and question.
pub fn reply(
    items: &[Item],
    relations: &[(&str, usize, &str)],
    question: Option<(&str, &[&str])>,
) -> String {
    let claims: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let entities: Vec<String> = it
                .projects
                .iter()
                .map(|p| format!(r#"{{"kind":"project","name":{}}}"#, quoted(p)))
                .chain(
                    it.people
                        .iter()
                        .map(|p| format!(r#"{{"kind":"person","name":{}}}"#, quoted(p))),
                )
                .chain(it.cites.iter().map(|c| match c.strip_prefix("pr:") {
                    Some(pr) => format!(r#"{{"kind":"pull_request","name":{}}}"#, quoted(pr)),
                    None => format!(r#"{{"kind":"issue","name":{}}}"#, quoted(c)),
                }))
                .collect();
            format!(
                r#"{{"label":"c{}","kind":"{}","text":{},"entities":[{}],"due":{},"needs_answer":{}}}"#,
                i + 1,
                it.kind,
                quoted(it.text),
                entities.join(","),
                it.due.map_or("null".into(), quoted),
                it.pending
            )
        })
        .collect();
    let relations: Vec<String> = relations
        .iter()
        .map(|(kind, from, to)| {
            format!(r#"{{"kind":"{kind}","from":"c{}","to":"{to}"}}"#, from + 1)
        })
        .collect();
    let question = question.map_or("null".into(), |(text, options)| {
        let options: Vec<String> = options.iter().map(|o| quoted(o)).collect();
        format!(
            r#"{{"text":{},"options":[{}]}}"#,
            quoted(text),
            options.join(",")
        )
    });
    format!(
        r#"{{"claims":[{}],"relations":[{}],"question":{question}}}"#,
        claims.join(","),
        relations.join(",")
    )
}

/// The fake model with the name of a real one, so the card footer reads as on the board.
struct AsClaude(FakeStructurer);

impl Structurer for AsClaude {
    async fn complete(&self, prompt: &str, images: &[Vec<u8>]) -> Result<String, StructurerError> {
        self.0.complete(prompt, images).await
    }
    fn identity(&self) -> (String, String) {
        ("claude".into(), "sonnet".into())
    }
    fn accepts_images(&self) -> bool {
        false
    }
}

impl Notes {
    /// An empty database on 20/11/2026.
    pub fn new() -> Self {
        let clock = FixedClock::at("2026-11-20T12:00:00Z").with_offset(TZ_SECS);
        Self {
            store: std::sync::Arc::new(MemStore::new(DeviceId::new(clock.now()))),
            clock,
        }
    }

    pub fn store(&self) -> &MemStore {
        &self.store
    }

    pub fn clock(&self) -> &FixedClock {
        &self.clock
    }

    /// The same database, for a test worker.
    pub fn shared(&self) -> std::sync::Arc<MemStore> {
        self.store.clone()
    }

    pub fn project(&self, name: &str) {
        block_on(create_project(&*self.store, &self.clock, name)).expect("sample project");
    }

    /// Moves the clock to `rfc3339` (never backwards).
    pub fn at(&self, rfc3339: &str) {
        let to = DateTime::parse_from_rfc3339(rfc3339)
            .expect("sample date")
            .to_utc();
        let secs = (to - self.clock.now()).num_seconds();
        assert!(secs >= 0, "the notes clock only moves forward");
        self.clock.advance(secs);
    }

    /// Saves the note one second after the previous one and, with `reply`, organizes it with that
    /// answer.
    pub fn note(&self, text: &str, reply: Option<Result<String, StructurerError>>) -> MessageId {
        self.note_with(text, vec![], reply)
    }

    /// `note` with images, pairs of (mime, bytes).
    pub fn note_with(
        &self,
        text: &str,
        images: Vec<(String, Vec<u8>)>,
        reply: Option<Result<String, StructurerError>>,
    ) -> MessageId {
        self.clock.advance(1);
        let id = block_on(capture(&*self.store, &self.clock, text, images)).expect("sample note");
        if let Some(r) = reply {
            let model = AsClaude(FakeStructurer::replying(vec![
                r.as_deref().map_err(Clone::clone),
            ]));
            block_on(structure_next(&*self.store, &model, &self.clock)).expect("organize sample");
        }
        id
    }

    pub fn undo(&self, id: MessageId) {
        self.clock.advance(1);
        block_on(undo_message(&*self.store, &self.clock, id)).expect("undo sample");
    }

    /// The chat as the window loads it, with the clock and the time zone of the notes.
    pub fn chat(&self) -> Chat {
        let mut chat = load_chat(&*self.store, &self.clock, PAGE).expect("load sample");
        chat.shell.tz = FixedOffset::east_opt(TZ_SECS).expect("time zone");
        // The scroll bar's days in the sample's zone, not the machine's.
        chat.stream.days = block_on(ibid_core::ports::Store::notes_per_day(
            &*self.store,
            chat.shell.tz,
        ))
        .expect("sample days");
        chat.shell.provider = Some("claude".into());
        chat
    }
}

impl Default for Notes {
    fn default() -> Self {
        Self::new()
    }
}

/// An error screenshot of `w`×`h` as PNG: the top bar dark, lines of gray text and a red one, like
/// the "print do erro do deploy" of board 05.
pub fn print_png(w: u32, h: u32) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let line = (y % 24) / 6 == 2 && x > 24 && x < w.saturating_sub(24 + y * 7 % 90);
            let px: [u8; 4] = if y < h / 8 {
                [40, 44, 52, 255]
            } else if line && (y / 24) == 4 {
                [192, 57, 47, 255]
            } else if line {
                [150, 155, 160, 255]
            } else {
                [246, 246, 244, 255]
            };
            rgba.extend_from_slice(&px);
        }
    }
    rune::image::encode_png_rgba8(w, h, &rgba).expect("sample png")
}

pub const SITE: &str = "site-institucional-da-cooperativa-2027";
/// The site's repository, linked to project `SITE` in the GitHub scenes.
pub const REPO: &str = "cooperativa-sul/site-institucional-da-cooperativa-2027";
pub const MARIA: &str = "Maria Fernanda de Albuquerque Santos";

/// The minutes with 12 items, from 02/12.
pub fn meeting(n: &Notes) -> MessageId {
    let maria = &[MARIA][..];
    let joao = &[MARIA, "João"][..];
    let site = &[SITE][..];
    let items = [
        item("decision", "Lançamento do site passa para março", site),
        Item {
            people: maria,
            due: Some("2027-01-15"),
            ..item(
                "task",
                "Fechar o texto da página de adesão com o jurídico",
                site,
            )
        },
        item(
            "question",
            "O formulário antigo continua no ar durante a troca?",
            site,
        ),
        item(
            "decision",
            "Hospedagem fica na mesma cooperativa de TI",
            site,
        ),
        Item {
            people: joao,
            due: Some("2027-01-08"),
            ..item(
                "task",
                "Migrar as notícias antigas para o novo modelo",
                site,
            )
        },
        item("fact", "O domínio atual vence em fevereiro", site),
        Item {
            people: maria,
            ..item("task", "Pedir ao conselho a aprovação das cores", site)
        },
        item(
            "idea",
            "Uma página só para as assembleias, com as atas em PDF",
            site,
        ),
        item("question", "Quem cuida das fotos dos associados?", site),
        Item {
            due: Some("2027-02-01"),
            ..item("task", "Testar o formulário de adesão no celular", site)
        },
        item("decision", "Sem carrossel na página inicial", site),
        Item {
            people: maria,
            ..item("task", "Revisar a acessibilidade do menu", site)
        },
    ];
    n.note(
        &format!("ata da reunião de planejamento do trimestre #{SITE}\n- lançamento em março\n- página de adesão com o jurídico\n- formulário antigo: não é só desvincular"),
        Some(Ok(reply(&items, &[], None))),
    )
}

/// The 412 lines of a pasted log.
pub fn long_log() -> String {
    let mut text = String::from("log do deploy que falhou #infra");
    for i in 1..412 {
        text.push_str(&format!(
            "\n    at migração passo {i}: conexão recusada pelo healthcheck"
        ));
    }
    text
}

/// Board 01: old messages, a failure, a question, the newest one organized with the card open and
/// one waiting. Plus what the board does not show: a replaced decision, a concluded task, an undone
/// idea, a note with no project, the 12-item minutes and a 412-line log.
/// Board `chat/13`: three months of notes, from late November 2026 to today, 28 February 2027,
/// two a day and 144 on 8 January; the newest ones organized as on the board.
pub fn history() -> Notes {
    let n = Notes::new();
    for p in ["projeto-000", "projeto-047", "projeto-049"] {
        n.project(p);
    }
    let things = [
        "certificado",
        "reunião",
        "plantão",
        "integração",
        "migração",
    ];
    let mut number = 9000;
    let mut day = chrono::NaiveDate::from_ymd_opt(2026, 11, 21).expect("day");
    let today = chrono::NaiveDate::from_ymd_opt(2027, 2, 28).expect("today");
    while day < today {
        let many = if day == chrono::NaiveDate::from_ymd_opt(2027, 1, 8).expect("day") {
            144
        } else {
            2
        };
        for i in 0..many {
            n.at(&format!("{day}T{:02}:{:02}:00Z", 12 + i / 60, i % 60));
            number += 1;
            let thing = things[number % things.len()];
            n.note(
                &format!("sobre o {thing} número {number}: não é só isso"),
                Some(Ok(reply(
                    &[item("fact", &format!("Nota sobre o {thing} {number}"), &[])],
                    &[],
                    None,
                ))),
            );
        }
        day = day.succ_opt().expect("day");
    }
    for (i, (thing, project)) in [
        ("certificado", "projeto-000"),
        ("reunião", "projeto-047"),
        ("plantão", "projeto-000"),
        ("integração", "projeto-049"),
    ]
    .into_iter()
    .enumerate()
    {
        n.at(&format!("{today}T05:{}0:00Z", 2 + i));
        number += 1;
        n.note(
            &format!("sobre o {thing} número {number}: o prazo mudou #{project}"),
            Some(Ok(reply(
                &[
                    item("fact", &format!("O prazo do {thing} mudou"), &[project]),
                    item("task", &format!("Rever o {thing} {number}"), &[project]),
                ],
                &[],
                None,
            ))),
        );
    }
    n
}

pub fn board_01() -> Notes {
    let n = Notes::new();
    for p in ["notas", "api", SITE, "infra"] {
        n.project(p);
    }
    let ok = |items: &[Item], rel: &[(&str, usize, &str)]| Some(Ok(reply(items, rel, None)));

    n.at("2026-12-01T13:15:00Z");
    n.note(
        "#notas e #api: autenticação via gh CLI nos dois",
        ok(
            &[item(
                "decision",
                "Autenticação via gh CLI",
                &["notas", "api"],
            )],
            &[],
        ),
    );
    n.at("2026-12-02T12:30:00Z");
    n.note(
        "banco vai ser postgres #notas",
        ok(&[item("decision", "Banco: Postgres", &["notas"])], &[]),
    );
    n.at("2026-12-02T14:00:00Z");
    n.note(
        "#api o login quebra quando o token do gh expira no meio da sessão",
        ok(
            &[item(
                "task",
                "Corrigir o login quando o token do gh expira",
                &["api"],
            )],
            &[],
        ),
    );
    n.at("2026-12-02T19:20:00Z");
    meeting(&n);

    n.at("2026-12-17T21:05:00Z");
    let idea = n.note(
        "ideia: tema escuro seguindo o sistema #notas",
        ok(
            &[item("idea", "Tema escuro seguindo o sistema", &["notas"])],
            &[],
        ),
    );
    n.undo(idea);
    n.at("2026-12-17T21:40:00Z");
    n.note(
        "lembrar de renovar o domínio",
        ok(&[item("task", "Renovar o domínio", &[])], &[]),
    );
    n.at("2026-12-17T22:10:00Z");
    n.note(
        &long_log(),
        ok(
            &[item(
                "fact",
                "O deploy na Fly falha no healthcheck",
                &["infra"],
            )],
            &[],
        ),
    );

    n.at("2026-12-18T16:40:00Z");
    n.note(
        "o login voltou, pr 19 resolveu #api",
        ok(
            &[item("fact", "O login voltou a funcionar", &["api"])],
            &[("concludes", 0, "k1")],
        ),
    );
    n.at("2026-12-18T16:52:00Z");
    n.note(
        "print do erro do deploy na Fly, @Maria acha que é o healthcheck",
        Some(Err(StructurerError::Unavailable)),
    );
    n.at("2026-12-18T16:58:00Z");
    n.note(
        "no #api vamos trocar a auth pra oauth device flow",
        Some(Ok(reply(
            &[Item { pending: true, ..item("decision", "Autenticação via OAuth device flow", &["api"]) }],
            &[],
            Some((
                "A decisão antiga, \"Autenticação via gh CLI\", vale para notas e api. Em notas ela continua?",
                &["Muda só em api", "Muda nos dois"],
            )),
        ))),
    );
    n.at("2026-12-18T17:02:00Z");
    n.note(
        "mudamos pra sqlite, postgres era exagero. o @João revê a migração até sexta #notas",
        ok(
            &[
                item(
                    "decision",
                    "Banco: SQLite (Postgres era exagero)",
                    &["notas"],
                ),
                Item {
                    people: &["João"],
                    due: Some("2026-12-25"),
                    ..item("task", "Rever a migração para SQLite", &["notas"])
                },
            ],
            &[("supersedes", 0, "k1")],
        ),
    );
    n.at("2026-12-18T17:03:00Z");
    n.note("busca por texto pronta, falta só a semântica", None);
    n.at("2026-12-18T17:03:03Z");
    n
}

/// Board `pendencias/01`: tasks in every group by due date, one of two projects, one without a
/// project, more without a date than a group first shows, and a question that waits for an answer.
pub fn todo_01() -> Notes {
    let n = Notes::new();
    for p in ["notas", "api", SITE, "infra"] {
        n.project(p);
    }
    let task = |text: &str, due: Option<&str>, projects: &[&str], people: &[&str]| {
        let it = Item {
            due,
            people,
            ..item("task", text, projects)
        };
        n.note(text, Some(Ok(reply(&[it], &[], None))));
    };
    n.at("2026-12-07T13:00:00Z");
    task(
        "Cobrar da Locaweb o orçamento da hospedagem nova",
        Some("2026-12-10"),
        &[SITE],
        &[],
    );
    task(
        "Revisar a política de senhas",
        Some("2026-12-17"),
        &["infra"],
        &["Rafael"],
    );
    let maria = &["Maria Fernanda de Albuquerque Santos"][..];
    task(
        "Subir a correção do healthcheck na Fly",
        Some("2026-12-18"),
        &["api"],
        maria,
    );
    n.at("2026-12-14T13:00:00Z");
    task(
        "Rever a migração para SQLite",
        Some("2026-12-25"),
        &["notas", "api"],
        &["João"],
    );
    let photos = "Mandar as fotos da assembleia com as autorizações de imagem assinadas por todos os cooperados que aparecem nelas";
    task(photos, Some("2026-12-25"), &[SITE], &["Maria Fernanda"]);
    let domain =
        "Renovar o domínio coopsul.com.br no registro.br (o boleto vai para o email antigo)";
    task(domain, Some("2027-01-10"), &[SITE], &[]);
    task("Fechar o contrato de suporte", Some("2027-01-15"), &[], &[]);
    for text in [
        "Tirar o WordPress antigo do ar",
        "Escrever a ação de cobrança do plano anual",
        "Conferir a acentuação dos relatórios",
        "Pedir as fotos que faltam",
        "Medir a busca com 20 mil notas",
        "Trocar o ícone da bandeja",
    ] {
        task(text, None, &["notas"], &[]);
    }
    n.at("2026-12-18T13:00:00Z");
    let asks = Item {
        pending: true,
        ..item(
            "question",
            "Qual prazo vale para o parecer do jurídico?",
            &[SITE],
        )
    };
    let question = Some(("O prazo de 15/01 deixa de valer?", &["Sim", "Não"][..]));
    n.note(
        "qual prazo vale pro parecer do jurídico?",
        Some(Ok(reply(&[asks], &[], question))),
    );
    n.at("2026-12-18T16:20:00Z");
    n
}

/// Board 09: the project list over a result. The newest note became two tasks in "Notas sem
/// projeto"; before it, a decision in api and another in notas and api.
pub fn board_09() -> Notes {
    let n = Notes::new();
    for p in [
        "notas",
        "api",
        SITE,
        "infra",
        "notas-fiscais-importador-legado",
        "site-antigo-wordpress",
    ] {
        n.project(p);
    }
    let ok = |items: &[Item]| Some(Ok(reply(items, &[], None)));
    n.at("2026-12-01T13:15:00Z");
    n.note(
        "#notas e #api: autenticação via gh CLI nos dois",
        ok(&[item(
            "decision",
            "Autenticação via gh CLI",
            &["notas", "api"],
        )]),
    );
    n.at("2026-12-18T16:58:00Z");
    n.note(
        "no #api vamos trocar a auth pra oauth device flow",
        ok(&[item(
            "decision",
            "Autenticação por OAuth device flow, no lugar do gh CLI",
            &["api"],
        )]),
    );
    n.at("2026-12-19T17:10:00Z");
    n.note(
        "lembrar de renovar o domínio da cooperativa antes de 10/01 (registro.br manda boleto pro email antigo) e pedir orçamento de hospedagem pro @Rafael",
        ok(&[
            Item {
                due: Some("2027-01-10"),
                ..item("task", "Renovar o domínio da cooperativa no registro.br", &[])
            },
            Item {
                people: &["Rafael"],
                ..item("task", "Pedir orçamento de hospedagem", &[])
            },
        ]),
    );
    n.at("2026-12-19T17:10:06Z");
    n
}

/// Part of the states sheet (board 07): a cut-off 412-line log, the 12-item minutes and, at the
/// end, a decision replaced by the newest one.
pub fn sheet_07() -> Notes {
    let n = Notes::new();
    for p in ["notas", "infra", SITE] {
        n.project(p);
    }
    let ok = |items: &[Item], rel: &[(&str, usize, &str)]| Some(Ok(reply(items, rel, None)));
    n.at("2026-12-17T22:10:00Z");
    n.note(
        &long_log(),
        ok(
            &[item(
                "fact",
                "O deploy na Fly falha no healthcheck",
                &["infra"],
            )],
            &[],
        ),
    );
    n.at("2026-12-18T13:40:00Z");
    meeting(&n);
    // The replaced one and the new one at the end, visible in the `estados` scene.
    n.at("2026-12-18T14:20:00Z");
    n.note(
        "banco vai ser postgres #notas",
        ok(&[item("decision", "Banco: Postgres", &["notas"])], &[]),
    );
    n.at("2026-12-18T15:30:00Z");
    n.note(
        "mudamos pra sqlite, postgres era exagero #notas",
        ok(
            &[item(
                "decision",
                "Banco: SQLite (Postgres era exagero)",
                &["notas"],
            )],
            &[("supersedes", 0, "k1")],
        ),
    );
    n.at("2026-12-18T15:31:00Z");
    n
}

/// An open item of the GitHub cache.
pub fn host_item(
    at: &str,
    kind: ibid_core::host::HostItemKind,
    title: &str,
) -> ibid_core::host::HostItem {
    ibid_core::host::HostItem {
        at: at.parse().expect("sample item"),
        kind,
        title: title.into(),
        state: ibid_core::host::HostState::Open,
        url: String::new(),
        updated_at: DateTime::parse_from_rfc3339("2026-12-18T13:00:00Z")
            .expect("sample date")
            .to_utc(),
        closed_at: None,
    }
}

/// What the `#` and `@` list offers in the scenes and in the tests without a database: 40 projects
/// (the list scrolls), issues and PRs of `acme/site` and people with long names.
pub fn mentions() -> ibid_core::mentions::MentionSource {
    use ibid_core::host::HostItemKind::{Issue, PullRequest};
    let mut projects = vec![
        ("notas".to_owned(), 3, true),
        ("notas-fiscais-importador-legado".to_owned(), 0, false),
        ("api".to_owned(), 1, true),
        (SITE.to_owned(), 7, false),
        ("água viva".to_owned(), 2, false),
    ];
    projects.extend((1..=35).map(|i| (format!("migração-{i:02}"), i % 3, i % 2 == 0)));
    ibid_core::mentions::MentionSource {
        projects,
        items: vec![
            host_item(
                "acme/site#14",
                Issue,
                "Login quebra quando o token do gh expira no meio da sessão",
            ),
            host_item("acme/site#22", Issue, "Busca não acha palavra com acento"),
            host_item("acme/site#19", PullRequest, "Troca auth para device flow"),
        ],
        people: vec!["João".into(), "João Pedro".into(), MARIA.into()],
        linked: vec![("acme/site".parse().expect("repository"), "notas".into())],
    }
}

/// Board 01: authentication via gh CLI in `notas` and `api`, and the note about the switch in `api`
/// with the open question. Returns the notes and the question's message.
pub fn asking() -> (Notes, MessageId) {
    let n = Notes::new();
    for p in ["notas", "api"] {
        n.project(p);
    }
    n.at("2026-12-18T16:30:00Z");
    n.note(
        "#notas e #api: autenticação via gh CLI nos dois",
        Some(Ok(reply(
            &[item(
                "decision",
                "Autenticação via gh CLI",
                &["notas", "api"],
            )],
            &[],
            None,
        ))),
    );
    n.at("2026-12-18T16:58:00Z");
    let id = n.note(
        "no #api vamos trocar a auth pra oauth device flow",
        Some(Ok(reply(
            &[Item {
                pending: true,
                ..item("decision", "Autenticação via OAuth device flow", &["api"])
            }],
            &[],
            Some((
                "A decisão antiga, \"Autenticação via gh CLI\", vale para notas e api. Em notas ela continua?",
                &["Muda só em api", "Muda nos dois"],
            )),
        ))),
    );
    n.at("2026-12-18T17:06:00Z");
    (n, id)
}

/// Board 07, "Você desfez": "Banco: Postgres" from 02/12 and, on 18/12, the note that replaces it
/// with SQLite and asks João for the migration (with the screenshot attached, if `image`). Returns
/// the notes, the old message and the new one.
pub fn replaced(image: bool) -> (Notes, MessageId, MessageId) {
    let n = Notes::new();
    n.project("notas");
    n.at("2026-12-02T12:30:00Z");
    let old = n.note(
        "banco vai ser postgres #notas",
        Some(Ok(reply(
            &[item("decision", "Banco: Postgres", &["notas"])],
            &[],
            None,
        ))),
    );
    n.at("2026-12-18T17:02:00Z");
    let images = if image {
        vec![("image/png".to_owned(), print_png(64, 40))]
    } else {
        vec![]
    };
    let new = n.note_with(
        "mudamos pra sqlite, postgres era exagero. o @João revê a migração até sexta #notas",
        images,
        Some(Ok(reply(
            &[
                item(
                    "decision",
                    "Banco: SQLite (Postgres era exagero)",
                    &["notas"],
                ),
                Item {
                    people: &["João"],
                    due: Some("2026-12-25"),
                    ..item("task", "Rever a migração para SQLite", &["notas"])
                },
            ],
            &[("supersedes", 0, "k1")],
            None,
        ))),
    );
    n.at("2026-12-18T17:06:00Z");
    (n, old, new)
}

/// Board 07, "Você tentou desfazer e não deu": João's task and, afterwards, the note that concludes
/// it. Returns the notes, the task's message and the one that concluded it.
pub fn concluded() -> (Notes, MessageId, MessageId) {
    let n = Notes::new();
    n.project("notas");
    n.at("2026-12-18T16:40:00Z");
    let task = n.note(
        "o @João revê a migração até sexta #notas",
        Some(Ok(reply(
            &[Item {
                people: &["João"],
                ..item("task", "Rever a migração para SQLite", &["notas"])
            }],
            &[],
            None,
        ))),
    );
    n.at("2026-12-18T17:00:00Z");
    let done = n.note(
        "migração revista #notas",
        Some(Ok(reply(
            &[item("fact", "A migração foi revista", &["notas"])],
            &[("concludes", 0, "k1")],
            None,
        ))),
    );
    n.at("2026-12-18T17:06:00Z");
    (n, task, done)
}

/// Board 04: a decision organized earlier and two notes left without a model answer after the
/// network dropped at 14:20 (Brasília). The chat already says "sem rede desde 14h20". The read of
/// the site repository that failed, for `why`; `last`: the previous read.
pub fn failed_read(
    why: ibid_core::ports::HostError,
    last: Option<DateTime<chrono::Utc>>,
) -> crate::health::HostHealth {
    crate::health::HostHealth::Failed {
        failed: vec![(REPO.parse().expect("sample repository"), why)],
        of: 1,
        last,
    }
}

/// The GitHub read with the first `n` of three renamed repositories
/// (`cooperativa-sul/site-institucional-um`, `-dois`, `-tres`), each linked to `notas`; and the
/// links, for `MentionSource::linked`.
pub fn renamed(
    n: usize,
) -> (
    crate::health::HostHealth,
    Vec<(ibid_core::host::RepoRef, String)>,
) {
    let repos: Vec<ibid_core::host::RepoRef> = ["um", "dois", "tres"][..n]
        .iter()
        .map(|r| {
            format!("cooperativa-sul/site-institucional-{r}")
                .parse()
                .expect("sample repository")
        })
        .collect();
    let failed = repos
        .iter()
        .map(|r| {
            let now = format!("{r}-novo");
            (r.clone(), ibid_core::ports::HostError::Renamed { now })
        })
        .collect();
    let host = crate::health::HostHealth::Failed {
        failed,
        of: n,
        last: None,
    };
    (
        host,
        repos.into_iter().map(|r| (r, "notas".into())).collect(),
    )
}

pub fn offline() -> Chat {
    let n = Notes::new();
    for p in ["notas", "api"] {
        n.project(p);
    }
    n.at("2026-12-18T17:02:00Z");
    n.note(
        "mudamos pra sqlite, postgres era exagero #notas",
        Some(Ok(reply(
            &[item(
                "decision",
                "Banco: SQLite (Postgres era exagero)",
                &["notas"],
            )],
            &[],
            None,
        ))),
    );
    n.at("2026-12-18T17:31:00Z");
    n.note(
        "cliente pediu export em csv, ver se cabe no #api antes do release",
        Some(Err(StructurerError::Unavailable)),
    );
    n.at("2026-12-18T17:33:00Z");
    n.note(
        "o healthcheck da Fly tava com timeout de 2s, subi pra 10",
        Some(Err(StructurerError::Unavailable)),
    );
    let mut chat = n.chat();
    chat.shell.health = crate::health::ProviderHealth::Offline {
        since: DateTime::parse_from_rfc3339("2026-12-18T17:20:00Z")
            .expect("sample date")
            .to_utc(),
    };
    chat.shell.wall = n.clock.now();
    chat
}

/// Board 07: two notes cite issue 14 of the site, which closed after them; the GitHub read already
/// counted. Returns the chat and the two messages.
pub fn closed_issue() -> (Chat, [MessageId; 2]) {
    use ibid_core::host::{HostItemKind, HostState};
    let n = Notes::new();
    n.project(SITE);
    let at = format!("{REPO}#14");
    let task = |text: &str| {
        format!(
            r#"{{"claims":[{{"label":"c1","kind":"task","text":{},"entities":[{{"kind":"project","name":{}}}],"due":null,"needs_answer":false}}],"relations":[],"question":null}}"#,
            quoted(text),
            quoted(SITE)
        )
    };
    n.at("2026-12-17T13:10:00Z");
    let a = n.note(
        &format!("o formulário de adesão não envia no celular, ver {at} #{SITE}"),
        Some(Ok(task(
            "Corrigir o envio do formulário de adesão no celular",
        ))),
    );
    n.at("2026-12-18T12:40:00Z");
    let b = n.note(
        &format!("a Maria vai testar o formulário no iPhone depois do {at} #{SITE}"),
        Some(Ok(task("Testar o formulário de adesão no iPhone"))),
    );
    let mut issue = host_item(
        &at,
        HostItemKind::Issue,
        "Formulário de adesão não envia no celular",
    );
    issue.state = HostState::Closed;
    issue.closed_at = Some(n.clock.now());
    let mut chat = n.chat();
    chat.shell.stale = vec![(issue, vec![a, b])];
    chat.shell.wall = n.clock.now();
    (chat, [a, b])
}

/// Board `projeto/03`: the four projects of board 01, api and the site linked to their
/// repositories, in the board's colours: notas violet, api teal, the site amber, infra the default.
pub fn colored() -> Notes {
    use ibid_core::model::ProjectColor;
    let n = board_01();
    link(&n, &[("api", "cooperativa-sul/api"), (SITE, REPO)]);
    for (name, c) in [
        ("notas", ProjectColor::Violet),
        ("api", ProjectColor::Teal),
        (SITE, ProjectColor::Amber),
    ] {
        block_on(ibid_core::usecases::set_project_color(
            &*n.store,
            &n.clock,
            project_id(&n, name),
            c,
        ))
        .expect("the sample colour");
    }
    n
}

/// The project of `projeto/01`, third screen: created just now from a repository, with no item.
pub const PORTAL: &str = "portal-transparencia-coopsul";
/// The project of `projeto/01`, fourth screen: created by hand on 02/12.
pub const RELATORIOS: &str = "relatórios trimestrais da diretoria e conselho fiscal";

/// Links each `(project, repository)` pair, so the sidebar draws those projects with the repository
/// icon.
pub fn link(n: &Notes, pairs: &[(&str, &str)]) {
    for (name, repo) in pairs {
        let repo: ibid_core::host::RepoRef = repo.parse().expect("sample repository");
        block_on(ibid_core::usecases::link_repo(
            &*n.store,
            &n.clock,
            project_id(n, name),
            &repo,
        ))
        .expect("link the sample repository");
    }
}

/// The repositories the GitHub scenes read (the four of `settings_data`), linked to the projects
/// of board 01: the site has two, api the portal, infra the council reports; notas none.
pub const LINKED: [(&str, &str); 4] = [
    (SITE, REPO),
    (SITE, TOKENS),
    ("api", "cooperativa-sul/portal-transparencia-coopsul"),
    ("infra", "cooperativa-sul/relatorios-conselho"),
];

/// The project `name` (created just now) and its id.
pub fn project_id(n: &Notes, name: &str) -> ibid_core::ids::EntityId {
    use ibid_core::model::EntityKind;
    use ibid_core::ports::Store;
    block_on(n.store().entity_by_name(EntityKind::Project, name))
        .expect("read the sample project")
        .expect("the sample project exists")
        .id
}

/// The project `PORTAL` created on 18/12 and linked to its repository, with no item.
pub fn portal() -> (Notes, ibid_core::ids::EntityId) {
    let n = Notes::new();
    n.at("2026-12-18T17:19:00Z");
    n.project(PORTAL);
    let id = project_id(&n, PORTAL);
    let repo: ibid_core::host::RepoRef = format!("cooperativa-sul/{PORTAL}")
        .parse()
        .expect("sample repository");
    block_on(ibid_core::usecases::link_repo(
        &*n.store, &n.clock, id, &repo,
    ))
    .expect("link the sample repository");
    n.at("2026-12-18T17:20:00Z");
    (n, id)
}

/// The project `RELATORIOS`, created by hand on 02/12, with no item; today is 18/12.
pub fn by_hand() -> (Notes, ibid_core::ids::EntityId) {
    let n = Notes::new();
    n.at("2026-12-02T13:00:00Z");
    n.project(RELATORIOS);
    n.at("2026-12-18T17:20:00Z");
    let id = project_id(&n, RELATORIOS);
    (n, id)
}

/// The first page of project `id` as the worker reads it, on the notes' clock.
pub fn page(n: &Notes, id: ibid_core::ids::EntityId) -> ibid_core::project_page::ProjectPage {
    page_with(n, id, &Default::default())
}

/// The page of project `id` with the rows `want` shows.
pub fn page_with(
    n: &Notes,
    id: ibid_core::ids::EntityId,
    want: &ibid_core::project_page::PageWant,
) -> ibid_core::project_page::ProjectPage {
    block_on(ibid_core::usecases::project_page(
        &*n.store,
        id,
        n.clock.now(),
        want,
    ))
    .expect("read the sample page")
    .expect("the sample page exists")
}

/// Every row of every list by kind, what no longer holds included: to find any item of a page.
pub fn every_row() -> ibid_core::project_page::PageWant {
    use ibid_core::project_page::{PageGroup, PageWant};
    let kinds: Vec<ibid_core::model::ClaimKind> = PageGroup::ALL
        .iter()
        .filter_map(|g| match g {
            PageGroup::Kind(k) => Some(*k),
            PageGroup::Host => None,
        })
        .collect();
    PageWant {
        more: kinds.iter().map(|k| (*k, 10_000)).collect(),
        past_open: kinds.iter().copied().collect(),
        past_more: kinds.iter().map(|k| (*k, 10_000)).collect(),
        closed_open: true,
        ..Default::default()
    }
}

/// The page of `id` on `p`, read now, and read again at once from these notes each time the page
/// asks (scenes and tests have no worker that reads).
#[cfg(any(test, feature = "scenes"))]
pub fn attach(
    p: &mut crate::screens::project::ProjectScreen,
    n: &Notes,
    id: ibid_core::ids::EntityId,
) {
    let (store, now) = (n.store.clone(), n.clock.now());
    p.source = Some(std::sync::Arc::new(move |want| {
        block_on(ibid_core::usecases::project_page(&*store, id, now, want))
            .ok()
            .flatten()
    }));
    p.page = Some(page_with(n, id, &p.want()));
    p.answered = true;
}

/// The model programs, as the search counts them on a machine without Antigravity (board `ajustes/01`).
pub fn programs(claude: bool) -> Vec<ibid_providers::Installed> {
    use ibid_providers::{Installed, ProviderKind};
    vec![
        Installed {
            kind: ProviderKind::Claude,
            found: claude,
            version: claude.then(|| "2.1.4 (Claude Code)".into()),
            models: vec![],
        },
        Installed {
            kind: ProviderKind::OpenCode,
            found: claude,
            version: claude.then(|| "opencode v2.5.1".into()),
            models: vec!["auto".into(), "opencode/big-pickle".into()],
        },
        Installed {
            kind: ProviderKind::Cursor,
            found: claude,
            version: claude.then(|| "2026.12.15".into()),
            // More than the menu draws at once, as the real one.
            models: std::iter::once("auto".to_owned())
                .chain((1..=120).map(|n| format!("gpt-5.{n}-codex-high-fast")))
                .collect(),
        },
        Installed {
            kind: ProviderKind::Antigravity,
            found: false,
            version: None,
            models: vec![],
        },
    ]
}

/// What the settings read (board `ajustes/01`): Claude Code with Sonnet, the ibid guidelines, four
/// repositories read 12 min ago (the last one at 13:08) and a 48 MB database.
pub fn settings_data(wall: DateTime<chrono::Utc>) -> crate::screens::settings::SettingsData {
    let at = |m: i64| Some(wall - chrono::Duration::minutes(m));
    let repo = |r: &str| r.parse().expect("sample repository");
    crate::screens::settings::SettingsData {
        provider: Some("claude".into()),
        model: Some("sonnet".into()),
        guidance: None,
        repos: vec![
            (repo(REPO), at(12)),
            (repo("cooperativa-sul/design-tokens-portal"), at(12)),
            (repo("cooperativa-sul/portal-transparencia-coopsul"), at(12)),
            (repo("cooperativa-sul/relatorios-conselho"), at(252)),
        ],
        db_bytes: Some(48 * 1024 * 1024),
    }
}

/// The notes file of the samples (it only appears written; nothing is opened).
pub const DB_PATH: &str = "/home/joao/.local/share/ibid/ibid.db";

/// The second repository of the site project in `projeto/01`.
pub const TOKENS: &str = "cooperativa-sul/design-tokens-portal";

/// A cache item of `repo#n` with its GitHub address.
fn cached(
    repo: &str,
    n: u64,
    kind: ibid_core::host::HostItemKind,
    title: &str,
) -> ibid_core::host::HostItem {
    let path = match kind {
        ibid_core::host::HostItemKind::Issue => "issues",
        ibid_core::host::HostItemKind::PullRequest => "pull",
    };
    ibid_core::host::HostItem {
        url: format!("https://github.com/{repo}/{path}/{n}"),
        ..host_item(&format!("{repo}#{n}"), kind, title)
    }
}

/// The open issues and PRs of `projeto/01`, and the two that closed this week (open when the notes
/// that cite them were written).
fn site_items() -> Vec<ibid_core::host::HostItem> {
    use ibid_core::host::HostItemKind::{Issue, PullRequest};
    vec![
        cached(
            REPO,
            41,
            Issue,
            "Formulário de adesão não aceita CPF com zero à esquerda",
        ),
        cached(
            REPO,
            44,
            Issue,
            "Contraste do rodapé reprovado no teste de acessibilidade",
        ),
        cached(
            REPO,
            29,
            Issue,
            "Migrar o formulário antigo sem perder inscrições em andamento",
        ),
        cached(
            REPO,
            38,
            Issue,
            "PDFs do conselho fiscal sem texto alternativo",
        ),
        cached(
            REPO,
            47,
            PullRequest,
            "Página de adesão com o texto novo do jurídico",
        ),
        cached(TOKENS, 12, PullRequest, "Tokens de cor com contraste AA"),
        cached(REPO, 43, PullRequest, "Remove o Google Analytics"),
        cached(REPO, 40, Issue, "Banner de cookies cobre o botão de enviar"),
    ]
}

/// Board `projeto/01`: the site project, created from two repositories, with 9 decisions (one
/// pending, three replaced), 14 open tasks (9 concluded, one undone), 5 questions, 7 facts (two
/// replaced), 2 ideas, 4 open issues and 2 PRs read 12 minutes ago, and one note left unorganized.
/// Today is 18/12, 13:20 in Brasília.  The notes that replace or conclude go without the marker,
/// with words that only the old item has: candidate `k1` is it (the newest one that shares some
/// word with the note).
pub fn project_01() -> (Notes, ibid_core::ids::EntityId) {
    use ibid_core::host::HostState;
    use ibid_core::ports::Repos;
    let n = Notes::new();
    n.at("2026-12-01T12:00:00Z");
    for p in ["notas", "api", "infra"] {
        n.project(p);
    }
    n.project(SITE);
    let id = project_id(&n, SITE);
    let repos: Vec<ibid_core::host::RepoRef> = [REPO, TOKENS]
        .iter()
        .map(|r| r.parse().expect("sample repository"))
        .collect();
    for repo in &repos {
        block_on(ibid_core::usecases::link_repo(
            &*n.store, &n.clock, id, repo,
        ))
        .expect("link the sample repository");
    }
    block_on(n.store.put_host_items(&site_items())).expect("sample issues");
    let s = &[SITE][..];
    let day = |d: u32| {
        let at = DateTime::parse_from_rfc3339(&format!("2026-12-{d:02}T13:00:00Z"))
            .expect("sample date")
            .to_utc();
        if at > n.clock.now() {
            n.at(&at.to_rfc3339());
        }
    };
    let tagged = |items: &[Item], text: &str| {
        n.note(
            &format!("{text} #{SITE}"),
            Some(Ok(reply(items, &[], None))),
        )
    };
    let one = |kind: &str, text: &str| tagged(&[item(kind, text, s)], text);
    let instead = |relation: &str, kind: &str, text: &str, said: &str| {
        n.note(
            said,
            Some(Ok(reply(
                &[item(kind, text, s)],
                &[(relation, 0, "k1")],
                None,
            ))),
        )
    };
    let task = |text: &'static str| item("task", text, s);
    let done: [&str; 8] = [
        "Levantar as páginas do site atual",
        "Pedir o orçamento da hospedagem nova",
        "Escolher a paleta de cores",
        "Marcar a reunião com o jurídico",
        "Exportar as inscrições do formulário atual",
        "Fazer o inventário das fotos da assembleia",
        "Revisar o texto da página inicial",
        "Testar o site atual no leitor de tela",
    ];
    day(2);
    one("decision", "Lançamento em fevereiro");
    day(3);
    one("decision", "Fonte do site é a Inter");
    one(
        "idea",
        "Uma página \"como se associar\" em linguagem simples, sem juridiquês",
    );
    day(4);
    one("decision", "Formulário antigo sai do ar na estreia");
    day(5);
    one(
        "decision",
        "Prazo do jurídico para revisar os textos é 15/01",
    );
    let first: Vec<Item> = done.iter().map(|t| task(t)).collect();
    tagged(&first, "tarefas da primeira semana");
    day(6);
    one("decision", "O domínio continua coopsul.com.br");
    one("task", "Trocar o certificado SSL do site");
    day(7);
    let undone = one("task", "Contratar um fotógrafo para a assembleia");
    day(8);
    one("decision", "A página de adesão pede só CPF e email");
    tagged(
        &[Item {
            people: &["Rafael"],
            cites: &["pr:cooperativa-sul/site-institucional-da-cooperativa-2027#43"],
            ..task("Remover o Google Analytics de todas as páginas")
        }],
        "o @Rafael tira o Google Analytics, ver PR #43",
    );
    day(9);
    instead(
        "supersedes",
        "decision",
        "Fonte do site passa a ser a Atkinson Hyperlegible",
        "fonte Atkinson",
    );
    one(
        "idea",
        "Publicar as atas das assembleias em texto, não só em PDF",
    );
    tagged(
        &[
            Item {
                due: Some("2027-01-10"),
                ..task(
                    "Renovar o domínio coopsul.com.br no registro.br (o boleto vai para o email antigo)",
                )
            },
            Item {
                due: Some("2027-01-15"),
                people: &["Maria Fernanda de Albuquerque Santos"],
                ..task("Mandar as fotos da assembleia com as autorizações assinadas")
            },
            Item {
                cites: &["cooperativa-sul/site-institucional-da-cooperativa-2027#44"],
                ..task("Corrigir o contraste do rodapé #44")
            },
            Item {
                people: &["João Pedro"],
                cites: &["cooperativa-sul/site-institucional-da-cooperativa-2027#41"],
                ..task("Aceitar CPF com zero à esquerda no formulário de adesão")
            },
        ],
        "pendências do site: contraste do rodapé e CPF com zero à esquerda",
    );
    day(10);
    one(
        "fact",
        "O registro.br manda o boleto para contato@coopsul.com.br, que ninguém lê",
    );
    one("fact", "O site atual recebe 1.200 visitas por mês");
    tagged(
        &[
            Item {
                cites: &["cooperativa-sul/site-institucional-da-cooperativa-2027#41"],
                ..task("Escrever o teste do CPF com zero à esquerda")
            },
            Item {
                cites: &["cooperativa-sul/site-institucional-da-cooperativa-2027#29"],
                ..task("Planejar a migração das inscrições em andamento")
            },
            Item {
                cites: &["pr:cooperativa-sul/site-institucional-da-cooperativa-2027#47"],
                ..task("Revisar o PR da página de adesão")
            },
            task("Pedir ao conselho fiscal os PDFs com texto"),
            task("Configurar o envio de email do formulário"),
            task("Escrever o aviso do formulário antigo"),
            task("Combinar com a diretoria a data de estreia"),
            task("Revisar o texto da página de adesão com a advogada"),
            task("Criar o redirecionamento das páginas antigas"),
        ],
        "mais tarefas do site: teste do CPF, inscrições em andamento, PR da página de adesão",
    );
    day(11);
    one("fact", "A Locaweb cobra R$ 89 por mês pela hospedagem");
    one(
        "fact",
        "A assembleia de dezembro aprovou o orçamento do site",
    );
    one(
        "decision",
        "Fotos da assembleia só entram com autorização assinada",
    );
    day(12);
    one("fact", "O formulário atual tem 214 inscrições em andamento");
    one("fact", "A Maria Fernanda cuida da página de adesão");
    one("decision", "O rodapé segue o contraste AA");
    day(13);
    instead(
        "supersedes",
        "fact",
        "A Locaweb passa a cobrar R$ 129 por mês pela hospedagem",
        "locaweb reajustou",
    );
    one("question", "Quem assina o termo de uso das fotos?");
    one("question", "O site precisa de versão em inglês?");
    day(14);
    one(
        "question",
        "Dá para migrar as inscrições sem tirar o formulário do ar?",
    );
    one(
        "question",
        "O conselho fiscal aprova os PDFs antes de publicar?",
    );
    instead(
        "concludes",
        "fact",
        "O certificado SSL do site foi trocado",
        "certificado SSL trocado",
    );
    instead(
        "supersedes",
        "fact",
        "O site atual recebe 1.500 visitas por mês",
        "visitas 1.500",
    );
    n.undo(undone);
    day(15);
    one(
        "question",
        "Quanto tempo o aviso do formulário antigo fica no topo?",
    );
    day(17);
    let before = page_with(&n, id, &every_row());
    let tasks = before
        .sections
        .iter()
        .find(|x| x.kind == ibid_core::model::ClaimKind::Task)
        .expect("the tasks section");
    let current = tasks
        .listed
        .iter()
        .filter(|l| l.standing == ibid_core::state::Standing::Current);
    for line in current {
        if done.contains(&line.claim.text.as_str()) {
            n.clock.advance(1);
            block_on(ibid_core::usecases::conclude_item(
                &*n.store,
                &n.clock,
                line.claim.id,
            ))
            .expect("conclude sample");
        }
    }
    // Today: two decisions replace the earlier ones, one waits for an answer, and one note failed.
    n.at("2026-12-18T12:10:00Z");
    instead(
        "supersedes",
        "decision",
        "Lançamento passa para março de 2027",
        "lançamento março",
    );
    n.at("2026-12-18T12:30:00Z");
    instead(
        "supersedes",
        "decision",
        "O formulário antigo continua no ar durante a troca, com um aviso no topo",
        "sai do ar só depois",
    );
    n.at("2026-12-18T15:40:00Z");
    n.note(
        "prazo do jurídico 22/01",
        Some(Ok(reply(
            &[Item {
                pending: true,
                ..item("decision", "Prazo do jurídico passa para 22/01", s)
            }],
            &[("supersedes", 0, "k1")],
            Some(("O prazo de 15/01 deixa de valer?", &["Sim", "Não"])),
        ))),
    );
    n.at("2026-12-18T15:55:00Z");
    n.note(
        &format!("orçamento da Locaweb chegou, 3x o atual #{SITE}"),
        Some(Err(StructurerError::Offline)),
    );
    // The 13:08 read: PR #43 went in yesterday and issue #40 closed the day before yesterday.
    let at = |d: &str| DateTime::parse_from_rfc3339(d).expect("date").to_utc();
    let mut items = site_items();
    for i in &mut items {
        let (state, closed) = match i.at.number {
            43 => (HostState::Merged, "2026-12-17T18:00:00Z"),
            40 => (HostState::Closed, "2026-12-16T18:00:00Z"),
            _ => continue,
        };
        i.state = state;
        i.closed_at = Some(at(closed));
    }
    block_on(n.store.put_host_items(&items)).expect("sample issues");
    for repo in &repos {
        block_on(n.store.set_last_read(repo, at("2026-12-18T16:08:00Z"))).expect("sample read");
    }
    n.at("2026-12-18T16:20:00Z");
    (n, id)
}

/// A project whose items cite the images of their notes, and those images in order.
pub fn project_with_images() -> (Notes, ibid_core::ids::EntityId, Vec<Vec<u8>>) {
    let n = Notes::new();
    n.at("2026-12-22T12:00:00Z");
    n.project(SITE);
    let pngs = vec![
        print_png(1280, 800),
        print_png(900, 1200),
        print_png(640, 400),
        print_png(800, 600),
    ];
    let png = |i: usize| ("image/png".to_owned(), pngs[i].clone());
    let note = |text: &str, images, items: &[Item]| {
        n.note_with(text, images, Some(Ok(reply(items, &[], None))));
    };
    note(
        "revisão da home [imagem 1] #site",
        vec![png(0)],
        &[
            item(
                "decision",
                "Remover o \"Minhas aulas\" da home [imagem 1]",
                &[SITE],
            ),
            item(
                "decision",
                "Mostrar as próximas aulas, pois exibir apenas as aulas de hoje é ruim [imagem 1]",
                &[SITE],
            ),
            item(
                "task",
                "Alinhar o botão da [imagem 1] com a ação ao lado",
                &[SITE],
            ),
        ],
    );
    note(
        "comparação das versões [imagem 1] [imagem 2] [imagem 3] #site",
        vec![png(1), png(2), png(3)],
        &[
            item(
                "idea",
                "Comparar as três versões da migração antes de escolher [imagem 1] [imagem 2] [imagem 3]",
                &[SITE],
            ),
            item("fact", "A versão nova não é só mais rápida", &[SITE]),
        ],
    );
    let id = project_id(&n, SITE);
    (n, id, pngs)
}

/// `projeto/01`, fourth screen: the same project, with no linked repository (without the GitHub
/// section).
pub fn project_by_hand() -> (Notes, ibid_core::ids::EntityId) {
    let (n, id) = project_01();
    for r in [REPO, TOKENS] {
        let repo: ibid_core::host::RepoRef = r.parse().expect("sample repository");
        block_on(ibid_core::usecases::unlink_repo(
            &*n.store, &n.clock, id, &repo,
        ))
        .expect("unlink the sample repository");
    }
    (n, id)
}

/// A project with 300 open tasks, to see that the page builds few lines.
pub fn project_300() -> (Notes, ibid_core::ids::EntityId) {
    let n = Notes::new();
    n.at("2026-12-01T12:00:00Z");
    n.project(SITE);
    let id = project_id(&n, SITE);
    let texts: Vec<String> = (1..=300)
        .map(|i| format!("Revisar a página {i} do site antigo"))
        .collect();
    for chunk in texts.chunks(50) {
        let items: Vec<Item> = chunk.iter().map(|t| item("task", t, &[SITE])).collect();
        n.note(
            &format!("revisão das páginas #{SITE}"),
            Some(Ok(reply(&items, &[], None))),
        );
    }
    n.at("2026-12-18T16:20:00Z");
    (n, id)
}

/// The `novo-projeto/01` list: 81 repositories the account reads, in GitHub's order; two already
/// linked to projects and, with `api`, one with that project's name (the `api` of the board 01
/// notes).
pub fn repo_rows(api: Option<ibid_core::ids::EntityId>) -> Vec<ibid_core::usecases::RepoRow> {
    use ibid_core::usecases::{RepoRow, Taken};
    // The site project (the one of the board 01 notes): the two already linked are in it.
    let site = || Taken::Linked {
        project: ibid_core::ids::EntityId::new(
            chrono::DateTime::parse_from_rfc3339("2026-12-01T09:00:00Z")
                .expect("date")
                .to_utc(),
        ),
        name: SITE.into(),
        also: vec![],
    };
    let named = [
        (REPO, Some(site())),
        ("cooperativa-sul/portal-transparencia-coopsul", None),
        (TOKENS, Some(site())),
        (
            "cooperativa-sul/api",
            api.map(|project| Taken::Name {
                project,
                name: "api".into(),
            }),
        ),
        ("cooperativa-sul/relatorios-conselho", None),
        ("cooperativa-sul-filiais/emissor-nfe-pelotas", None),
        ("cooperativa-sul-filiais/emissor-nfe-rio-grande", None),
        ("joaopedro-coop/dotfiles", None),
        (
            "joaopedro-coop/tcc-sistemas-de-informacao-2019-versao-final-de-verdade",
            None,
        ),
        ("cooperativa-sul/app-associados-android", None),
        ("cooperativa-sul/wordpress-tema-antigo", None),
    ];
    let named = named.into_iter().map(|(r, taken)| (r.to_owned(), taken));
    let more = (1..=70).map(|i| (format!("cooperativa-sul/planilha-de-custos-{i:02}"), None));
    named
        .chain(more)
        .map(|(r, taken)| RepoRow {
            repo: r.parse().expect("sample repository"),
            taken,
            gone: false,
        })
        .collect()
}
