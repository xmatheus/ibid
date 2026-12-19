use rune::{App, AppHandle, AppSpec};

use crate::compose::OpenError;
use crate::state::{Screen, State};

pub use crate::view::view;

pub const SIZE: (f32, f32) = (1280.0, 800.0);

/// Atkinson Hyperlegible Next e Mono, 400 e 600 (SIL OFL 1.1, `assets/fonts/OFL.txt`).
const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleMono-Regular.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleMono-SemiBold.ttf"),
];
pub const SANS: &str = "Atkinson Hyperlegible Next";
pub const MONO: &str = "Atkinson Hyperlegible Mono";

/// Estados com nome para `--snap --scene`, aplicados sobre o estado inicial; os testes dos
/// boards (`boards_test.rs`) também partem deles.
type Scene = (&'static str, fn(&mut State));
pub(crate) const SCENES: &[Scene] = &[
    ("vazio", vazio),
    ("banco-nao-abre", banco_nao_abre),
    #[cfg(any(test, feature = "scenes"))]
    ("padrao", padrao),
    #[cfg(any(test, feature = "scenes"))]
    ("estados", estados),
    #[cfg(any(test, feature = "scenes"))]
    ("campo-lista", campo_lista),
    #[cfg(any(test, feature = "scenes"))]
    ("campo-issues", campo_issues),
    #[cfg(any(test, feature = "scenes"))]
    ("campo-criar", campo_criar),
    #[cfg(any(test, feature = "scenes"))]
    ("campo-marcacoes", campo_marcacoes),
    #[cfg(any(test, feature = "scenes"))]
    ("organizando", organizando),
    #[cfg(any(test, feature = "scenes"))]
    ("campo-imagens", campo_imagens),
    #[cfg(any(test, feature = "scenes"))]
    ("campo-soltar", campo_soltar),
    #[cfg(any(test, feature = "scenes"))]
    ("imagem-enviada", imagem_enviada),
    #[cfg(any(test, feature = "scenes"))]
    ("pergunta", pergunta),
    #[cfg(any(test, feature = "scenes"))]
    ("pergunta-texto", pergunta_texto),
    #[cfg(any(test, feature = "scenes"))]
    ("desfeita", desfeita),
    #[cfg(any(test, feature = "scenes"))]
    ("nao-desfeita", nao_desfeita),
    #[cfg(any(test, feature = "scenes"))]
    ("apagar", apagar),
    #[cfg(any(test, feature = "scenes"))]
    ("descartada", descartada),
    #[cfg(any(test, feature = "scenes"))]
    ("github-lendo", github_lendo),
    #[cfg(any(test, feature = "scenes"))]
    ("github-lido", github_lido),
    #[cfg(any(test, feature = "scenes"))]
    ("github-falhou", github_falhou),
    #[cfg(any(test, feature = "scenes"))]
    ("github-renomeado", github_renomeado),
    #[cfg(any(test, feature = "scenes"))]
    ("sem-modelo", sem_modelo),
    #[cfg(any(test, feature = "scenes"))]
    ("deslogado", deslogado),
    #[cfg(any(test, feature = "scenes"))]
    ("sem-resposta", sem_resposta),
    #[cfg(any(test, feature = "scenes"))]
    ("sem-programa", sem_programa),
    #[cfg(any(test, feature = "scenes"))]
    ("sem-rede", sem_rede),
    #[cfg(any(test, feature = "scenes"))]
    ("vencida", vencida),
    #[cfg(any(test, feature = "scenes"))]
    ("campo-github-fora", campo_github_fora),
    #[cfg(any(test, feature = "scenes"))]
    ("barra-aberta", barra_aberta),
    #[cfg(any(test, feature = "scenes"))]
    ("barra-aberta-faixa", barra_aberta_faixa),
    #[cfg(any(test, feature = "scenes"))]
    ("barra-aberta-renomeados", barra_aberta_renomeados),
    #[cfg(any(test, feature = "scenes"))]
    ("campo-renomeados", campo_renomeados),
    #[cfg(any(test, feature = "scenes"))]
    ("fechando", fechando),
];

#[cfg(any(test, feature = "scenes"))]
/// A pessoa fechou a janela com uma nota ainda sendo guardada: no lugar da dica, o aviso.
fn fechando(s: &mut State) {
    padrao(s);
    if let Screen::Chat(chat) = &mut s.screen {
        chat.closing = true;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board 10, primeira tela: na janela estreita, a barra lateral aberta por cima do chat, lendo o
/// GitHub. Na larga, o board 01.
fn barra_aberta(s: &mut State) {
    com_github(s, crate::health::HostHealth::Reading);
    if let Screen::Chat(chat) = &mut s.screen {
        chat.drawer = true;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Três repositórios renomeados: o rodapé com a primeira frase e «e mais 2 repositórios», na
/// barra aberta da janela estreita.
fn barra_aberta_renomeados(s: &mut State) {
    padrao(s);
    if let Screen::Chat(chat) = &mut s.screen {
        let (host, linked) = crate::sample::renamed(3);
        chat.host = host;
        chat.source.linked.extend(linked);
        chat.wall = utc("2026-12-18T17:20:00Z");
        chat.drawer = true;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// A lista de `#` com três repositórios renomeados: a nota com todas as frases, com teto.
fn campo_renomeados(s: &mut State) {
    com_campo(s, "rever o #");
    if let Screen::Chat(chat) = &mut s.screen {
        let (host, linked) = crate::sample::renamed(3);
        chat.host = host;
        chat.source.linked.extend(linked);
        chat.wall = utc("2026-12-18T17:20:00Z");
        chat.popup = None;
        crate::view::composer::sync_popup(chat, None);
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board 10, terceira tela: aberta sobre a faixa do Claude Code deslogado.
fn barra_aberta_faixa(s: &mut State) {
    deslogado(s);
    if let Screen::Chat(chat) = &mut s.screen {
        chat.host = crate::health::HostHealth::Reading;
        chat.drawer = true;
    }
}

#[cfg(any(test, feature = "scenes"))]
fn utc(s: &str) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339(s)
        .expect("data de exemplo")
        .to_utc()
}

#[cfg(any(test, feature = "scenes"))]
/// O board 01 com a leitura do GitHub em `host`, às 14h20 de Brasília.
fn com_github(s: &mut State, host: crate::health::HostHealth) {
    let mut chat = crate::sample::board_01().chat();
    chat.host = host;
    chat.wall = utc("2026-12-18T17:20:00Z");
    // O repositório da cooperativa ligado ao projeto dele: os comandos de renomear o nomeiam.
    chat.source.linked = vec![(
        crate::sample::REPO.parse().expect("repositório de exemplo"),
        crate::sample::SITE.into(),
    )];
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, linha de estado: lendo.
fn github_lendo(s: &mut State) {
    com_github(s, crate::health::HostHealth::Reading);
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, linha de estado: lidos há 2 min.
fn github_lido(s: &mut State) {
    let at = utc("2026-12-18T17:18:00Z");
    com_github(s, crate::health::HostHealth::Read { at });
}

#[cfg(any(test, feature = "scenes"))]
/// Linha de estado com a frase mais longa: dois de três repositórios lidos, um renomeado.
fn github_renomeado(s: &mut State) {
    com_github(
        s,
        crate::health::HostHealth::Failed {
            failed: vec![(
                crate::sample::REPO.parse().expect("repositório de exemplo"),
                ibid_core::ports::HostError::Renamed {
                    now: "cooperativa-sul/site-institucional-novo".into(),
                },
            )],
            of: 3,
            last: Some(utc("2026-12-18T17:18:00Z")),
        },
    );
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, linha de estado: o GitHub não respondeu, com "Tentar".
fn github_falhou(s: &mut State) {
    com_github(
        s,
        crate::sample::failed_read(
            ibid_core::ports::HostError::Offline,
            Some(utc("2026-12-18T17:18:00Z")),
        ),
    );
}

#[cfg(any(test, feature = "scenes"))]
/// A faixa de nenhum modelo configurado, com o comando.
fn sem_modelo(s: &mut State) {
    let mut chat = crate::sample::board_01().chat();
    chat.health = crate::health::ProviderHealth::NotConfigured;
    chat.queued = true;
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, faixa: o Claude Code deslogado.
fn deslogado(s: &mut State) {
    let mut chat = crate::sample::board_01().chat();
    chat.health = crate::health::ProviderHealth::LoggedOut {
        since: utc("2026-12-18T17:20:00Z"),
    };
    chat.provider = Some("claude".into());
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// A faixa de quando o modelo não responde e não se sabe por quê: duas notas na fila.
fn sem_resposta(s: &mut State) {
    let mut chat = crate::sample::offline();
    chat.health = crate::health::ProviderHealth::NoAnswer {
        since: utc("2026-12-18T17:20:00Z"),
    };
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// A faixa do Claude Code configurado e fora deste computador.
fn sem_programa(s: &mut State) {
    let mut chat = crate::sample::board_01().chat();
    chat.health = crate::health::ProviderHealth::Missing {
        provider: "claude".into(),
    };
    chat.queued = true;
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 04: sem rede, duas notas na fila e o GitHub lido às 14h18.
fn sem_rede(s: &mut State) {
    let mut chat = crate::sample::offline();
    chat.host = crate::sample::failed_read(
        ibid_core::ports::HostError::Offline,
        Some(utc("2026-12-18T17:18:00Z")),
    );
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// A issue 14 fechou: as duas notas que a citam levam a etiqueta.
fn vencida(s: &mut State) {
    let mut chat = crate::sample::closed_issue().0;
    chat.host = crate::health::HostHealth::Read { at: chat.wall };
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "# com o GitHub fora do ar".
fn campo_github_fora(s: &mut State) {
    com_campo(s, "rever o #");
    if let Screen::Chat(chat) = &mut s.screen {
        chat.source.projects.truncate(2);
        chat.host = crate::sample::failed_read(
            ibid_core::ports::HostError::Offline,
            Some(utc("2026-12-18T17:18:00Z")),
        );
        chat.wall = utc("2026-12-18T17:20:00Z");
        chat.popup = None;
        crate::view::composer::sync_popup(chat, None);
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Boards 01 e 08: o cartão de pergunta com as opções, "Responder com texto" e "Descartar".
fn pergunta(s: &mut State) {
    s.screen = Screen::Chat(Box::new(crate::sample::asking().0.chat()));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 08: a resposta em texto aberta, com duas linhas escritas.
fn pergunta_texto(s: &mut State) {
    let (notes, id) = crate::sample::asking();
    let mut chat = notes.chat();
    let typed = "só até o Rafael terminar a migração do importador,\ndepois muda nos dois";
    let mut field = rune::TextEdit::new(typed);
    field.set_caret(typed.len());
    field.focused = true;
    chat.field.focused = false;
    chat.drafts
        .insert(id, crate::state::Answering { field, open: true });
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Você desfez": o cartão apagado, quando, o que voltou a valer e "Refazer".
fn desfeita(s: &mut State) {
    let (notes, _, new) = crate::sample::replaced(false);
    notes.undo(new);
    s.screen = Screen::Chat(Box::new(notes.chat()));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Você tentou desfazer e não deu": a tarefa aberta com "Não desfeita".
fn nao_desfeita(s: &mut State) {
    use ibid_core::state::Standing;
    let (notes, task, _) = crate::sample::concluded();
    let mut chat = notes.chat();
    chat.expanded.insert(task);
    let by = chat
        .cards
        .iter()
        .find(|c| c.message.id == task)
        .and_then(|c| match c.lines[0].standing {
            Standing::ConcludedBy(by) => Some(by),
            _ => None,
        });
    if let Some(by) = by {
        chat.card_errors.insert(
            task,
            (
                crate::worker::Job::Undo(task),
                crate::worker::JobError::Undo(ibid_core::usecases::UndoError::Blocked { by }),
            ),
        );
    }
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07: a pergunta descartada, "Guardada sem itens · pergunta descartada", sem "Refazer".
fn descartada(s: &mut State) {
    use ibid_core::ports::Store;
    let (notes, id) = crate::sample::asking();
    let questions = pollster::block_on(notes.store().questions_of_message(id));
    if let Some(q) = questions.ok().and_then(|qs| qs.into_iter().next()) {
        notes.clock().advance(60);
        let _ = pollster::block_on(ibid_core::usecases::dismiss(
            notes.store(),
            notes.clock(),
            q.question.id,
        ));
    }
    s.screen = Screen::Chat(Box::new(notes.chat()));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Apagar de verdade": o diálogo da nota com a imagem e os 2 itens.
fn apagar(s: &mut State) {
    let (notes, _, new) = crate::sample::replaced(true);
    let preview = pollster::block_on(ibid_core::usecases::purge_preview(notes.store(), new)).ok();
    let mut chat = notes.chat();
    chat.purge = Some(crate::state::PurgeDialog {
        id: new,
        preview,
        error: None,
    });
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Com imagens anexadas" e "Arquivo que não é imagem": duas miniaturas e o PDF recusado.
fn campo_imagens(s: &mut State) {
    use crate::attach::{Attached, Pending, Refused, Why};
    com_campo(s, "print do erro");
    if let Screen::Chat(chat) = &mut s.screen {
        for (id, (w, h)) in [(1, (1280, 800)), (2, (640, 960))] {
            let png = crate::sample::print_png(w, h);
            chat.attached.push(Attached {
                id,
                thumb: crate::attach::thumb(&png),
                image: Pending {
                    mime: "image/png",
                    bytes: std::sync::Arc::new(png),
                    name: Some(format!("print do erro às 14h ({id}).png")),
                },
            });
        }
        chat.next_attached = 2;
        chat.refused = Some(Refused {
            name: Some("relatório-trimestral.pdf".into()),
            why: Why::Image(ibid_core::image::ImageError::NotAnImage),
            count: 1,
            batch: 1,
            mixed: false,
        });
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Arquivo sendo arrastado para a janela".
fn campo_soltar(s: &mut State) {
    com_campo(s, "");
    if let Screen::Chat(chat) = &mut s.screen {
        chat.dropping = true;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board 05: a mensagem com o print do erro, organizada por um modelo que não lê imagens.
fn imagem_enviada(s: &mut State) {
    use crate::sample::{MARIA, Notes, item, print_png, reply};
    let notes = Notes::new();
    notes.project("notas");
    notes.at("2026-12-18T16:52:00Z");
    let png = print_png(1280, 800);
    let thumb = crate::attach::thumb(&png);
    let id = notes.note_with(
        &format!("print do erro do deploy na Fly, @\"{MARIA}\" acha que é o healthcheck #notas"),
        vec![("image/png".into(), png)],
        Some(Ok(reply(
            &[item(
                "question",
                "O healthcheck derruba o deploy na Fly?",
                &["notas"],
            )],
            &[],
            None,
        ))),
    );
    let mut chat = notes.chat();
    for a in chat.cards.iter().flat_map(|c| &c.message.attachments) {
        chat.thumbs.insert(a.sha256.clone(), thumb.clone());
    }
    chat.images_not_read.insert(id);
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// Boards 01 e 07: uma organizada agora ("· 4 s"), uma organizando há 3 s, uma há 12 s
/// ("Ainda organizando") e uma na fila, sem quem organize.
fn organizando(s: &mut State) {
    use crate::sample::{Notes, item, reply};
    let notes = Notes::new();
    notes.project("notas");
    notes.at("2026-12-18T16:58:00Z");
    let done = notes.note(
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
    notes.at("2026-12-18T17:01:00Z");
    let slow = notes.note("o cache do build quebrou de novo", None);
    notes.at("2026-12-18T17:02:00Z");
    let busy = notes.note("revisar o texto da página de adesão com o @João", None);
    notes.at("2026-12-18T17:03:00Z");
    notes.note("lembrar de renovar o domínio", None);
    let mut chat = notes.chat();
    chat.took.insert(done, std::time::Duration::from_secs(4));
    chat.started.insert(slow, -12.0);
    chat.started.insert(busy, -3.0);
    chat.queued = true;
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// O board 01 com `texto` no campo, o cursor no fim e a lista de exemplo.
fn com_campo(s: &mut State, texto: &str) {
    let mut chat = crate::sample::board_01().chat();
    chat.source = crate::sample::mentions();
    chat.field = rune::TextEdit::new(texto).rich();
    chat.field.set_caret(texto.len());
    chat.field.focused = true;
    crate::view::composer::sync_popup(&mut chat, None);
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "# com resultados": a lista de `#` aberta acima do cursor.
fn campo_lista(s: &mut State) {
    com_campo(s, "reunião do #");
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "# com resultados": dois projetos, as issues e o PR.
fn campo_issues(s: &mut State) {
    com_campo(s, "rever o #");
    if let Screen::Chat(chat) = &mut s.screen {
        chat.source.projects.truncate(2);
        chat.popup = None;
        crate::view::composer::sync_popup(chat, None);
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "# sem resultado".
fn campo_criar(s: &mut State) {
    com_campo(s, "levantamento para o #relat");
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Várias linhas, com marcações".
fn campo_marcacoes(s: &mut State) {
    use crate::sample::{MARIA, SITE};
    com_campo(s, "reunião com a ");
    if let Screen::Chat(chat) = &mut s.screen {
        let f = &mut chat.field;
        f.insert_pill(format!("@{MARIA}"), &format!("@{MARIA}"));
        f.insert(":\n- lançamento em março no ");
        f.insert_pill(format!("#{SITE}"), &format!("#{SITE}"));
        f.insert("\n- formulário antigo fica no ar até lá");
        chat.popup = None;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Parte do board 07: texto longo cortado, os 12 itens abertos com 3 e a substituída.
fn estados(s: &mut State) {
    let mut chat = crate::sample::sheet_07().chat();
    let ata = chat
        .cards
        .iter()
        .find(|c| c.lines.len() == 12)
        .map(|c| c.message.id);
    chat.expanded.extend(ata);
    s.screen = Screen::Chat(Box::new(chat));
}

fn vazio(s: &mut State) {
    s.screen = Screen::Chat(Box::new(crate::state::Chat {
        loaded: true,
        ..Default::default()
    }));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 01, das notas de exemplo em memória.
fn padrao(s: &mut State) {
    s.screen = Screen::Chat(Box::new(crate::sample::board_01().chat()));
}

fn banco_nao_abre(s: &mut State) {
    let path = (s.env)("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
        .join(".local/share/ibid/ibid.db");
    s.db = Some(path.clone());
    s.screen = Screen::Fatal(OpenError::NotADatabase {
        path,
        detail: "database disk image is malformed".into(),
    });
}

pub fn app(init: impl FnOnce(Option<AppHandle<State>>) -> State + 'static) -> App<State> {
    let app = App::new(AppSpec {
        scenes: SCENES,
        fonts: FONTS,
        families: (SANS, MONO),
        poll: Some(crate::events::poll),
        min_size: Some(crate::theme::size::MIN_WINDOW),
        ..AppSpec::without_init("ibid", SIZE, view)
    })
    // As cores de tokens.css têm alfa pensado como no CSS.
    .srgb_blend(true)
    // Ctrl Z e Ctrl Shift Z: do campo de escrever, ou da mensagem mais nova (`undo_key`).
    .on_key_capture(crate::view::actions::undo_key)
    // Fechar com uma nota ainda sendo guardada espera por ela.
    .on_quit_request_with_reason(crate::events::quit_request)
    // Ao fechar, as notas já enviadas são gravadas antes de o processo sair.
    .on_quit_cleanup(crate::events::QUIT_WAIT, crate::events::close_worker);
    let handle = app.handle();
    app.init(move || init(Some(handle)))
}

#[cfg(test)]
mod tests {
    use super::SCENES;

    #[test]
    fn the_snapshot_scenes_exist() {
        let names: Vec<_> = SCENES.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            names,
            [
                "vazio",
                "banco-nao-abre",
                "padrao",
                "estados",
                "campo-lista",
                "campo-issues",
                "campo-criar",
                "campo-marcacoes",
                "organizando",
                "campo-imagens",
                "campo-soltar",
                "imagem-enviada",
                "pergunta",
                "pergunta-texto",
                "desfeita",
                "nao-desfeita",
                "apagar",
                "descartada",
                "github-lendo",
                "github-lido",
                "github-falhou",
                "github-renomeado",
                "sem-modelo",
                "deslogado",
                "sem-resposta",
                "sem-programa",
                "sem-rede",
                "vencida",
                "campo-github-fora",
                "barra-aberta",
                "barra-aberta-faixa",
                "barra-aberta-renomeados",
                "campo-renomeados",
                "fechando",
            ]
        );
    }
}
