//! Notas de exemplo, gravadas pelos casos de uso do core sobre o `MemStore` com um modelo de
//! mentira: as cenas de `--snap` e os testes de tela leem os mesmos dados. Nada aqui toca disco.

use chrono::{DateTime, FixedOffset};
use ibid_core::ids::{DeviceId, MessageId};
use ibid_core::ports::{Clock, Structurer, StructurerError};
use ibid_core::testing::{FakeStructurer, FixedClock, MemStore};
use ibid_core::usecases::{capture, create_project, structure_next, undo_message};
use pollster::block_on;

use crate::load::{PAGE, load_chat};
use crate::state::Chat;

/// O fuso das notas de exemplo: Brasília, 3 h a oeste.
const TZ_SECS: i32 = -3 * 3600;

/// Um banco em memória com um relógio que só anda para a frente.
pub struct Notes {
    store: std::sync::Arc<MemStore>,
    clock: FixedClock,
}

/// Um item da resposta do modelo de mentira.
pub struct Item<'a> {
    pub kind: &'a str,
    pub text: &'a str,
    pub projects: &'a [&'a str],
    pub people: &'a [&'a str],
    pub due: Option<&'a str>,
    /// Espera a resposta da pergunta.
    pub pending: bool,
    /// As issues e os PRs que o item cita (`dono/repo#12`, `pr:dono/repo#3` para um PR).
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

/// A resposta do modelo em JSON: itens, relações (`(tipo, índice do item, "k1")`) e pergunta.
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

/// O modelo de mentira com o nome de um de verdade, para o rodapé do cartão ler como no board.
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
    /// Um banco vazio em 20/11/2026.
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

    /// O mesmo banco, para um trabalhador de teste.
    pub fn shared(&self) -> std::sync::Arc<MemStore> {
        self.store.clone()
    }

    pub fn project(&self, name: &str) {
        block_on(create_project(&*self.store, &self.clock, name)).expect("projeto de exemplo");
    }

    /// Anda o relógio até `rfc3339` (nunca para trás).
    pub fn at(&self, rfc3339: &str) {
        let to = DateTime::parse_from_rfc3339(rfc3339)
            .expect("data de exemplo")
            .to_utc();
        let secs = (to - self.clock.now()).num_seconds();
        assert!(secs >= 0, "o relógio das notas só anda para a frente");
        self.clock.advance(secs);
    }

    /// Grava a nota um segundo depois da anterior e, com `reply`, organiza com essa resposta.
    pub fn note(&self, text: &str, reply: Option<Result<String, StructurerError>>) -> MessageId {
        self.note_with(text, vec![], reply)
    }

    /// `note` com imagens, pares (mime, bytes).
    pub fn note_with(
        &self,
        text: &str,
        images: Vec<(String, Vec<u8>)>,
        reply: Option<Result<String, StructurerError>>,
    ) -> MessageId {
        self.clock.advance(1);
        let id =
            block_on(capture(&*self.store, &self.clock, text, images)).expect("nota de exemplo");
        if let Some(r) = reply {
            let model = AsClaude(FakeStructurer::replying(vec![
                r.as_deref().map_err(Clone::clone),
            ]));
            block_on(structure_next(&*self.store, &model, &self.clock)).expect("organizar exemplo");
        }
        id
    }

    pub fn undo(&self, id: MessageId) {
        self.clock.advance(1);
        block_on(undo_message(&*self.store, &self.clock, id)).expect("desfazer exemplo");
    }

    /// O chat como a janela o carrega, com o relógio e o fuso das notas.
    pub fn chat(&self) -> Chat {
        let mut chat = load_chat(&*self.store, &self.clock, PAGE).expect("carregar exemplo");
        chat.shell.tz = FixedOffset::east_opt(TZ_SECS).expect("fuso");
        chat.shell.provider = Some("claude".into());
        chat
    }
}

impl Default for Notes {
    fn default() -> Self {
        Self::new()
    }
}

/// Um print de erro de `w`×`h` em PNG: a barra de cima escura, linhas de texto cinza e uma
/// vermelha, como o "print do erro do deploy" do board 05.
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
    rune::image::encode_png_rgba8(w, h, &rgba).expect("png de exemplo")
}

pub const SITE: &str = "site-institucional-da-cooperativa-2027";
/// O repositório do site, ligado ao projeto `SITE` nas cenas do GitHub.
pub const REPO: &str = "cooperativa-sul/site-institucional-da-cooperativa-2027";
pub const MARIA: &str = "Maria Fernanda de Albuquerque Santos";

/// A ata com 12 itens, de 02/12.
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
        &format!("ata da reunião de planejamento do trimestre #{SITE}\n- lançamento em março\n- página de adesão com o jurídico\n- formulário antigo: não é só desligar"),
        Some(Ok(reply(&items, &[], None))),
    )
}

/// As 412 linhas de um log colado.
pub fn long_log() -> String {
    let mut text = String::from("log do deploy que falhou #infra");
    for i in 1..412 {
        text.push_str(&format!(
            "\n    at migração passo {i}: conexão recusada pelo healthcheck"
        ));
    }
    text
}

/// O board 01: mensagens antigas, uma falha, uma pergunta, a mais nova organizada com o cartão
/// aberto e uma esperando. Mais o que o board não mostra: uma decisão substituída, uma tarefa
/// concluída, uma ideia desfeita, uma nota sem projeto, a ata de 12 itens e um log de 412 linhas.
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

/// O board 09: a lista de projetos sobre um resultado. A nota mais nova virou duas tarefas em
/// "Notas sem projeto"; antes, uma decisão em api e outra em notas e api.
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

/// Parte da folha de estados (board 07): um log de 412 linhas cortado, a ata de 12 itens e, no
/// fim, uma decisão substituída pela mais nova.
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
    // A substituída e a nova no fim, à vista na cena `estados`.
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

/// Um item aberto do cache do GitHub.
pub fn host_item(
    at: &str,
    kind: ibid_core::host::HostItemKind,
    title: &str,
) -> ibid_core::host::HostItem {
    ibid_core::host::HostItem {
        at: at.parse().expect("item de exemplo"),
        kind,
        title: title.into(),
        state: ibid_core::host::HostState::Open,
        url: String::new(),
        updated_at: DateTime::parse_from_rfc3339("2026-12-18T13:00:00Z")
            .expect("data de exemplo")
            .to_utc(),
        closed_at: None,
    }
}

/// O que a lista de `#` e `@` oferece nas cenas e nos testes sem banco: 40 projetos (a lista
/// rola), issues e PRs de `acme/site` e pessoas com nomes longos.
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
        linked: vec![("acme/site".parse().expect("repositório"), "notas".into())],
    }
}

/// Board 01: a autenticação via gh CLI em `notas` e `api`, e a nota da troca no `api` com a
/// pergunta aberta. Devolve as notas e a mensagem da pergunta.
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

/// Board 07, "Você desfez": "Banco: Postgres" de 02/12 e, em 18/12, a nota que o troca por
/// SQLite e pede ao João a migração (com o print anexado, se `image`). Devolve as notas, a
/// mensagem antiga e a nova.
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

/// Board 07, "Você tentou desfazer e não deu": a tarefa do João e, depois, a nota que a
/// conclui. Devolve as notas, a mensagem da tarefa e a que a concluiu.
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

/// Board 04: uma decisão organizada antes e duas notas que ficaram sem resposta do modelo depois
/// que a rede caiu às 14h20 (Brasília). O chat já diz "sem rede desde 14h20".
/// A leitura do repositório do site que não deu, por `why`; `last`: a leitura anterior.
pub fn failed_read(
    why: ibid_core::ports::HostError,
    last: Option<DateTime<chrono::Utc>>,
) -> crate::health::HostHealth {
    crate::health::HostHealth::Failed {
        failed: vec![(REPO.parse().expect("repositório de exemplo"), why)],
        of: 1,
        last,
    }
}

/// A leitura do GitHub com os `n` primeiros de três repositórios renomeados
/// (`cooperativa-sul/site-institucional-um`, `-dois`, `-tres`), cada um ligado a `notas`; e as
/// ligações, para `MentionSource::linked`.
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
                .expect("repositório de exemplo")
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
            .expect("data de exemplo")
            .to_utc(),
    };
    chat.shell.wall = n.clock.now();
    chat
}

/// Board 07: duas notas citam a issue 14 do site, que fechou depois delas; a leitura do GitHub
/// já contou. Devolve o chat e as duas mensagens.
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

/// O projeto de `projeto/01`, terceira tela: criado agora a partir de um repositório, sem item.
pub const PORTAL: &str = "portal-transparencia-coopsul";
/// O projeto de `projeto/01`, quarta tela: criado à mão em 02/12.
pub const RELATORIOS: &str = "relatórios trimestrais da diretoria e conselho fiscal";

/// O projeto `name` (criado agora) e o id dele.
pub fn project_id(n: &Notes, name: &str) -> ibid_core::ids::EntityId {
    use ibid_core::model::EntityKind;
    use ibid_core::ports::Store;
    block_on(n.store().entity_by_name(EntityKind::Project, name))
        .expect("ler o projeto de exemplo")
        .expect("o projeto de exemplo existe")
        .id
}

/// O projeto `PORTAL` criado em 18/12 e ligado ao repositório dele, sem item.
pub fn portal() -> (Notes, ibid_core::ids::EntityId) {
    let n = Notes::new();
    n.at("2026-12-18T17:19:00Z");
    n.project(PORTAL);
    let id = project_id(&n, PORTAL);
    let repo: ibid_core::host::RepoRef = format!("cooperativa-sul/{PORTAL}")
        .parse()
        .expect("repositório de exemplo");
    block_on(ibid_core::usecases::link_repo(
        &*n.store, &n.clock, id, &repo,
    ))
    .expect("ligar o repositório de exemplo");
    n.at("2026-12-18T17:20:00Z");
    (n, id)
}

/// O projeto `RELATORIOS`, criado à mão em 02/12, sem item; hoje é 18/12.
pub fn by_hand() -> (Notes, ibid_core::ids::EntityId) {
    let n = Notes::new();
    n.at("2026-12-02T13:00:00Z");
    n.project(RELATORIOS);
    n.at("2026-12-18T17:20:00Z");
    let id = project_id(&n, RELATORIOS);
    (n, id)
}

/// A página do projeto `id` como o trabalhador a lê, no relógio das notas.
pub fn page(n: &Notes, id: ibid_core::ids::EntityId) -> ibid_core::project_page::ProjectPage {
    block_on(ibid_core::usecases::project_page(
        &*n.store,
        id,
        n.clock.now(),
    ))
    .expect("ler a página de exemplo")
    .expect("a página de exemplo existe")
}

/// Os três programas de modelo, como a procura os conta numa máquina com o Claude Code e o
/// OpenCode instalados (board `ajustes/01`).
pub fn programs(claude: bool) -> Vec<ibid_providers::Installed> {
    use ibid_providers::{Installed, ProviderKind};
    vec![
        Installed {
            kind: ProviderKind::Claude,
            found: claude,
            usable: true,
            version: claude.then(|| "2.1.4 (Claude Code)".into()),
        },
        Installed {
            kind: ProviderKind::OpenCode,
            found: claude,
            usable: false,
            version: None,
        },
        Installed {
            kind: ProviderKind::Cursor,
            found: false,
            usable: false,
            version: None,
        },
    ]
}

/// O que os ajustes leram (board `ajustes/01`): o Claude Code com o Sonnet, as orientações do
/// ibid, quatro repositórios lidos há 12 min (o último, às 13h08) e um banco de 48 MB.
pub fn settings_data(wall: DateTime<chrono::Utc>) -> crate::screens::settings::SettingsData {
    let at = |m: i64| Some(wall - chrono::Duration::minutes(m));
    let repo = |r: &str| r.parse().expect("repositório de exemplo");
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

/// O arquivo de notas dos exemplos (só aparece escrito; nada é aberto).
pub const DB_PATH: &str = "/home/joao/.local/share/ibid/ibid.db";

/// O segundo repositório do projeto do site em `projeto/01`.
pub const TOKENS: &str = "cooperativa-sul/design-tokens-portal";

/// Um item do cache de `repo#n` com o endereço dele no GitHub.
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

/// As issues e os PRs abertos de `projeto/01`, e os dois que fecharam nesta semana (abertos
/// quando as notas que os citam foram escritas).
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

/// Board `projeto/01`: o projeto do site, criado a partir de dois repositórios, com 9 decisões
/// (uma pendente, três substituídas), 14 tarefas abertas (9 concluídas, uma desfeita), 5 dúvidas,
/// 7 fatos (dois substituídos), 2 ideias, 4 issues e 2 PRs abertos lidos há 12 minutos, e uma
/// nota que ficou sem organizar. Hoje é 18/12, 13h20 em Brasília.
///
/// As notas que substituem ou concluem vão sem a marcação, com palavras que só o item antigo
/// tem: a candidata `k1` é ele (a mais nova que divide alguma palavra com a nota).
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
        .map(|r| r.parse().expect("repositório de exemplo"))
        .collect();
    for repo in &repos {
        block_on(ibid_core::usecases::link_repo(
            &*n.store, &n.clock, id, repo,
        ))
        .expect("ligar o repositório de exemplo");
    }
    block_on(n.store.put_host_items(&site_items())).expect("issues de exemplo");
    let s = &[SITE][..];
    let day = |d: u32| {
        let at = DateTime::parse_from_rfc3339(&format!("2026-12-{d:02}T13:00:00Z"))
            .expect("data de exemplo")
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
        "pendências do site",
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
        "mais tarefas do site",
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
    let before = page(&n, id);
    let tasks = before
        .sections
        .iter()
        .find(|x| x.kind == ibid_core::model::ClaimKind::Task)
        .expect("a seção de tarefas");
    for line in &tasks.current {
        if done.contains(&line.claim.text.as_str()) {
            n.clock.advance(1);
            block_on(ibid_core::usecases::conclude_item(
                &*n.store,
                &n.clock,
                line.claim.id,
            ))
            .expect("concluir exemplo");
        }
    }
    // Hoje: duas decisões substituem as de antes, uma espera resposta, e uma nota não deu.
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
    // A leitura de 13h08: o PR #43 entrou ontem e a issue #40 fechou anteontem.
    let at = |d: &str| DateTime::parse_from_rfc3339(d).expect("data").to_utc();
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
    block_on(n.store.put_host_items(&items)).expect("issues de exemplo");
    for repo in &repos {
        block_on(n.store.set_last_read(repo, at("2026-12-18T16:08:00Z")))
            .expect("leitura de exemplo");
    }
    n.at("2026-12-18T16:20:00Z");
    (n, id)
}

/// `projeto/01`, quarta tela: o mesmo projeto, sem repositório ligado (sem a seção do GitHub).
pub fn project_by_hand() -> (Notes, ibid_core::ids::EntityId) {
    let (n, id) = project_01();
    for r in [REPO, TOKENS] {
        let repo: ibid_core::host::RepoRef = r.parse().expect("repositório de exemplo");
        block_on(ibid_core::usecases::unlink_repo(
            &*n.store, &n.clock, id, &repo,
        ))
        .expect("desligar o repositório de exemplo");
    }
    (n, id)
}

/// Um projeto com 300 tarefas abertas, para ver que a página monta poucas linhas.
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

/// A lista de `novo-projeto/01`: 81 repositórios que a conta lê, na ordem do GitHub; dois já
/// ligados a projetos e, com `api`, um com o nome desse projeto (o `api` das notas do board 01).
pub fn repo_rows(api: Option<ibid_core::ids::EntityId>) -> Vec<ibid_core::usecases::RepoRow> {
    use ibid_core::usecases::{RepoRow, Taken};
    // O projeto do site (o das notas do board 01): os dois já ligados estão nele.
    let site = || Taken::Linked {
        project: ibid_core::ids::EntityId::new(
            chrono::DateTime::parse_from_rfc3339("2026-12-01T09:00:00Z")
                .expect("data")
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
            repo: r.parse().expect("repositório de exemplo"),
            taken,
            gone: false,
        })
        .collect()
}
