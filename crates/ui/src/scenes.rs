//! As cenas de `--snap --scene`: estados com nome aplicados sobre o estado inicial. As de
//! exemplo só existem com a feature `scenes` (e nos testes).

use crate::compose::OpenError;
use crate::state::{Chat, Screen, Shell, State};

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
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-vazio", projeto_vazio),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-a-mao-vazio", projeto_a_mao_vazio),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto", projeto),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-issues", projeto_issues),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-a-mao", projeto_a_mao),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-estreita", projeto),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-estados", projeto_estados),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-cancelando", projeto_cancelando),
    #[cfg(any(test, feature = "scenes"))]
    ("sem-projeto", sem_projeto),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes", ajustes),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-estreita", ajustes),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-nenhum-programa", ajustes_nenhum_programa),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-orientacoes-mudou", ajustes_orientacoes_mudou),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-orientacoes-guardado", ajustes_orientacoes_guardado),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-orientacoes-falhou", ajustes_orientacoes_falhou),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-sem-gh", ajustes_sem_gh),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-sem-conta", ajustes_sem_conta),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-copiado", ajustes_copiado),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-carregando", ajustes_carregando),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-procurando", ajustes_procurando),
    #[cfg(any(test, feature = "scenes"))]
    ("modelo-menu", modelo_menu),
    #[cfg(any(test, feature = "scenes"))]
    ("modelo-menu-organizando", modelo_menu_organizando),
    #[cfg(any(test, feature = "scenes"))]
    ("modelo-sem-programa", modelo_sem_programa),
    #[cfg(any(test, feature = "scenes"))]
    ("primeira-abertura", primeira_abertura),
    #[cfg(any(test, feature = "scenes"))]
    ("primeira-abertura-nenhum", primeira_abertura_nenhum),
    #[cfg(any(test, feature = "scenes"))]
    ("rodape-sem-rede", rodape_sem_rede),
    #[cfg(any(test, feature = "scenes"))]
    ("ainda-organizando", ainda_organizando),
    #[cfg(any(test, feature = "scenes"))]
    ("cancelando", cancelando),
    #[cfg(any(test, feature = "scenes"))]
    ("cancelada", cancelada),
    #[cfg(any(test, feature = "scenes"))]
    ("busca", busca::busca),
    #[cfg(any(test, feature = "scenes"))]
    ("busca-vazia", busca::busca_vazia),
    #[cfg(any(test, feature = "scenes"))]
    ("busca-estreita", busca::busca),
    #[cfg(any(test, feature = "scenes"))]
    ("busca-nada", busca::busca_nada),
    #[cfg(any(test, feature = "scenes"))]
    ("busca-muitos", busca::busca_muitos),
    #[cfg(any(test, feature = "scenes"))]
    ("busca-pessoa", busca::busca_pessoa),
    #[cfg(any(test, feature = "scenes"))]
    ("busca-nao-valem", busca::busca_nao_valem),
    #[cfg(any(test, feature = "scenes"))]
    ("mover", mover),
    #[cfg(any(test, feature = "scenes"))]
    ("mover-filtro", mover_filtro),
    #[cfg(any(test, feature = "scenes"))]
    ("mover-criar", mover_criar),
    #[cfg(any(test, feature = "scenes"))]
    ("mover-muitos", mover_muitos),
    #[cfg(any(test, feature = "scenes"))]
    ("mover-dois-1", mover_dois_1),
    #[cfg(any(test, feature = "scenes"))]
    ("mover-dois-2", mover_dois_2),
    #[cfg(any(test, feature = "scenes"))]
    ("movido", movido),
    #[cfg(any(test, feature = "scenes"))]
    ("nao-movido", nao_movido),
    #[cfg(any(test, feature = "scenes"))]
    ("desfeita-depois-de-mover", desfeita_depois_de_mover),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto", novo_projeto),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-nome-errado", novo_projeto_nome_errado),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-existe", novo_projeto_existe),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-github", novo_projeto_github),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-escolhidos", novo_projeto_escolhidos),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-lendo", novo_projeto_lendo),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-sem-gh", novo_projeto_sem_gh),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-sem-conta", novo_projeto_sem_conta),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-falhou", novo_projeto_falhou),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-parcial", novo_projeto_parcial),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-falhas-6", novo_projeto_falhas_6),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-falhas-30", novo_projeto_falhas_30),
    #[cfg(any(test, feature = "scenes"))]
    ("ligar-repositorios", ligar_repositorios),
    #[cfg(any(test, feature = "scenes"))]
    ("item", item::item),
    #[cfg(any(test, feature = "scenes"))]
    ("item-estreita", item::item),
    #[cfg(any(test, feature = "scenes"))]
    ("item-no-chat", item::item_no_chat),
    #[cfg(any(test, feature = "scenes"))]
    ("item-dois-projetos", item::item_dois_projetos),
    #[cfg(any(test, feature = "scenes"))]
    ("item-substituida", item::item_substituida),
    #[cfg(any(test, feature = "scenes"))]
    ("item-concluida", item::item_concluida),
    #[cfg(any(test, feature = "scenes"))]
    ("item-desfeita", item::item_desfeita),
    #[cfg(any(test, feature = "scenes"))]
    ("item-pendente", item::item_pendente),
    #[cfg(any(test, feature = "scenes"))]
    ("item-longo", item::item_longo),
    #[cfg(any(test, feature = "scenes"))]
    ("item-historico", item::item_historico),
    #[cfg(any(test, feature = "scenes"))]
    ("item-mover", item::item_mover),
    #[cfg(any(test, feature = "scenes"))]
    ("item-nao-concluida", item::item_nao_concluida),
    #[cfg(any(test, feature = "scenes"))]
    ("item-concluida-agora", item::item_concluida_agora),
    // O item movido (o original) e a cópia no projeto novo.
    #[cfg(any(test, feature = "scenes"))]
    ("item-movida", item::item_movida),
    #[cfg(any(test, feature = "scenes"))]
    ("item-copia-movida", item::item_copia_movida),
    #[cfg(any(test, feature = "scenes"))]
    ("item-movimento-desfeito", item::item_movimento_desfeito),
    // O histórico visto no ano seguinte: a data de cada passo leva o ano.
    #[cfg(any(test, feature = "scenes"))]
    (
        "item-historico-ano-que-vem",
        item::item_historico_ano_que_vem,
    ),
    #[cfg(any(test, feature = "scenes"))]
    ("ligar-desmarcado", ligar_desmarcado),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-falhas-10", novo_projeto_falhas_10),
    #[cfg(any(test, feature = "scenes"))]
    ("ligar-sumido", ligar_sumido),
    #[cfg(any(test, feature = "scenes"))]
    ("novo-projeto-mesmo-nome", novo_projeto_mesmo_nome),
];

#[cfg(any(test, feature = "scenes"))]
mod item;

#[cfg(any(test, feature = "scenes"))]
/// A página de `id` já lida, sobre as notas de exemplo.
fn pagina(s: &mut State, notes: &crate::sample::Notes, id: Option<ibid_core::ids::EntityId>) {
    use crate::screens::project::ProjectScreen;
    let mut p = ProjectScreen::new(id, String::new());
    p.page = id.map(|id| crate::sample::page(notes, id));
    p.answered = true;
    s.chat = notes.chat();
    s.screen = Screen::Project(Box::new(p));
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/01`, terceira tela sem a seção do GitHub: criado a partir de um repositório, sem item.
fn projeto_vazio(s: &mut State) {
    let (notes, id) = crate::sample::portal();
    pagina(s, &notes, Some(id));
}

#[cfg(any(test, feature = "scenes"))]
/// Um projeto criado à mão em 02/12, sem repositório e sem item.
fn projeto_a_mao_vazio(s: &mut State) {
    let (notes, id) = crate::sample::by_hand();
    pagina(s, &notes, Some(id));
}

#[cfg(any(test, feature = "scenes"))]
/// A página de `projeto/01` lida, com as issues e PRs lidos às 13h08 (há 12 minutos).
fn pagina_do_site(s: &mut State, notes: &crate::sample::Notes, id: ibid_core::ids::EntityId) {
    pagina(s, notes, Some(id));
    let now = ibid_core::ports::Clock::now(notes.clock());
    s.chat.shell.wall = now;
    s.chat.shell.now = now;
    s.chat.shell.host = crate::health::HostHealth::Read {
        at: now - chrono::Duration::minutes(12),
    };
}

#[cfg(any(test, feature = "scenes"))]
/// A página do projeto aberta.
fn pagina_mut(s: &mut State) -> &mut crate::screens::project::ProjectScreen {
    match &mut s.screen {
        Screen::Project(p) => p,
        _ => panic!("a cena abre uma página de projeto"),
    }
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/01`, primeira tela: no topo, com a primeira tarefa escolhida pelo teclado.
fn projeto(s: &mut State) {
    let (notes, id) = crate::sample::project_01();
    pagina_do_site(s, &notes, id);
    let p = pagina_mut(s);
    let rows = crate::screens::project::rows(p);
    p.selected = rows.get(5).cloned();
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/01`, segunda tela: rolada até as issues e PRs.
fn projeto_issues(s: &mut State) {
    projeto(s);
    let p = pagina_mut(s);
    p.selected = None;
    p.reveal = Some("section-host".into());
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/01`, quarta tela: o projeto sem repositório ligado, sem a seção do GitHub.
fn projeto_a_mao(s: &mut State) {
    let (notes, id) = crate::sample::project_by_hand();
    pagina_do_site(s, &notes, id);
    s.chat.shell.host = crate::health::HostHealth::NoRepos;
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/02`, a folha: o que não vale mais aberto nas decisões e nas tarefas, as tarefas
/// inteiras, a leitura que não deu (a lista fica), uma issue aberta com os itens que a citam e a
/// linha do resultado da nota escrita aqui.
fn projeto_estados(s: &mut State) {
    use ibid_core::model::ClaimKind;
    projeto(s);
    let wall = s.chat.shell.wall;
    s.chat.shell.host = crate::health::HostHealth::Failed {
        failed: vec![(
            crate::sample::REPO.parse().expect("repositório"),
            ibid_core::ports::HostError::Timeout,
        )],
        of: 2,
        last: Some(wall - chrono::Duration::minutes(12)),
    };
    s.chat.shell.host_failed_at = Some(wall);
    let sent = s
        .chat
        .stream
        .cards
        .iter()
        .find(|c| c.message.text == "sai do ar só depois")
        .map(|c| c.message.id);
    let p = pagina_mut(s);
    p.past_open.extend([ClaimKind::Decision, ClaimKind::Task]);
    p.shown
        .insert(ClaimKind::Task, ibid_core::project_page::SECTION_STEP);
    p.host_open = Some(
        format!("{}#41", crate::sample::REPO)
            .parse()
            .expect("issue"),
    );
    p.sent_here = sent;
    p.selected = None;
}

#[cfg(any(test, feature = "scenes"))]
/// A linha da nota enviada na página do site, há 12 s organizando, com «Cancelar» apertado.
fn projeto_cancelando(s: &mut State) {
    projeto(s);
    let id = s
        .chat
        .stream
        .cards
        .iter_mut()
        .find(|c| c.message.text == "sai do ar só depois")
        .map(|c| {
            c.state = ibid_core::model::MessageState::Waiting;
            c.message.id
        })
        .expect("a nota");
    let at = s.chat.shell.clock - 12.0;
    s.chat.stream.started.insert(id, at);
    s.chat.stream.cancelling.insert(id);
    let p = pagina_mut(s);
    p.sent_here = Some(id);
    p.selected = None;
}

#[cfg(any(test, feature = "scenes"))]
/// "Notas sem projeto" antes de a primeira nota cair nela: a barra lateral sem contagem nela.
fn sem_projeto(s: &mut State) {
    let notes = crate::sample::Notes::new();
    notes.project("notas");
    notes.project("api");
    pagina(s, &notes, None);
}

#[cfg(any(test, feature = "scenes"))]
/// A pessoa fechou a janela com uma nota ainda sendo guardada: no lugar da dica, o aviso.
fn fechando(s: &mut State) {
    padrao(s);
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        chat.shell.closing = true;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board 10, primeira tela: na janela estreita, a barra lateral aberta por cima do chat, lendo o
/// GitHub. Na larga, o board 01.
fn barra_aberta(s: &mut State) {
    com_github(s, crate::health::HostHealth::Reading);
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        chat.shell.drawer = true;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Três repositórios renomeados: o rodapé com a primeira frase e «e mais 2 repositórios», na
/// barra aberta da janela estreita.
fn barra_aberta_renomeados(s: &mut State) {
    padrao(s);
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        let (host, linked) = crate::sample::renamed(3);
        chat.shell.host = host;
        chat.composer.source.linked.extend(linked);
        chat.shell.wall = utc("2026-12-18T17:20:00Z");
        chat.shell.drawer = true;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// A lista de `#` com três repositórios renomeados: a nota com todas as frases, com teto.
fn campo_renomeados(s: &mut State) {
    com_campo(s, "rever o #");
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        let (host, linked) = crate::sample::renamed(3);
        chat.shell.host = host;
        chat.composer.source.linked.extend(linked);
        chat.shell.wall = utc("2026-12-18T17:20:00Z");
        chat.composer.popup = None;
        crate::view::composer::sync_popup(chat, None);
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board 10, terceira tela: aberta sobre a faixa do Claude Code deslogado.
fn barra_aberta_faixa(s: &mut State) {
    deslogado(s);
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        chat.shell.host = crate::health::HostHealth::Reading;
        chat.shell.drawer = true;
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
    chat.shell.host = host;
    chat.shell.wall = utc("2026-12-18T17:20:00Z");
    // O repositório da cooperativa ligado ao projeto dele: os comandos de renomear o nomeiam.
    chat.composer.source.linked = vec![(
        crate::sample::REPO.parse().expect("repositório de exemplo"),
        crate::sample::SITE.into(),
    )];
    s.screen = Screen::Chat;
    s.chat = chat;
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
    chat.shell.health = crate::health::ProviderHealth::NotConfigured;
    chat.shell.queued = true;
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, faixa: o Claude Code deslogado.
fn deslogado(s: &mut State) {
    let mut chat = crate::sample::board_01().chat();
    chat.shell.health = crate::health::ProviderHealth::LoggedOut {
        since: utc("2026-12-18T17:20:00Z"),
    };
    chat.shell.provider = Some("claude".into());
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// A faixa de quando o modelo não responde e não se sabe por quê: duas notas na fila.
fn sem_resposta(s: &mut State) {
    let mut chat = crate::sample::offline();
    chat.shell.health = crate::health::ProviderHealth::NoAnswer {
        since: utc("2026-12-18T17:20:00Z"),
    };
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// A faixa do Claude Code configurado e fora deste computador.
fn sem_programa(s: &mut State) {
    let mut chat = crate::sample::board_01().chat();
    chat.shell.health = crate::health::ProviderHealth::Missing {
        provider: "claude".into(),
    };
    chat.shell.queued = true;
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// Board 04: sem rede, duas notas na fila e o GitHub lido às 14h18.
fn sem_rede(s: &mut State) {
    let mut chat = crate::sample::offline();
    chat.shell.host = crate::sample::failed_read(
        ibid_core::ports::HostError::Offline,
        Some(utc("2026-12-18T17:18:00Z")),
    );
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// A issue 14 fechou: as duas notas que a citam levam a etiqueta.
fn vencida(s: &mut State) {
    let mut chat = crate::sample::closed_issue().0;
    chat.shell.host = crate::health::HostHealth::Read {
        at: chat.shell.wall,
    };
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "# com o GitHub fora do ar".
fn campo_github_fora(s: &mut State) {
    com_campo(s, "rever o #");
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        chat.composer.source.projects.truncate(2);
        chat.shell.host = crate::sample::failed_read(
            ibid_core::ports::HostError::Offline,
            Some(utc("2026-12-18T17:18:00Z")),
        );
        chat.shell.wall = utc("2026-12-18T17:20:00Z");
        chat.composer.popup = None;
        crate::view::composer::sync_popup(chat, None);
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Boards 01 e 08: o cartão de pergunta com as opções, "Responder com texto" e "Descartar".
fn pergunta(s: &mut State) {
    s.screen = Screen::Chat;
    s.chat = crate::sample::asking().0.chat();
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
    chat.composer.field.focused = false;
    chat.stream
        .drafts
        .insert(id, crate::state::Answering { field, open: true });
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Você desfez": o cartão apagado, quando, o que voltou a valer e "Refazer".
fn desfeita(s: &mut State) {
    let (notes, _, new) = crate::sample::replaced(false);
    notes.undo(new);
    s.screen = Screen::Chat;
    s.chat = notes.chat();
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Você tentou desfazer e não deu": a tarefa aberta com "Não desfeita".
fn nao_desfeita(s: &mut State) {
    use ibid_core::state::Standing;
    let (notes, task, _) = crate::sample::concluded();
    let mut chat = notes.chat();
    chat.stream.expanded.insert(task);
    let by = chat
        .stream
        .cards
        .iter()
        .find(|c| c.message.id == task)
        .and_then(|c| match c.lines[0].standing {
            Standing::ConcludedBy(by) => Some(by),
            _ => None,
        });
    if let Some(by) = by {
        chat.stream.card_errors.insert(
            task,
            (
                crate::worker::Job::Undo(task),
                crate::worker::JobError::Undo(ibid_core::usecases::UndoError::Blocked { by }),
            ),
        );
    }
    s.screen = Screen::Chat;
    s.chat = chat;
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
    s.screen = Screen::Chat;
    s.chat = notes.chat();
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Apagar de verdade": o diálogo da nota com a imagem e os 2 itens.
fn apagar(s: &mut State) {
    let (notes, _, new) = crate::sample::replaced(true);
    let preview = pollster::block_on(ibid_core::usecases::purge_preview(notes.store(), new)).ok();
    let mut chat = notes.chat();
    chat.stream.purge = Some(crate::state::PurgeDialog {
        id: new,
        preview,
        error: None,
    });
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Com imagens anexadas" e "Arquivo que não é imagem": duas miniaturas e o PDF recusado.
fn campo_imagens(s: &mut State) {
    use crate::attach::{Attached, Pending, Refused, Why};
    com_campo(s, "print do erro");
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        for (id, (w, h)) in [(1, (1280, 800)), (2, (640, 960))] {
            let png = crate::sample::print_png(w, h);
            chat.composer.attached.push(Attached {
                id,
                thumb: crate::attach::thumb(&png),
                image: Pending {
                    mime: "image/png",
                    bytes: std::sync::Arc::new(png),
                    name: Some(format!("print do erro às 14h ({id}).png")),
                },
            });
        }
        chat.composer.next_attached = 2;
        chat.composer.refused = Some(Refused {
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
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        chat.composer.dropping = true;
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
    for a in chat
        .stream
        .cards
        .iter()
        .flat_map(|c| &c.message.attachments)
    {
        chat.stream.thumbs.insert(a.sha256.clone(), thumb.clone());
    }
    chat.stream.images_not_read.insert(id);
    s.screen = Screen::Chat;
    s.chat = chat;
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
    chat.stream
        .took
        .insert(done, std::time::Duration::from_secs(4));
    chat.stream.started.insert(slow, -12.0);
    chat.stream.started.insert(busy, -3.0);
    chat.shell.queued = true;
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// O board 01 com `texto` no campo, o cursor no fim e a lista de exemplo.
fn com_campo(s: &mut State, texto: &str) {
    let mut chat = crate::sample::board_01().chat();
    chat.composer.source = crate::sample::mentions();
    chat.composer.field = rune::TextEdit::new(texto).rich();
    chat.composer.field.set_caret(texto.len());
    chat.composer.field.focused = true;
    crate::view::composer::sync_popup(&mut chat, None);
    s.screen = Screen::Chat;
    s.chat = chat;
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
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        chat.composer.source.projects.truncate(2);
        chat.composer.popup = None;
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
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        let f = &mut chat.composer.field;
        f.insert_pill(format!("@{MARIA}"), &format!("@{MARIA}"));
        f.insert(":\n- lançamento em março no ");
        f.insert_pill(format!("#{SITE}"), &format!("#{SITE}"));
        f.insert("\n- formulário antigo fica no ar até lá");
        chat.composer.popup = None;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Parte do board 07: texto longo cortado, os 12 itens abertos com 3 e a substituída.
fn estados(s: &mut State) {
    let mut chat = crate::sample::sheet_07().chat();
    let ata = chat
        .stream
        .cards
        .iter()
        .find(|c| c.lines.len() == 12)
        .map(|c| c.message.id);
    chat.stream.expanded.extend(ata);
    s.screen = Screen::Chat;
    s.chat = chat;
}

fn vazio(s: &mut State) {
    s.screen = Screen::Chat;
    s.chat = Chat {
        shell: Shell {
            loaded: true,
            ..Default::default()
        },
        ..Default::default()
    };
}

#[cfg(any(test, feature = "scenes"))]
/// Board 01, das notas de exemplo em memória.
fn padrao(s: &mut State) {
    s.screen = Screen::Chat;
    s.chat = crate::sample::board_01().chat();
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

#[cfg(any(test, feature = "scenes"))]
/// Os ajustes lidos sobre o chat de `chat`, com os programas de `claude`.
fn com_ajustes(s: &mut State, chat: Chat, claude: bool) {
    let wall = chat.shell.wall;
    s.chat = chat;
    s.settings.data = Some(crate::sample::settings_data(wall));
    s.settings.installed = Some(crate::sample::programs(claude));
    crate::screens::settings::landed_guidance(s);
}

#[cfg(any(test, feature = "scenes"))]
/// Board `ajustes/01`: as quatro seções, com um repositório que não respondeu.
fn ajustes(s: &mut State) {
    let mut chat = crate::sample::board_01().chat();
    let wall = chat.shell.wall;
    chat.shell.host = crate::health::HostHealth::Failed {
        failed: vec![(
            "cooperativa-sul/relatorios-conselho"
                .parse()
                .expect("repositório"),
            ibid_core::ports::HostError::Timeout,
        )],
        of: 4,
        last: Some(wall - chrono::Duration::minutes(252)),
    };
    chat.shell.host_failed_at = Some(wall - chrono::Duration::minutes(180));
    com_ajustes(s, chat, true);
    s.db = Some(crate::sample::DB_PATH.into());
    s.screen = Screen::Settings(Box::default());
}

#[cfg(any(test, feature = "scenes"))]
/// Board `ajustes/02`: nenhum programa que o ibid usa nesta máquina, nenhum escolhido.
fn ajustes_nenhum_programa(s: &mut State) {
    ajustes(s);
    s.chat.shell.health = crate::health::ProviderHealth::NotConfigured;
    s.settings.installed = Some(crate::sample::programs(false));
    if let Some(d) = &mut s.settings.data {
        d.provider = None;
        d.model = None;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// As orientações, com o texto mudado e ainda não guardado.
fn ajustes_orientacoes_mudou(s: &mut State) {
    ajustes(s);
    let g = &mut s.settings.guidance;
    let text = format!(
        "{}\n5. Reunião com a diretoria é sempre fato, não decisão, até alguém confirmar.",
        ibid_core::prompt::DEFAULT_GUIDANCE
    );
    g.field = rune::TextEdit::new(text);
    g.status = crate::state::GuidanceStatus::Changed;
}

#[cfg(any(test, feature = "scenes"))]
fn ajustes_orientacoes_guardado(s: &mut State) {
    ajustes_orientacoes_mudou(s);
    let g = &mut s.settings.guidance;
    g.saved = Some(g.field.text.clone());
    g.status = crate::state::GuidanceStatus::SavedNow;
}

#[cfg(any(test, feature = "scenes"))]
fn ajustes_orientacoes_falhou(s: &mut State) {
    ajustes_orientacoes_mudou(s);
    s.settings.guidance.status = crate::state::GuidanceStatus::NotSaved;
}

#[cfg(any(test, feature = "scenes"))]
fn ajustes_sem_gh(s: &mut State) {
    ajustes(s);
    s.chat.shell.host = crate::health::HostHealth::NoGh;
}

#[cfg(any(test, feature = "scenes"))]
fn ajustes_sem_conta(s: &mut State) {
    ajustes(s);
    s.chat.shell.host = crate::sample::failed_read(ibid_core::ports::HostError::Unavailable, None);
}

#[cfg(any(test, feature = "scenes"))]
/// O comando do login copiado: o botão diz «Copiado» (por dois segundos, no app).
fn ajustes_copiado(s: &mut State) {
    ajustes_sem_conta(s);
    s.copied = Some(crate::clip::Copied {
        key: "gh-login".into(),
        ok: true,
        until: s.chat.shell.clock + 3600.0,
    });
}

#[cfg(any(test, feature = "scenes"))]
/// Os ajustes recém-abertos: o banco ainda não respondeu e os programas estão sendo procurados.
fn ajustes_carregando(s: &mut State) {
    ajustes_procurando(s);
    s.settings.data = None;
    s.settings.guidance = Default::default();
}

#[cfg(any(test, feature = "scenes"))]
/// Os ajustes lidos (Claude Code e Sonnet guardados) enquanto os programas são procurados.
fn ajustes_procurando(s: &mut State) {
    ajustes(s);
    s.settings.installed = None;
    s.settings.looking = true;
}

#[cfg(any(test, feature = "scenes"))]
/// Board `chat/09`, segunda metade: o menu de modelos aberto no campo.
fn modelo_menu(s: &mut State) {
    s.screen = Screen::Chat;
    com_ajustes(s, crate::sample::board_01().chat(), true);
    s.settings.model_menu = Some(crate::screens::settings::MenuFrom::Field);
}

#[cfg(any(test, feature = "scenes"))]
/// O menu aberto com uma nota sendo organizada: a troca vale para a próxima.
fn modelo_menu_organizando(s: &mut State) {
    organizando(s);
    let chat = std::mem::take(&mut s.chat);
    com_ajustes(s, chat, true);
    s.settings.model_menu = Some(crate::screens::settings::MenuFrom::Field);
}

#[cfg(any(test, feature = "scenes"))]
/// Sem programa escolhido: o botão diz «Escolher modelo» e o menu aponta os ajustes.
fn modelo_sem_programa(s: &mut State) {
    sem_modelo(s);
    let chat = std::mem::take(&mut s.chat);
    com_ajustes(s, chat, false);
    if let Some(d) = &mut s.settings.data {
        d.provider = None;
        d.model = None;
    }
    s.settings.model_menu = Some(crate::screens::settings::MenuFrom::Field);
}

#[cfg(any(test, feature = "scenes"))]
/// Board `chat/11`: o Claude Code achado e escolhido na primeira abertura.
fn primeira_abertura(s: &mut State) {
    vazio(s);
    let chat = std::mem::take(&mut s.chat);
    com_ajustes(s, chat, true);
    s.settings.first_run = Some(crate::state::FirstRun::Chosen {
        provider: "claude".into(),
        model: "sonnet".into(),
    });
}

#[cfg(any(test, feature = "scenes"))]
/// Board `chat/11`: nenhum programa que o ibid usa nesta máquina.
fn primeira_abertura_nenhum(s: &mut State) {
    vazio(s);
    let chat = std::mem::take(&mut s.chat);
    com_ajustes(s, chat, false);
    if let Some(d) = &mut s.settings.data {
        d.provider = None;
        d.model = None;
    }
    s.chat.shell.health = crate::health::ProviderHealth::NotConfigured;
    s.settings.first_run = Some(crate::state::FirstRun::NoneInstalled);
}

#[cfg(any(test, feature = "scenes"))]
/// O rodapé sem rede quando issues e PRs nunca foram lidos.
fn rodape_sem_rede(s: &mut State) {
    sem_rede(s);
    s.chat.shell.host = crate::sample::failed_read(ibid_core::ports::HostError::Offline, None);
}

#[cfg(any(test, feature = "scenes"))]
/// Board 08: a nota com o modelo há 12 s, com «Cancelar», e outra na fila, sem ele. Devolve as
/// notas e a que está com o modelo.
fn com_o_modelo(s: &mut State) -> (crate::sample::Notes, ibid_core::ids::MessageId) {
    use crate::sample::{Notes, item, reply};
    let notes = Notes::new();
    notes.project("notas");
    notes.at("2026-12-19T13:40:00Z");
    notes.note(
        "o login voltou, pr 19 resolveu #notas",
        Some(Ok(reply(
            &[item("fact", "O login voltou com o PR 19", &["notas"])],
            &[],
            None,
        ))),
    );
    notes.at("2026-12-19T14:05:00Z");
    let slow = notes.note(
        "o cache do build quebrou de novo, terceira vez na semana. a @\"Maria Fernanda de Albuquerque Santos\" acha que é o runner novo",
        None,
    );
    notes.at("2026-12-19T14:06:00Z");
    notes.note("lembrar de renovar o domínio", None);
    let mut chat = notes.chat();
    chat.stream.started.insert(slow, -12.0);
    s.screen = Screen::Chat;
    s.chat = chat;
    (notes, slow)
}

#[cfg(any(test, feature = "scenes"))]
fn ainda_organizando(s: &mut State) {
    com_o_modelo(s);
}

#[cfg(any(test, feature = "scenes"))]
/// «Cancelar» apertado: «Cancelando…» e o botão desligado, no mesmo tamanho.
fn cancelando(s: &mut State) {
    let (_, slow) = com_o_modelo(s);
    s.chat.stream.cancelling.insert(slow);
}

#[cfg(any(test, feature = "scenes"))]
/// Cancelada: «Não organizada», «você cancelou» e «Organizar».
fn cancelada(s: &mut State) {
    let (notes, slow) = com_o_modelo(s);
    pollster::block_on(ibid_core::usecases::mark_cancelled(
        notes.store(),
        notes.clock(),
        slow,
    ))
    .expect("cancelar exemplo");
    let mut chat = notes.chat();
    chat.stream.started.clear();
    s.chat = chat;
}

/// As cenas da busca (`--snap --scene busca…`): a página do site com a busca aberta por cima.
#[cfg(any(test, feature = "scenes"))]
pub(crate) mod busca {
    use ibid_core::ids::EntityId;
    use ibid_core::palette::Found;
    use rune::TextEdit;

    use crate::sample::{Item, Notes, SITE, item, page, project_id, reply};
    use crate::screens::palette::Palette;
    use crate::screens::palette::sample::{MARIA, found, notes};
    use crate::screens::project::ProjectScreen;
    use crate::state::{Recent, Screen, State};

    /// A página de `SITE` já lida, com a busca aberta em `text` (e na pessoa), com a resposta.
    fn open_on(s: &mut State, n: &Notes, text: &str, person: Option<(EntityId, String)>) {
        let id = project_id(n, SITE);
        let mut p = ProjectScreen::new(Some(id), String::new());
        p.page = Some(page(n, id));
        p.answered = true;
        s.chat = n.chat();
        s.screen = Screen::Project(Box::new(p));
        let found: Option<Found> = (!text.is_empty() || person.is_some())
            .then(|| found(n, text, person.as_ref().map(|(_, name)| name.as_str())));
        let mut field = TextEdit::new(text);
        field.focused = true;
        field.focus = text.len();
        field.anchor = text.len();
        s.palette = Some(Palette {
            field,
            person,
            found,
            found_for: text.into(),
            asked: None,
            selected: 0,
            back_to: None,
            failed: false,
        });
    }

    /// Board `busca/01`, primeira tela: «mar» na página do site.
    pub(crate) fn busca(s: &mut State) {
        let (n, _) = notes();
        open_on(s, &n, "mar", None);
    }

    /// Segunda tela: o campo vazio, com recentes e «Ir para».
    pub(crate) fn busca_vazia(s: &mut State) {
        let (n, _) = notes();
        open_on(s, &n, "", None);
        let f = found(&n, "mar", None);
        let line = |text: &str| {
            let l = f.items.iter().find(|l| l.claim.text.starts_with(text));
            let l = l.expect("o item de exemplo");
            Recent::Item(Box::new(l.clone()))
        };
        let maria = f.people.iter().find(|(e, _)| e.name == MARIA);
        let maria = maria.expect("a pessoa de exemplo").0.id;
        s.recent = vec![
            Recent::Project(project_id(&n, SITE), SITE.into()),
            line("Marcar a reunião"),
            Recent::Person(maria, MARIA.into()),
            Recent::Project(
                project_id(&n, crate::sample::RELATORIOS),
                crate::sample::RELATORIOS.into(),
            ),
            line("Lançamento passa"),
        ];
    }

    /// A folha: nada encontrado.
    pub(crate) fn busca_nada(s: &mut State) {
        let (n, _) = notes();
        open_on(s, &n, "orçamento hostgator", None);
    }

    /// A folha: muitos resultados (mais que a leitura alcança), a lista rola e o pé conta.
    pub(crate) fn busca_muitos(s: &mut State) {
        let (n, _) = notes();
        let texts = [
            "Menu principal do site com no máximo cinco entradas",
            "Configurar o redirecionamento do site antigo do WordPress",
            "O site antigo recebe 40 inscrições por mês",
            "Versão do site em espanhol para as filiais da fronteira",
            "Tirar o site antigo do Google depois do lançamento",
            "O certificado do site vence em 02/02",
            "Pedir à agência os arquivos do site antigo",
        ];
        for i in 0..ibid_core::palette::PALETTE_SCAN + 5 {
            let text = match i {
                i if i < texts.len() => texts[i].to_owned(),
                i => format!("{} ({})", texts[i % texts.len()], i / texts.len()),
            };
            n.note(
                &format!("#{SITE} {text}"),
                Some(Ok(reply(&[item("fact", &text, &[SITE])], &[], None))),
            );
        }
        open_on(s, &n, "site", None);
    }

    /// A folha: a pessoa como filtro.
    pub(crate) fn busca_pessoa(s: &mut State) {
        let (n, _) = notes();
        let maria = found(&n, "mar", None)
            .people
            .into_iter()
            .find(|(e, _)| e.name == MARIA)
            .expect("a pessoa de exemplo")
            .0
            .id;
        open_on(s, &n, "", Some((maria, MARIA.into())));
    }

    /// A folha: itens que não valem mais (desfeito, pendente, substituído, concluído) depois
    /// dos que valem, e um possivelmente vencido.
    pub(crate) fn busca_nao_valem(s: &mut State) {
        use ibid_core::host::{HostItemKind, HostState};
        let (n, launch) = notes();
        n.at("2026-12-18T17:10:00Z");
        let undone = n.note(
            &format!("#{SITE} pedir o orçamento de março à gráfica"),
            Some(Ok(reply(
                &[item(
                    "task",
                    "Pedir o orçamento de março à gráfica",
                    &[SITE],
                )],
                &[],
                None,
            ))),
        );
        n.undo(undone);
        n.at("2026-12-18T17:12:00Z");
        n.note(
            &format!("#{SITE} a assembleia de março muda de lugar"),
            Some(Ok(reply(
                &[Item {
                    pending: true,
                    ..item("decision", "A assembleia de março muda de lugar", &[SITE])
                }],
                &[],
                Some(("Muda para onde?", &["Salão da sede", "Auditório"])),
            ))),
        );
        n.at("2026-12-18T17:20:00Z");
        open_on(s, &n, "março", None);
        let mut pr = crate::sample::host_item(
            &format!("{}#43", crate::sample::REPO),
            HostItemKind::PullRequest,
            "Lançamento em março",
        );
        pr.state = HostState::Closed;
        s.chat.shell.stale = vec![(pr, vec![launch])];
    }
}

#[cfg(any(test, feature = "scenes"))]
/// A linha de texto `text` das notas carregadas, com a mensagem dela.
fn linha(chat: &Chat, text: &str) -> ibid_core::card::CardLine {
    chat.stream
        .cards
        .iter()
        .flat_map(|c| &c.lines)
        .rfind(|l| l.claim.text == text)
        .cloned()
        .expect("o item de exemplo")
}

#[cfg(any(test, feature = "scenes"))]
const DOMINIO: &str = "Renovar o domínio da cooperativa no registro.br";

#[cfg(any(test, feature = "scenes"))]
const DOIS: &str = "Autenticação via gh CLI";

#[cfg(any(test, feature = "scenes"))]
/// Board 09: a lista aberta sobre o item `text` das notas, com `filter` escrito. No item em dois
/// projetos, `from`: o projeto escolhido e se a lista já está no segundo passo.
fn com_lista(
    s: &mut State,
    notes: &crate::sample::Notes,
    text: &str,
    filter: &str,
    from: Option<(&str, bool)>,
) {
    use crate::screens::picker::{self, Step};
    let mut chat = notes.chat();
    // O item em dois projetos é de uma nota antiga: o cartão dela aberto.
    if let (Some(first), Some(_)) = (chat.stream.cards.first().map(|c| c.message.id), from) {
        chat.stream.expanded.insert(first);
    }
    let line = linha(&chat, text);
    let mut p = picker::new(&line, &picker::link_key(line.claim.id, line.claim.message))
        .expect("o item tem projeto");
    if let Some((name, second)) = from {
        let i = line.projects.iter().position(|n| n == name).unwrap_or(0);
        p.selected = i;
        if second {
            p.step = Step::To {
                from: (line.project_ids[i], line.projects[i].clone()),
            };
        }
    }
    if !matches!(p.step, Step::From { .. }) {
        p.filter = rune::TextEdit::new(filter);
        p.filter.focused = true;
        p.selected = picker::first_open(&picker::rows(&p, &chat.shell, &crate::i18n::T(s.lang)));
    }
    s.screen = Screen::Chat;
    s.chat = chat;
    s.picker = Some(p);
}

#[cfg(any(test, feature = "scenes"))]
fn mover(s: &mut State) {
    com_lista(s, &crate::sample::board_09(), DOMINIO, "", None);
}

#[cfg(any(test, feature = "scenes"))]
/// Digitar filtra: «site» deixa duas linhas, a primeira escolhida.
fn mover_filtro(s: &mut State) {
    com_lista(s, &crate::sample::board_09(), DOMINIO, "site", None);
}

#[cfg(any(test, feature = "scenes"))]
/// Nada casa com «relat»: a nota e «Criar o projeto».
fn mover_criar(s: &mut State) {
    com_lista(s, &crate::sample::board_09(), DOMINIO, "relat", None);
}

#[cfg(any(test, feature = "scenes"))]
/// Muitos projetos: a lista rola embaixo do filtro.
fn mover_muitos(s: &mut State) {
    let notes = crate::sample::board_09();
    for p in [
        "app-associados-android",
        "dotfiles",
        "onboarding-cooperados",
        "relatorios-trimestrais-diretoria",
        "água viva",
    ] {
        notes.project(p);
    }
    com_lista(s, &notes, DOMINIO, "", None);
}

#[cfg(any(test, feature = "scenes"))]
/// O item em notas e api, passo 1: de qual sai (api escolhida, como no board).
fn mover_dois_1(s: &mut State) {
    com_lista(
        s,
        &crate::sample::board_09(),
        DOIS,
        "",
        Some(("api", false)),
    );
}

#[cfg(any(test, feature = "scenes"))]
/// Passo 2: sai de api e vai para; notas «já está aqui».
fn mover_dois_2(s: &mut State) {
    com_lista(s, &crate::sample::board_09(), DOIS, "", Some(("api", true)));
}

#[cfg(any(test, feature = "scenes"))]
/// Movido para api: a linha diz o projeto novo e «Desfazer» fica no lugar do link.
fn movido(s: &mut State) {
    let notes = crate::sample::board_09();
    let line = linha(&notes.chat(), DOMINIO);
    let api = crate::sample::project_id(&notes, "api");
    let now = pollster::block_on(ibid_core::usecases::move_claim(
        notes.store(),
        notes.clock(),
        line.claim.id,
        line.project_ids[0],
        api,
    ))
    .expect("mover exemplo");
    s.screen = Screen::Chat;
    s.chat = notes.chat();
    s.moved = Some(crate::screens::picker::Moved {
        was: line.claim.id,
        now,
        until: crate::screens::picker::UNDO_FOR,
        what: crate::screens::picker::Took::Move,
    });
}

#[cfg(any(test, feature = "scenes"))]
/// Movido para api e de volta para «Notas sem projeto», e depois a nota desfeita: cada item
/// aparece uma vez no cartão desfeito.
fn desfeita_depois_de_mover(s: &mut State) {
    use ibid_core::usecases::{inbox_id, move_claim};
    use pollster::block_on;
    let notes = crate::sample::board_09();
    let line = linha(&notes.chat(), DOMINIO);
    let api = crate::sample::project_id(&notes, "api");
    let inbox = block_on(inbox_id(notes.store()))
        .unwrap()
        .expect("o reservado");
    let st = notes.store();
    let copy = block_on(move_claim(st, notes.clock(), line.claim.id, inbox, api)).expect("ida");
    notes.clock().advance(1);
    block_on(move_claim(st, notes.clock(), copy, api, inbox)).expect("volta");
    notes.undo(line.claim.message);
    s.screen = Screen::Chat;
    s.chat = notes.chat();
}

#[cfg(any(test, feature = "scenes"))]
/// Não deu para mover: o item continua onde estava, com «Tentar de novo».
fn nao_movido(s: &mut State) {
    use crate::worker::{Job, JobError, MoveTo};
    let notes = crate::sample::board_09();
    let mut chat = notes.chat();
    let line = linha(&chat, DOMINIO);
    chat.stream.card_errors.insert(
        line.claim.message,
        (
            Job::Move {
                claim: line.claim.id,
                from: line.project_ids[0],
                to: MoveTo::Project(crate::sample::project_id(&notes, "api")),
            },
            JobError::Move(ibid_core::usecases::MoveError::Store(
                ibid_core::ports::StoreError::Backend("ocupado".into()),
            )),
        ),
    );
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// `novo-projeto/01`, segunda tela: «Criar à mão» com um nome digitado, sobre o chat do board 01.
fn novo_projeto_com(s: &mut State, name: &str) {
    use crate::screens::new_project::{NewProject, Purpose, name_edited};
    s.screen = Screen::Chat;
    s.chat = crate::sample::board_01().chat();
    let mut n = NewProject::new(Purpose::Create, None);
    n.name = rune::TextEdit::new(name);
    n.name.focused = true;
    s.new_project = Some(n);
    name_edited(s);
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto(s: &mut State) {
    novo_projeto_com(s, "orçamento da sede nova");
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_nome_errado(s: &mut State) {
    novo_projeto_com(s, "#sede");
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_existe(s: &mut State) {
    novo_projeto_com(s, "Api");
}

#[cfg(any(test, feature = "scenes"))]
/// O diálogo no segundo jeito, com a lista em `repos`.
fn novo_projeto_lista(s: &mut State, repos: crate::screens::new_project::Repos) {
    use crate::screens::new_project::{NewProject, Purpose, Way};
    s.screen = Screen::Chat;
    s.chat = crate::sample::board_01().chat();
    let mut n = NewProject::new(Purpose::Create, None);
    n.way = Way::FromRepos;
    n.filter.focused = true;
    n.repos = Some(repos);
    s.new_project = Some(n);
}

#[cfg(any(test, feature = "scenes"))]
fn api_id(s: &State) -> Option<ibid_core::ids::EntityId> {
    s.chat
        .shell
        .projects
        .iter()
        .find(|p| p.name == "api")
        .map(|p| p.id)
}

#[cfg(any(test, feature = "scenes"))]
/// `novo-projeto/01`, primeira tela: a lista de 81 com três escolhidos.
fn novo_projeto_github(s: &mut State) {
    use crate::screens::new_project::Repos;
    novo_projeto_lista(s, Repos::Asking(0));
    let rows = crate::sample::repo_rows(api_id(s));
    let n = s.new_project.as_mut().expect("o diálogo");
    n.marked = [1, 4, 6].iter().map(|&i| rows[i].repo.clone()).collect();
    n.selected = 4;
    n.repos = Some(Repos::Listed(rows));
}

#[cfg(any(test, feature = "scenes"))]
/// Filtrando, com os escolhidos guardados.
fn novo_projeto_escolhidos(s: &mut State) {
    novo_projeto_github(s);
    let n = s.new_project.as_mut().expect("o diálogo");
    n.marked.push(
        "cooperativa-sul-filiais/emissor-nfe-pelotas"
            .parse()
            .expect("repositório"),
    );
    n.filter = rune::TextEdit::new("filiais");
    n.filter.focused = true;
    n.selected = 0;
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_lendo(s: &mut State) {
    novo_projeto_lista(s, crate::screens::new_project::Repos::Asking(0));
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_sem_gh(s: &mut State) {
    novo_projeto_lista(s, crate::screens::new_project::Repos::NoGh);
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_sem_conta(s: &mut State) {
    novo_projeto_lista(s, crate::screens::new_project::Repos::NoAccount);
}

#[cfg(any(test, feature = "scenes"))]
/// O GitHub não respondeu às 14h20.
fn novo_projeto_falhou(s: &mut State) {
    novo_projeto_lista(s, crate::screens::new_project::Repos::Asking(0));
    // 14h20 no fuso das notas.
    let at = "2026-12-18T17:20:00Z".parse().expect("hora");
    s.new_project.as_mut().expect("o diálogo").repos =
        Some(crate::screens::new_project::Repos::Failed {
            why: ibid_core::ports::HostError::Offline,
            at,
        });
}

#[cfg(any(test, feature = "scenes"))]
/// Três escolhidos; dois viraram projeto e um não (já há projeto com o nome dele).
fn novo_projeto_parcial(s: &mut State) {
    use ibid_core::usecases::{ImportError, Taken};
    novo_projeto_github(s);
    let n = s.new_project.as_mut().expect("o diálogo");
    let failed = n.marked[1].clone();
    if let Some(crate::screens::new_project::Repos::Listed(rows)) = &mut n.repos {
        for r in rows.iter_mut() {
            if n.marked.contains(&r.repo) && r.repo != failed {
                r.taken = Some(Taken::Linked {
                    project: ibid_core::ids::EntityId::new(s.chat.shell.wall),
                    name: r.repo.name().into(),
                    also: vec![],
                });
            }
        }
    }
    n.marked = vec![failed.clone()];
    n.not_made = vec![(failed, ImportError::NameTaken)];
    n.selected = 4;
}

#[cfg(any(test, feature = "scenes"))]
/// «Ligar repositórios» num projeto criado à mão, com um repositório já ligado e um escolhido.
fn ligar_repositorios(s: &mut State) {
    use crate::screens::new_project::{NewProject, Purpose, Repos};
    let (notes, id) = crate::sample::by_hand();
    pagina(s, &notes, Some(id));
    let mut rows = crate::sample::repo_rows(None);
    rows[1].taken = Some(ibid_core::usecases::Taken::Here);
    let mut n = NewProject::new(
        Purpose::Link {
            project: id,
            name: crate::sample::RELATORIOS.into(),
        },
        None,
    );
    n.filter.focused = true;
    // O já ligado vem marcado (desmarcar o desliga deste projeto); um escolhido para ligar.
    n.marked = vec![rows[1].repo.clone(), rows[4].repo.clone()];
    n.selected = 4;
    n.repos = Some(Repos::Listed(rows));
    s.new_project = Some(n);
}

#[cfg(any(test, feature = "scenes"))]
/// «Ligar repositórios» com o já ligado desmarcado: ao confirmar, ele sai deste projeto.
fn ligar_desmarcado(s: &mut State) {
    ligar_repositorios(s);
    let n = s.new_project.as_mut().expect("o diálogo");
    n.marked.remove(0);
    n.selected = 1;
}

#[cfg(any(test, feature = "scenes"))]
/// `n` escolhidos que não viraram projeto, por três motivos: um bloco por motivo.
fn novo_projeto_falhas(s: &mut State, n: usize) {
    use ibid_core::ports::HostError;
    use ibid_core::usecases::ImportError;
    novo_projeto_github(s);
    let nm = s.new_project.as_mut().expect("o diálogo");
    let Some(crate::screens::new_project::Repos::Listed(rows)) = &nm.repos else {
        return;
    };
    let failed: Vec<_> = rows[11..11 + n]
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let e = match i % 3 {
                0 => ImportError::NameTaken,
                1 => ImportError::Read(HostError::Offline),
                _ => ImportError::Read(HostError::CannotRun),
            };
            (r.repo.clone(), e)
        })
        .collect();
    nm.marked = failed.iter().map(|(r, _)| r.clone()).collect();
    nm.not_made = failed;
    nm.selected = 11;
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_falhas_10(s: &mut State) {
    novo_projeto_falhas(s, 10);
}

#[cfg(any(test, feature = "scenes"))]
/// «Ligar repositórios» com um ligado que o GitHub não lista mais (mudou de nome): ele vem no
/// fim, marcado, e diz por quê; o nome novo, desmarcado, no começo.
fn ligar_sumido(s: &mut State) {
    use ibid_core::usecases::{RepoRow, Taken};
    ligar_repositorios(s);
    let n = s.new_project.as_mut().expect("o diálogo");
    let old: ibid_core::host::RepoRef = "cooperativa-sul/relatorios-conselho-antigo"
        .parse()
        .expect("repositório");
    if let Some(crate::screens::new_project::Repos::Listed(rows)) = &mut n.repos {
        rows.push(RepoRow {
            repo: old.clone(),
            taken: Some(Taken::Here),
            gone: true,
        });
    }
    n.marked = vec![n.marked[0].clone(), old];
    // Filtrado pelo nome: o novo e o antigo, lado a lado.
    n.filter = rune::TextEdit::new("relatorios-conselho");
    n.selected = 0;
}

#[cfg(any(test, feature = "scenes"))]
/// Dois repositórios com o mesmo nome: um virou projeto; o outro diz que o nome é de um projeto.
fn novo_projeto_mesmo_nome(s: &mut State) {
    use crate::screens::new_project::Repos;
    use ibid_core::usecases::{ImportError, RepoRow, Taken};
    novo_projeto_lista(s, Repos::Asking(0));
    let id = ibid_core::ids::EntityId::new(s.chat.shell.wall);
    let row = |r: &str, taken| RepoRow {
        repo: r.parse().expect("repositório"),
        taken,
        gone: false,
    };
    let rows = vec![
        row(
            "cooperativa-sul/reforma",
            Some(Taken::Linked {
                project: id,
                name: "reforma".into(),
                also: vec![],
            }),
        ),
        row(
            "joaopedro-coop/reforma",
            Some(Taken::Name {
                project: id,
                name: "reforma".into(),
            }),
        ),
        row("cooperativa-sul/portal-transparencia-coopsul", None),
    ];
    let n = s.new_project.as_mut().expect("o diálogo");
    n.not_made = vec![(rows[1].repo.clone(), ImportError::NameTaken)];
    n.marked.clear();
    n.selected = 2;
    n.repos = Some(Repos::Listed(rows));
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_falhas_6(s: &mut State) {
    novo_projeto_falhas(s, 6);
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_falhas_30(s: &mut State) {
    novo_projeto_falhas(s, 30);
}
