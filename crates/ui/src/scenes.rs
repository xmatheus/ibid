//! The scenes of `--snap --scene`: named states applied on top of the initial state. The sample
//! ones only exist with the `scenes` feature (and in tests).

use crate::compose::OpenError;
use crate::state::{Chat, Screen, Shell, State};

/// Named states for `--snap --scene`, applied on top of the initial state; the board tests
/// (`boards_test.rs`) start from them too.
type Scene = (&'static str, fn(&mut State));
pub(crate) const SCENES: &[Scene] = &[
    ("vazio", vazio),
    ("banco-nao-abre", banco_nao_abre),
    ("ja-aberto", |s| {
        s.screen = Screen::Fatal(OpenError::AlreadyOpen)
    }),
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
    ("imagem-aberta", imagem_aberta),
    #[cfg(any(test, feature = "scenes"))]
    ("imagem-aberta-varias", imagem_aberta_varias),
    #[cfg(any(test, feature = "scenes"))]
    ("pergunta", pergunta),
    #[cfg(any(test, feature = "scenes"))]
    ("pergunta-texto", pergunta_texto),
    #[cfg(any(test, feature = "scenes"))]
    ("desfeita", desfeita),
    // «Excluídos»: a deleted note and a single deleted item; and the empty page.
    #[cfg(any(test, feature = "scenes"))]
    ("excluidos", excluidos),
    #[cfg(any(test, feature = "scenes"))]
    ("excluidos-vazio", excluidos_vazio),
    #[cfg(any(test, feature = "scenes"))]
    ("pendencias", pendencias),
    #[cfg(any(test, feature = "scenes"))]
    ("pendencias-vazia", pendencias_vazia),
    #[cfg(any(test, feature = "scenes"))]
    ("pendencias-lendo", pendencias_lendo),
    #[cfg(any(test, feature = "scenes"))]
    ("pendencias-nao-lida", pendencias_nao_lida),
    #[cfg(any(test, feature = "scenes"))]
    ("pendencias-concluida", pendencias_concluida),
    #[cfg(any(test, feature = "scenes"))]
    ("pendencias-responder", pendencias_responder),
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
    ("projeto-carregando", projeto_carregando),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-issues", projeto_issues),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-issue-menu", projeto_issue_menu),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-por-data", projeto_por_data),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-imagens", projeto_imagens),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-menu", projeto_menu),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-repo-menu", projeto_repo_menu),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-repo-lista", projeto_repo_lista),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-concluida", projeto_concluida),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-responder", projeto_responder),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-vencida", projeto_vencida),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-renomear", projeto_renomear),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-excluir", projeto_excluir),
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
    ("ajustes-modelo", ajustes_modelo),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-orientacoes", ajustes_orientacoes),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-github", ajustes_github),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-dados", ajustes_dados),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-aparencia", ajustes_aparencia),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-carregando", ajustes_carregando),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-procurando", ajustes_procurando),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-nenhum-programa", ajustes_nenhum_programa),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-deslogado", ajustes_deslogado),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-orientacoes-guardado", ajustes_orientacoes_guardado),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-orientacoes-falhou", ajustes_orientacoes_falhou),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-sem-gh", ajustes_sem_gh),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-sem-conta", ajustes_sem_conta),
    #[cfg(any(test, feature = "scenes"))]
    ("modelo-menu", modelo_menu),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-modelo-longa", ajustes_modelo_longa),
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
    ("rodape-gh-quebrado", rodape_gh_quebrado),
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
    ("novo-projeto-contas", novo_projeto_contas),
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
    // The moved item (the original) and the copy in the new project.
    #[cfg(any(test, feature = "scenes"))]
    ("item-movida", item::item_movida),
    #[cfg(any(test, feature = "scenes"))]
    ("item-copia-movida", item::item_copia_movida),
    #[cfg(any(test, feature = "scenes"))]
    ("item-movimento-desfeito", item::item_movimento_desfeito),
    // «Editar» open on the item's text, and the item right after saving the new text.
    #[cfg(any(test, feature = "scenes"))]
    ("item-editando", item::item_editando),
    #[cfg(any(test, feature = "scenes"))]
    ("item-editada-agora", item::item_editada_agora),
    // Part 3 of «Excluir»: the page in two columns (long text and history, «Editar» open, the
    // strip after an edit) and the strip after deleting in the panel.
    #[cfg(any(test, feature = "scenes"))]
    ("item-pagina-longa", item::item_pagina_longa),
    #[cfg(any(test, feature = "scenes"))]
    ("item-pagina-editando", item::item_pagina_editando),
    #[cfg(any(test, feature = "scenes"))]
    ("item-pagina-editada-agora", item::item_pagina_editada_agora),
    #[cfg(any(test, feature = "scenes"))]
    ("item-excluida-agora", item::item_excluida_agora),
    // Configurações › Aparência › «Em página»: the item in the content area, in place of the project page.
    #[cfg(any(test, feature = "scenes"))]
    ("item-pagina", item::item_pagina),
    // The history seen in the following year: the date of each step carries the year.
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
    #[cfg(any(test, feature = "scenes"))]
    ("cores-barra", cores_barra),
    #[cfg(any(test, feature = "scenes"))]
    ("cor-projeto", cor_projeto),
    #[cfg(any(test, feature = "scenes"))]
    ("cor-outra", cor_outra),
    #[cfg(any(test, feature = "scenes"))]
    ("cor-projeto-estreita", cor_projeto_estreita),
    #[cfg(any(test, feature = "scenes"))]
    ("menu-projeto-barra", menu_projeto_barra),
    #[cfg(any(test, feature = "scenes"))]
    ("barra-recolhida", barra_recolhida),
    #[cfg(any(test, feature = "scenes"))]
    ("barra-recolhida-item", barra_recolhida_item),
    #[cfg(any(test, feature = "scenes"))]
    ("projeto-grupo-fechado", projeto_grupo_fechado),
    #[cfg(any(test, feature = "scenes"))]
    ("ajustes-procurando-de-novo", ajustes_procurando_de_novo),
    #[cfg(any(test, feature = "scenes"))]
    ("largura-arrastando", largura_arrastando),
    #[cfg(any(test, feature = "scenes"))]
    ("largura-minima", |s| {
        padrao(s);
        s.chat.shell.content_width = Some(crate::theme::size::CONTENT_MIN);
    }),
    // Wider than any window: the column takes what fits.
    #[cfg(any(test, feature = "scenes"))]
    ("largura-maxima", |s| {
        padrao(s);
        s.chat.shell.content_width = Some(4000.0);
    }),
    #[cfg(any(test, feature = "scenes"))]
    ("barra-datas", barra_datas),
    #[cfg(any(test, feature = "scenes"))]
    ("barra-datas-marcas", |s| {
        barra_datas(s);
        s.chat.stream.bar.hover = true;
    }),
    #[cfg(any(test, feature = "scenes"))]
    ("barra-datas-arrastando", |s| {
        barra_datas(s);
        s.chat.stream.bar.hover = true;
        s.chat.stream.bar.drag = Some(0.4);
    }),
    #[cfg(any(test, feature = "scenes"))]
    ("barra-datas-cabe", |s| {
        s.screen = Screen::Chat;
        let n = crate::sample::Notes::new();
        for text in [
            "água viva na praia",
            "não é só isso",
            "a migração ficou para março",
        ] {
            n.note(text, None);
        }
        s.chat = n.chat();
    }),
];

#[cfg(any(test, feature = "scenes"))]
/// Board `chat/13`: three months of notes, at their end.
fn barra_datas(s: &mut State) {
    s.screen = Screen::Chat;
    s.chat = crate::sample::history().chat();
}

#[cfg(any(test, feature = "scenes"))]
mod item;

#[cfg(any(test, feature = "scenes"))]
/// The page of `id`, already read, over the sample notes.
fn page_of(s: &mut State, notes: &crate::sample::Notes, id: Option<ibid_core::ids::EntityId>) {
    use crate::screens::project::ProjectScreen;
    let mut p = ProjectScreen::new(id, String::new());
    match id {
        Some(id) => crate::sample::attach(&mut p, notes, id),
        None => p.answered = true,
    }
    s.chat = notes.chat();
    s.screen = Screen::Project(Box::new(p));
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/01`, third screen without the GitHub section: created from a repository, no item.
fn projeto_vazio(s: &mut State) {
    let (notes, id) = crate::sample::portal();
    page_of(s, &notes, Some(id));
}

#[cfg(any(test, feature = "scenes"))]
/// A project created by hand on 02/12, with no repository and no item.
fn projeto_a_mao_vazio(s: &mut State) {
    let (notes, id) = crate::sample::by_hand();
    page_of(s, &notes, Some(id));
}

#[cfg(any(test, feature = "scenes"))]
/// The page of `projeto/01` read, with the issues and PRs read at 13:08 (12 minutes ago).
fn site_page(s: &mut State, notes: &crate::sample::Notes, id: ibid_core::ids::EntityId) {
    page_of(s, notes, Some(id));
    let now = ibid_core::ports::Clock::now(notes.clock());
    s.chat.shell.wall = now;
    s.chat.shell.now = now;
    s.chat.shell.host = crate::health::HostHealth::Read {
        at: now - chrono::Duration::minutes(12),
    };
}

#[cfg(any(test, feature = "scenes"))]
/// The project page open.
fn page_mut(s: &mut State) -> &mut crate::screens::project::ProjectScreen {
    match &mut s.screen {
        Screen::Project(p) => p,
        _ => panic!("the scene opens a project page"),
    }
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/01`, first screen: at the top, with the first task chosen by keyboard.
fn projeto(s: &mut State) {
    let (notes, id) = crate::sample::project_01();
    site_page(s, &notes, id);
    let p = page_mut(s);
    let first_task = p.page.as_ref().and_then(|page| {
        let tasks = page
            .sections
            .iter()
            .find(|sec| sec.kind == ibid_core::model::ClaimKind::Task)?;
        crate::screens::project::listed(tasks)
            .first()
            .map(|l| l.claim.id)
    });
    p.selected = first_task.map(crate::screens::project::RowKey::Item);
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/01` just clicked: the head is drawn and the worker is still reading the rows.
fn projeto_carregando(s: &mut State) {
    projeto(s);
    let p = page_mut(s);
    // The name comes from the sidebar's row, as `nav::go` gives it.
    p.name = crate::sample::SITE.into();
    p.page = None;
    p.answered = false;
    p.asked = Some(1);
    p.selected = None;
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/04`: the decisions closed by the person, on every project; only their head shows.
fn projeto_grupo_fechado(s: &mut State) {
    projeto(s);
    let decisions = ibid_core::project_page::PageGroup::Kind(ibid_core::model::ClaimKind::Decision);
    s.chat.shell.collapsed.insert(decisions);
    page_mut(s).collapsed.insert(decisions);
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/01`, second screen: scrolled down to the issues and PRs.
fn projeto_issues(s: &mut State) {
    projeto(s);
    let p = page_mut(s);
    p.selected = None;
    p.reveal = Some("section-host".into());
}

#[cfg(any(test, feature = "scenes"))]
/// The issues section with the menu of issue #41 open under its row.
fn projeto_issue_menu(s: &mut State) {
    projeto_issues(s);
    let at: ibid_core::host::ItemRef = format!("{}#41", crate::sample::REPO)
        .parse()
        .expect("issue");
    let p = page_mut(s);
    p.selected = Some(crate::screens::project::RowKey::Host(at.clone()));
    p.host_menu = Some(at);
}

#[cfg(any(test, feature = "scenes"))]
/// The page «Por data»: newest first under day heads, each row with its kind.
fn projeto_por_data(s: &mut State) {
    projeto(s);
    s.chat.shell.page_order = ibid_core::usecases::PageOrder::ByDate;
    let p = page_mut(s);
    p.order = ibid_core::usecases::PageOrder::ByDate;
    p.selected = None;
    reread(s);
}

#[cfg(any(test, feature = "scenes"))]
/// «Por data» with items that cite the images of their notes: one, several, in the middle of the
/// sentence, one that could not be drawn (the icon) and one without images.
fn projeto_imagens(s: &mut State) {
    let (notes, id, pngs) = crate::sample::project_with_images();
    site_page(s, &notes, id);
    let p = page_mut(s);
    p.order = ibid_core::usecases::PageOrder::ByDate;
    p.selected = None;
    reread(s);
    let cards = &s.chat.stream.cards;
    let shas = cards.iter().flat_map(|c| &c.message.attachments);
    // The last one stays without its thumbnail.
    let drawn = shas.zip(&pngs[..pngs.len() - 1]);
    s.chat.stream.thumbs = drawn
        .map(|(a, png)| (a.sha256.clone(), crate::attach::thumb(png)))
        .collect();
}

#[cfg(any(test, feature = "scenes"))]
/// The open page read again with what it now shows (a scene that opened or extended a list).
fn reread(s: &mut State) {
    let p = page_mut(s);
    if let Some(read) = p.source.clone() {
        p.page = read(&p.want());
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board `projeto/cabecalho` A: the menu of «⋯» open.
fn projeto_menu(s: &mut State) {
    projeto(s);
    page_mut(s).head.menu = true;
}

#[cfg(any(test, feature = "scenes"))]
/// Board `projeto/cabecalho` A: the menu of the first repository chip open.
fn projeto_repo_menu(s: &mut State) {
    projeto(s);
    page_mut(s).head.repo_menu = Some(0);
}

#[cfg(any(test, feature = "scenes"))]
/// «2 repositórios» open: one row each.
fn projeto_repo_lista(s: &mut State) {
    projeto(s);
    page_mut(s).head.repo_list = true;
}

#[cfg(any(test, feature = "scenes"))]
/// A task just completed from its row: the 8 s strip over the field.
fn projeto_concluida(s: &mut State) {
    item::item_concluida_agora(s);
    s.panel = None;
}

#[cfg(any(test, feature = "scenes"))]
/// The question of a pending item open under it, to be answered on the page.
fn projeto_responder(s: &mut State) {
    projeto(s);
    let page = page_mut(s);
    page.selected = None;
    let waiting = page.page.iter().flat_map(|p| &p.sections);
    page.answering = waiting
        .flat_map(|sec| &sec.listed)
        .find(|l| l.claim.pending_on.is_some())
        .map(|l| l.claim.message);
}

#[cfg(any(test, feature = "scenes"))]
/// The chosen task past its date.
fn projeto_vencida(s: &mut State) {
    projeto(s);
    let late = s.chat.shell.now.date_naive() - chrono::Days::new(8);
    let page = page_mut(s);
    let tasks = page.page.iter_mut().flat_map(|p| &mut p.sections);
    if let Some(l) = tasks
        .flat_map(|sec| &mut sec.listed)
        .find(|l| l.claim.due.is_some())
    {
        l.claim.due = Some(late);
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board `projeto/renomear`: the name as a field, with a name another project has.
fn projeto_renomear(s: &mut State) {
    projeto(s);
    let mut field = rune::TextEdit::new("api".to_owned());
    field.focused = true;
    page_mut(s).head.renaming = Some(crate::screens::project_head::Renaming {
        field,
        problem: Some(ibid_core::usecases::NameError::Taken),
        asked: false,
        failed: false,
    });
}

#[cfg(any(test, feature = "scenes"))]
/// Board `projeto/excluir`: the dialog that excludes the project.
fn projeto_excluir(s: &mut State) {
    projeto(s);
    page_mut(s).head.deleting = Some(crate::screens::project_head::Deleting::default());
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/01`, fourth screen: the project with no linked repository, without the GitHub section.
fn projeto_a_mao(s: &mut State) {
    let (notes, id) = crate::sample::project_by_hand();
    site_page(s, &notes, id);
    s.chat.shell.host = crate::health::HostHealth::NoRepos;
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/02`, the sheet: what no longer holds, open in the decisions and the tasks, the whole
/// tasks, the read that failed (the list stays), an open issue with the items that cite it, and the
/// result line of the note written here.
fn projeto_estados(s: &mut State) {
    use ibid_core::model::ClaimKind;
    projeto(s);
    let wall = s.chat.shell.wall;
    s.chat.shell.host = crate::health::HostHealth::Failed {
        failed: vec![(
            crate::sample::REPO.parse().expect("repository"),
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
    let p = page_mut(s);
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
    reread(s);
}

#[cfg(any(test, feature = "scenes"))]
/// The line of the note sent on the site page, 12 s into organizing, with «Cancelar» pressed.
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
        .expect("the note");
    let at = s.chat.shell.clock - 12.0;
    s.chat.stream.started.insert(id, at);
    s.chat.stream.cancelling.insert(id);
    let p = page_mut(s);
    p.sent_here = Some(id);
    p.selected = None;
}

#[cfg(any(test, feature = "scenes"))]
/// "Notas sem projeto" before the first note lands in it: the sidebar with no count on it.
fn sem_projeto(s: &mut State) {
    let notes = crate::sample::Notes::new();
    notes.project("notas");
    notes.project("api");
    page_of(s, &notes, None);
}

#[cfg(any(test, feature = "scenes"))]
/// The person closed the window with a note still being saved: the notice in place of the hint.
fn fechando(s: &mut State) {
    padrao(s);
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        chat.shell.closing = true;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board 12: the wide window with the sidebar the person hid: the strip in place of the column,
/// the content still wide; the strip's button brings the column back.
fn barra_recolhida(s: &mut State) {
    padrao(s);
    s.chat.shell.sidebar_hidden = true;
}

#[cfg(any(test, feature = "scenes"))]
/// Board 12, second screen: the same, on a project page with the item panel beside the page.
fn barra_recolhida_item(s: &mut State) {
    item::item(s);
    s.chat.shell.sidebar_hidden = true;
}

#[cfg(any(test, feature = "scenes"))]
/// Board 10, first screen: in the narrow window, the sidebar open over the chat, reading GitHub. In
/// the wide one, board 01.
fn barra_aberta(s: &mut State) {
    with_github(s, crate::health::HostHealth::Reading);
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        chat.shell.drawer = true;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Three renamed repositories: the footer with the first sentence and «e mais 2 repositórios», in
/// the open sidebar of the narrow window.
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
/// The `#` list with three renamed repositories: the note with all the sentences, capped.
fn campo_renomeados(s: &mut State) {
    with_field(s, "rever o #");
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
/// Board 10, third screen: open over the logged-out Claude Code banner.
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
        .expect("sample date")
        .to_utc()
}

#[cfg(any(test, feature = "scenes"))]
/// Board 01 with the GitHub read in `host`, at 14:20 Brasília time.
fn with_github(s: &mut State, host: crate::health::HostHealth) {
    let notes = crate::sample::board_01();
    crate::sample::link(&notes, &crate::sample::LINKED[..3]);
    let mut chat = notes.chat();
    chat.shell.host = host;
    chat.shell.wall = utc("2026-12-18T17:20:00Z");
    // The cooperative's repository linked to its project: the rename commands name it.
    chat.composer.source.linked = vec![(
        crate::sample::REPO.parse().expect("sample repository"),
        crate::sample::SITE.into(),
    )];
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, status line: reading.
fn github_lendo(s: &mut State) {
    with_github(s, crate::health::HostHealth::Reading);
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, status line: read 2 min ago.
fn github_lido(s: &mut State) {
    let at = utc("2026-12-18T17:18:00Z");
    with_github(s, crate::health::HostHealth::Read { at });
}

#[cfg(any(test, feature = "scenes"))]
/// Status line with the longest sentence: two of three repositories read, one renamed.
fn github_renomeado(s: &mut State) {
    with_github(
        s,
        crate::health::HostHealth::Failed {
            failed: vec![(
                crate::sample::REPO.parse().expect("sample repository"),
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
/// Board 07, status line: GitHub did not answer, with "Tentar".
fn github_falhou(s: &mut State) {
    with_github(
        s,
        crate::sample::failed_read(
            ibid_core::ports::HostError::Offline,
            Some(utc("2026-12-18T17:18:00Z")),
        ),
    );
}

#[cfg(any(test, feature = "scenes"))]
/// The banner for no model configured, with the command.
fn sem_modelo(s: &mut State) {
    let mut chat = crate::sample::board_01().chat();
    chat.shell.health = crate::health::ProviderHealth::NotConfigured;
    chat.shell.queued = true;
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, banner: Claude Code logged out.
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
/// The banner for when the model does not answer and it is not known why: two notes in the queue.
fn sem_resposta(s: &mut State) {
    let mut chat = crate::sample::offline();
    chat.shell.health = crate::health::ProviderHealth::NoAnswer {
        since: utc("2026-12-18T17:20:00Z"),
    };
    s.screen = Screen::Chat;
    s.chat = chat;
}

#[cfg(any(test, feature = "scenes"))]
/// The banner for Claude Code configured and away from this computer.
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
/// Board 04: no network, two notes in the queue and GitHub read at 14:18.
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
/// Issue 14 closed: the two notes that cite it carry the label.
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
    with_field(s, "rever o #");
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
/// Boards 01 and 08: the question card with the options, "Escrever resposta" and "Descartar".
fn pergunta(s: &mut State) {
    s.screen = Screen::Chat;
    s.chat = crate::sample::asking().0.chat();
}

#[cfg(any(test, feature = "scenes"))]
/// Board 08: the text answer open, with two lines written.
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
/// «Excluídos» with `rows`, read from the notes as the worker reads them.
fn excluidos_of(s: &mut State, notes: &crate::sample::Notes) {
    let rows = pollster::block_on(ibid_core::usecases::deleted(notes.store())).expect("deleted");
    s.chat = notes.chat();
    s.chat.shell.deleted = rows.len();
    s.screen = Screen::Deleted(Box::new(crate::screens::deleted::DeletedScreen {
        rows: Some(rows),
        ..Default::default()
    }));
}

#[cfg(any(test, feature = "scenes"))]
/// «Excluídos»: the note deleted whole (newest) and an item deleted alone from a note that holds.
fn excluidos(s: &mut State) {
    use crate::sample::{item, reply};
    let notes = crate::sample::Notes::new();
    notes.project("notas");
    notes.project("api");
    notes.at("2026-12-18T14:00:00Z");
    let two = notes.note(
        "duas coisas do #notas: a migração do banco e a ação em lote",
        Some(Ok(reply(
            &[
                item(
                    "task",
                    "Revisar a migração do banco antes de sexta",
                    &["notas"],
                ),
                item("idea", "Ação em lote não é só para tarefas", &["notas"]),
            ],
            &[],
            None,
        ))),
    );
    let one = notes.note(
        "no #api a sessão expira em 1 h, não em 24 h",
        Some(Ok(reply(
            &[item("decision", "Sessão expira em 1 h", &["api"])],
            &[],
            None,
        ))),
    );
    let first = notes
        .chat()
        .stream
        .cards
        .iter()
        .find(|c| c.message.id == two)
        .expect("its card")
        .lines[0]
        .claim
        .id;
    notes.clock().advance(60);
    pollster::block_on(ibid_core::usecases::delete_item(
        notes.store(),
        notes.clock(),
        first,
    ))
    .expect("delete sample");
    notes.undo(one);
    excluidos_of(s, &notes);
}

#[cfg(any(test, feature = "scenes"))]
/// «Excluídos» with nothing deleted.
fn excluidos_vazio(s: &mut State) {
    let notes = crate::sample::Notes::new();
    excluidos_of(s, &notes);
}

#[cfg(any(test, feature = "scenes"))]
/// «Pendências» over `notes`, with the groups read as the worker reads them.
fn pendencias_of(s: &mut State, notes: &crate::sample::Notes) {
    use ibid_core::usecases::{TodoWant, todo, todo_due};
    s.chat = notes.chat();
    let today = s
        .chat
        .shell
        .now
        .with_timezone(&s.chat.shell.tz)
        .date_naive();
    let want = TodoWant {
        closed: Default::default(),
        ..TodoWant::counts(today)
    };
    let sections = pollster::block_on(todo(notes.store(), &want)).expect("open items");
    s.chat.shell.todo = todo_due(&sections);
    s.screen = Screen::Todo(Box::new(crate::screens::todo::TodoScreen {
        sections: Some(sections),
        ..Default::default()
    }));
}

#[cfg(any(test, feature = "scenes"))]
fn todo_mut(s: &mut State) -> &mut crate::screens::todo::TodoScreen {
    match &mut s.screen {
        Screen::Todo(p) => p,
        _ => panic!("the scene opens «Pendências»"),
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board `pendencias/01`: every group, the second overdue task chosen.
fn pendencias(s: &mut State) {
    pendencias_of(s, &crate::sample::todo_01());
    let p = todo_mut(s);
    p.selected = crate::screens::todo::rows(p).get(2).cloned();
}

#[cfg(any(test, feature = "scenes"))]
fn pendencias_vazia(s: &mut State) {
    pendencias_of(s, &crate::sample::Notes::new());
}

#[cfg(any(test, feature = "scenes"))]
fn pendencias_lendo(s: &mut State) {
    pendencias(s);
    todo_mut(s).sections = None;
}

#[cfg(any(test, feature = "scenes"))]
fn pendencias_nao_lida(s: &mut State) {
    pendencias_lendo(s);
    todo_mut(s).failed = true;
}

#[cfg(any(test, feature = "scenes"))]
/// The first overdue task completed now: the strip at the page's foot.
fn pendencias_concluida(s: &mut State) {
    pendencias(s);
    let p = todo_mut(s);
    let first = p
        .sections
        .as_mut()
        .expect("read")
        .first_mut()
        .expect("overdue");
    first.total -= 1;
    let done = first.rows.remove(0).claim.id;
    s.chat.shell.todo -= 1;
    s.moved = Some(crate::screens::picker::Moved {
        was: done,
        now: done,
        until: s.chat.shell.clock + crate::screens::picker::UNDO_FOR,
        what: crate::screens::picker::Took::Completion,
    });
}

#[cfg(any(test, feature = "scenes"))]
/// The question answered in place; the other groups closed, so it is in view.
fn pendencias_responder(s: &mut State) {
    use ibid_core::usecases::TodoGroup;
    pendencias(s);
    let p = todo_mut(s);
    p.selected = None;
    p.closed = TodoGroup::ALL.into();
    p.closed.remove(&TodoGroup::Questions);
    let last = p.sections.iter().flatten().flat_map(|s| &s.rows).last();
    p.answering = last.map(|l| l.claim.message);
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Você desfez": the erased card, when, what became valid again and "Refazer".
fn desfeita(s: &mut State) {
    let (notes, _, new) = crate::sample::replaced(false);
    notes.undo(new);
    s.screen = Screen::Chat;
    s.chat = notes.chat();
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Você tentou desfazer e não deu": the open task with "Não excluída".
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
/// Board 07: the dismissed question, "Salva sem itens · pergunta descartada", without "Refazer".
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
/// Board 07, "Apagar de verdade": the note dialog with the image and the 2 items.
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
/// Board 07, "Com imagens anexadas" and "Arquivo que não é imagem": two thumbnails and the refused
/// PDF.
fn campo_imagens(s: &mut State) {
    use crate::attach::{Attached, Pending, Refused, Why};
    with_field(s, "print do erro [imagem 1] e o log [imagem 2]");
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
    with_field(s, "");
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        chat.composer.dropping = true;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board 05: the message with the error screenshot, organized by a model that does not read images.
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
/// Board chat/12: the viewer over the note with the error screenshot (one image: no arrows, no
/// counter).
fn imagem_aberta(s: &mut State) {
    imagem_enviada(s);
    let png = crate::sample::print_png(1280, 800);
    open_viewer(s, 0, &[png]);
}

#[cfg(any(test, feature = "scenes"))]
/// Board chat/12: three images in one note, the second one open.
fn imagem_aberta_varias(s: &mut State) {
    use crate::sample::{Notes, print_png};
    let notes = Notes::new();
    notes.project("notas");
    notes.at("2026-12-18T16:52:00Z");
    let pngs = [
        print_png(1280, 800),
        print_png(900, 1200),
        print_png(640, 400),
    ];
    notes.note_with(
        "prints do erro do deploy na Fly #notas",
        pngs.iter()
            .map(|p| ("image/png".into(), p.clone()))
            .collect(),
        None,
    );
    let mut chat = notes.chat();
    for (a, p) in chat
        .stream
        .cards
        .iter()
        .flat_map(|c| &c.message.attachments)
        .zip(&pngs)
    {
        chat.stream
            .thumbs
            .insert(a.sha256.clone(), crate::attach::thumb(p));
    }
    s.screen = Screen::Chat;
    s.chat = chat;
    open_viewer(s, 1, &pngs);
}

#[cfg(any(test, feature = "scenes"))]
/// The viewer open on image `at` of the newest note, with that image already decoded from `pngs`.
fn open_viewer(s: &mut State, at: usize, pngs: &[Vec<u8>]) {
    use crate::screens::viewer::{Pic, Viewer, thumb_key};
    let card = s.chat.stream.cards.last().expect("the note");
    let images: Vec<String> = card
        .message
        .attachments
        .iter()
        .map(|a| a.sha256.clone())
        .collect();
    let pic = crate::attach::full(&pngs[at]).map_or(Pic::Unreadable, Pic::Ready);
    s.viewer = Some(Viewer {
        note: card.message.id,
        pics: [(images[at].clone(), pic)].into(),
        back_to: thumb_key(card.message.id, at),
        images,
        at,
    });
}

#[cfg(any(test, feature = "scenes"))]
/// Boards 01 and 07: one organized just now ("· 4 s"), one organizing for 3 s, one for 12 s ("Ainda
/// organizando") and one in the queue, with no one organizing it.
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
/// Board 01 with `texto` in the field, the cursor at the end and the sample list.
fn with_field(s: &mut State, texto: &str) {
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
/// Board 07, "# com resultados": the `#` list open above the cursor.
fn campo_lista(s: &mut State) {
    with_field(s, "reunião do #");
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "# com resultados": two projects, the issues and the PR.
fn campo_issues(s: &mut State) {
    with_field(s, "rever o #");
    if let (Screen::Chat, chat) = (&s.screen, &mut s.chat) {
        chat.composer.source.projects.truncate(2);
        chat.composer.popup = None;
        crate::view::composer::sync_popup(chat, None);
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "# sem resultado".
fn campo_criar(s: &mut State) {
    with_field(s, "levantamento para o #relat");
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Várias linhas, com marcações".
fn campo_marcacoes(s: &mut State) {
    use crate::sample::{MARIA, SITE};
    with_field(s, "reunião com a ");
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
/// Part of board 07: long text cut off, the 12 items open with 3 and the replaced one.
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
/// Board 01, from the in-memory sample notes.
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
/// The settings read over the chat of `chat`, with the programs of `claude`.
fn with_settings(s: &mut State, chat: Chat, claude: bool) {
    let wall = chat.shell.wall;
    s.chat = chat;
    s.settings.data = Some(crate::sample::settings_data(wall));
    s.settings.installed = Some(crate::sample::programs(claude));
    crate::screens::settings::landed_guidance(s);
}

#[cfg(any(test, feature = "scenes"))]
/// Board `ajustes/01`: the settings read, with a repository that did not respond, on `section`.
fn ajustes(s: &mut State, section: crate::screens::settings::Section) {
    // The sidebar agrees with «3 de 4 repositórios lidos»: the four repositories are linked.
    let notes = crate::sample::board_01();
    crate::sample::link(&notes, &crate::sample::LINKED);
    let mut chat = notes.chat();
    let wall = chat.shell.wall;
    chat.shell.host = crate::health::HostHealth::Failed {
        failed: vec![(
            "cooperativa-sul/relatorios-conselho"
                .parse()
                .expect("repository"),
            ibid_core::ports::HostError::Timeout,
        )],
        of: 4,
        last: Some(wall - chrono::Duration::minutes(252)),
    };
    chat.shell.host_failed_at = Some(wall - chrono::Duration::minutes(180));
    with_settings(s, chat, true);
    s.db = Some(crate::sample::DB_PATH.into());
    s.settings.section = section;
    s.screen = Screen::Settings(Box::default());
}

#[cfg(any(test, feature = "scenes"))]
/// Cursor chosen: its models depend on the account and are too many for the toggle, so the button
/// opens the menu with a filter.
fn ajustes_modelo_longa(s: &mut State) {
    ajustes(s, crate::screens::settings::Section::Model);
    if let Some(d) = &mut s.settings.data {
        d.provider = Some("cursor".into());
        d.model = Some("auto".into());
    }
    s.settings.model_menu = Some(crate::screens::settings::MenuFrom::Settings);
}

#[cfg(any(test, feature = "scenes"))]
/// Board `ajustes/01` › Modelo: Claude Code chosen; Antigravity, missing, cannot be chosen.
fn ajustes_modelo(s: &mut State) {
    ajustes(s, crate::screens::settings::Section::Model);
}

#[cfg(any(test, feature = "scenes"))]
/// The chat with the content column dragged wider (832), mid-drag: both dashed edges show.
fn largura_arrastando(s: &mut State) {
    padrao(s);
    s.chat.shell.content_width = Some(832.0);
    s.chat.shell.width_drag = Some(None);
}

#[cfg(any(test, feature = "scenes"))]
/// Board `ajustes/02`: «Verificar de novo» just pressed, its own icon turning.
fn ajustes_procurando_de_novo(s: &mut State) {
    ajustes_modelo(s);
    s.settings.looking = true;
}

#[cfg(any(test, feature = "scenes"))]
/// Board `ajustes/01` › GitHub: one repository did not respond.
fn ajustes_github(s: &mut State) {
    ajustes(s, crate::screens::settings::Section::GitHub);
}

#[cfg(any(test, feature = "scenes"))]
/// Board `ajustes/05` › Aparência: where an item opens, «Ao lado» chosen.
fn ajustes_aparencia(s: &mut State) {
    ajustes(s, crate::screens::settings::Section::Appearance);
}

#[cfg(any(test, feature = "scenes"))]
/// Board `ajustes/01` › Dados: the file and its size.
fn ajustes_dados(s: &mut State) {
    ajustes(s, crate::screens::settings::Section::Data);
}

#[cfg(any(test, feature = "scenes"))]
/// Board `ajustes/02`: no program the ibid uses on this machine, none chosen.
fn ajustes_nenhum_programa(s: &mut State) {
    ajustes_modelo(s);
    s.chat.shell.health = crate::health::ProviderHealth::NotConfigured;
    s.settings.installed = Some(crate::sample::programs(false));
    if let Some(d) = &mut s.settings.data {
        d.provider = None;
        d.model = None;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board `ajustes/02`: Claude Code without a login, with the two commands to copy.
fn ajustes_deslogado(s: &mut State) {
    ajustes_modelo(s);
    s.chat.shell.provider = Some("claude".into());
    s.chat.shell.health = crate::health::ProviderHealth::LoggedOut {
        since: s.chat.shell.wall,
    };
}

#[cfg(any(test, feature = "scenes"))]
/// Board `ajustes/01` › Instruções: the text changed and not yet saved.
fn ajustes_orientacoes(s: &mut State) {
    ajustes(s, crate::screens::settings::Section::Guidance);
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
    ajustes_orientacoes(s);
    let g = &mut s.settings.guidance;
    g.saved = Some(g.field.text.clone());
    g.status = crate::state::GuidanceStatus::SavedNow;
}

#[cfg(any(test, feature = "scenes"))]
fn ajustes_orientacoes_falhou(s: &mut State) {
    ajustes_orientacoes(s);
    s.settings.guidance.status = crate::state::GuidanceStatus::NotSaved;
}

#[cfg(any(test, feature = "scenes"))]
fn ajustes_sem_gh(s: &mut State) {
    ajustes_github(s);
    s.chat.shell.host = crate::health::HostHealth::NoGh;
}

#[cfg(any(test, feature = "scenes"))]
fn ajustes_sem_conta(s: &mut State) {
    ajustes_github(s);
    s.chat.shell.host = crate::sample::failed_read(ibid_core::ports::HostError::Unavailable, None);
}

#[cfg(any(test, feature = "scenes"))]
/// The settings just opened: the database has not answered yet and the programs are being looked
/// for.
fn ajustes_carregando(s: &mut State) {
    ajustes_procurando(s);
    s.settings.data = None;
    s.settings.guidance = Default::default();
}

#[cfg(any(test, feature = "scenes"))]
/// The settings read (Claude Code and Sonnet saved) while the programs are being looked for.
fn ajustes_procurando(s: &mut State) {
    ajustes_modelo(s);
    s.settings.installed = None;
    s.settings.looking = true;
}

#[cfg(any(test, feature = "scenes"))]
/// Board `chat/09`, second half: the model menu open in the field.
fn modelo_menu(s: &mut State) {
    s.screen = Screen::Chat;
    with_settings(s, crate::sample::board_01().chat(), true);
    s.settings.model_menu = Some(crate::screens::settings::MenuFrom::Field);
}

#[cfg(any(test, feature = "scenes"))]
/// The menu open with a note being organized: the switch applies to the next one.
fn modelo_menu_organizando(s: &mut State) {
    organizando(s);
    let chat = std::mem::take(&mut s.chat);
    with_settings(s, chat, true);
    s.settings.model_menu = Some(crate::screens::settings::MenuFrom::Field);
}

#[cfg(any(test, feature = "scenes"))]
/// No program chosen: the button says «Escolher modelo» and the menu points to the settings.
fn modelo_sem_programa(s: &mut State) {
    sem_modelo(s);
    let chat = std::mem::take(&mut s.chat);
    with_settings(s, chat, false);
    if let Some(d) = &mut s.settings.data {
        d.provider = None;
        d.model = None;
    }
    s.settings.model_menu = Some(crate::screens::settings::MenuFrom::Field);
}

#[cfg(any(test, feature = "scenes"))]
/// Board `chat/11`: Claude Code found and chosen on first launch.
fn primeira_abertura(s: &mut State) {
    vazio(s);
    let chat = std::mem::take(&mut s.chat);
    with_settings(s, chat, true);
    s.settings.first_run = Some(crate::state::FirstRun::Chosen {
        provider: "claude".into(),
        model: "sonnet".into(),
    });
}

#[cfg(any(test, feature = "scenes"))]
/// Board `chat/11`: no program the ibid uses on this machine.
fn primeira_abertura_nenhum(s: &mut State) {
    vazio(s);
    let chat = std::mem::take(&mut s.chat);
    with_settings(s, chat, false);
    if let Some(d) = &mut s.settings.data {
        d.provider = None;
        d.model = None;
    }
    s.chat.shell.health = crate::health::ProviderHealth::NotConfigured;
    s.settings.first_run = Some(crate::state::FirstRun::NoneInstalled);
}

#[cfg(any(test, feature = "scenes"))]
/// The footer with no network when issues and PRs were never read.
fn rodape_sem_rede(s: &mut State) {
    sem_rede(s);
    s.chat.shell.host = crate::sample::failed_read(ibid_core::ports::HostError::Offline, None);
    site_linked(s);
}

#[cfg(any(test, feature = "scenes"))]
/// The site project draws the repository icon: `failed_read`'s repository is linked to it.
fn site_linked(s: &mut State) {
    for r in &mut s.chat.shell.projects {
        r.from_host |= r.name == crate::sample::SITE;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// The sidebar's GitHub footer with a sentence that carries a command (`gh --version`): the block
/// to copy under it, with the shell prompt.
fn rodape_gh_quebrado(s: &mut State) {
    padrao(s);
    s.chat.shell.host = crate::sample::failed_read(ibid_core::ports::HostError::CannotRun, None);
    site_linked(s);
}

#[cfg(any(test, feature = "scenes"))]
/// Board 08: the note with the model for 12 s, with «Cancelar», and another in the queue, without
/// it. Returns the notes and the one with the model.
fn with_the_model(s: &mut State) -> (crate::sample::Notes, ibid_core::ids::MessageId) {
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
    with_the_model(s);
}

#[cfg(any(test, feature = "scenes"))]
/// «Cancelar» pressed: «Cancelando…» and the button disabled, at the same size.
fn cancelando(s: &mut State) {
    let (_, slow) = with_the_model(s);
    s.chat.stream.cancelling.insert(slow);
}

#[cfg(any(test, feature = "scenes"))]
/// Cancelled: «Não organizada», «você cancelou» and «Organizar».
fn cancelada(s: &mut State) {
    let (notes, slow) = with_the_model(s);
    pollster::block_on(ibid_core::usecases::mark_cancelled(
        notes.store(),
        notes.clock(),
        slow,
    ))
    .expect("cancel sample");
    let mut chat = notes.chat();
    chat.stream.started.clear();
    s.chat = chat;
}

/// The search scenes (`--snap --scene busca…`): the site page with the search open on top.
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

    /// The page of `SITE`, already read, with the search open on `text` (and on the person), with
    /// the answer.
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

    /// Board `busca/01`, first screen: «mar» on the site page.
    pub(crate) fn busca(s: &mut State) {
        let (n, _) = notes();
        open_on(s, &n, "mar", None);
    }

    /// Second screen: the empty field, with recents and «Ir para».
    pub(crate) fn busca_vazia(s: &mut State) {
        let (n, _) = notes();
        open_on(s, &n, "", None);
        let f = found(&n, "mar", None);
        let line = |text: &str| {
            let l = f.items.iter().find(|l| l.claim.text.starts_with(text));
            let l = l.expect("the sample item");
            Recent::Item(Box::new(l.clone()))
        };
        let maria = f.people.iter().find(|(e, _)| e.name == MARIA);
        let maria = maria.expect("the sample person").0.id;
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

    /// The sheet: nothing found.
    pub(crate) fn busca_nada(s: &mut State) {
        let (n, _) = notes();
        open_on(s, &n, "orçamento hostgator", None);
    }

    /// The sheet: many results (more than the read reaches), the list scrolls and the foot counts.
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

    /// The sheet: the person as a filter.
    pub(crate) fn busca_pessoa(s: &mut State) {
        let (n, _) = notes();
        let maria = found(&n, "mar", None)
            .people
            .into_iter()
            .find(|(e, _)| e.name == MARIA)
            .expect("the sample person")
            .0
            .id;
        open_on(s, &n, "", Some((maria, MARIA.into())));
    }

    /// The sheet: items that no longer hold (undone, pending, replaced, concluded) after the ones
    /// that do, and one possibly overdue.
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
/// The text line `text` of the loaded notes, with its message.
fn line_of(chat: &Chat, text: &str) -> ibid_core::card::CardLine {
    chat.stream
        .cards
        .iter()
        .flat_map(|c| &c.lines)
        .rfind(|l| l.claim.text == text)
        .cloned()
        .expect("the sample item")
}

#[cfg(any(test, feature = "scenes"))]
const DOMAIN: &str = "Renovar o domínio da cooperativa no registro.br";

#[cfg(any(test, feature = "scenes"))]
const TWO_PROJECTS: &str = "Autenticação via gh CLI";

#[cfg(any(test, feature = "scenes"))]
/// Board 09: the list open over the item `text` of the notes, with `filter` typed. On the item in
/// two projects, `from`: the chosen project and whether the list is already at the second step.
fn with_list(
    s: &mut State,
    notes: &crate::sample::Notes,
    text: &str,
    filter: &str,
    from: Option<(&str, bool)>,
) {
    use crate::screens::picker::{self, Step};
    let mut chat = notes.chat();
    // The item in two projects belongs to an old note: its card open.
    if let (Some(first), Some(_)) = (chat.stream.cards.first().map(|c| c.message.id), from) {
        chat.stream.expanded.insert(first);
    }
    let line = line_of(&chat, text);
    let mut p = picker::new(&line, &picker::link_key(line.claim.id, line.claim.message))
        .expect("the item has a project");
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
    with_list(s, &crate::sample::board_09(), DOMAIN, "", None);
}

#[cfg(any(test, feature = "scenes"))]
/// Typing filters: «site» leaves two lines, the first one chosen.
fn mover_filtro(s: &mut State) {
    with_list(s, &crate::sample::board_09(), DOMAIN, "site", None);
}

#[cfg(any(test, feature = "scenes"))]
/// Nothing matches «relat»: the note and «Criar o projeto».
fn mover_criar(s: &mut State) {
    with_list(s, &crate::sample::board_09(), DOMAIN, "relat", None);
}

#[cfg(any(test, feature = "scenes"))]
/// Many projects: the list scrolls under the filter.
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
    with_list(s, &notes, DOMAIN, "", None);
}

#[cfg(any(test, feature = "scenes"))]
/// The item in notas and api, step 1: which one it leaves (api chosen, as on the board).
fn mover_dois_1(s: &mut State) {
    with_list(
        s,
        &crate::sample::board_09(),
        TWO_PROJECTS,
        "",
        Some(("api", false)),
    );
}

#[cfg(any(test, feature = "scenes"))]
/// Step 2: leaves api and goes to; notas «já está aqui».
fn mover_dois_2(s: &mut State) {
    with_list(
        s,
        &crate::sample::board_09(),
        TWO_PROJECTS,
        "",
        Some(("api", true)),
    );
}

#[cfg(any(test, feature = "scenes"))]
/// Moved to api: the line says the new project and «Desfazer» takes the place of the link.
fn movido(s: &mut State) {
    let notes = crate::sample::board_09();
    let line = line_of(&notes.chat(), DOMAIN);
    let api = crate::sample::project_id(&notes, "api");
    let now = pollster::block_on(ibid_core::usecases::move_claim(
        notes.store(),
        notes.clock(),
        line.claim.id,
        line.project_ids[0],
        api,
    ))
    .expect("move sample");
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
/// Moved to api and back to «Notas sem projeto», and then the note undone: each item appears once
/// on the undone card.
fn desfeita_depois_de_mover(s: &mut State) {
    use ibid_core::usecases::{inbox_id, move_claim};
    use pollster::block_on;
    let notes = crate::sample::board_09();
    let line = line_of(&notes.chat(), DOMAIN);
    let api = crate::sample::project_id(&notes, "api");
    let inbox = block_on(inbox_id(notes.store()))
        .unwrap()
        .expect("the reserved one");
    let st = notes.store();
    let copy = block_on(move_claim(st, notes.clock(), line.claim.id, inbox, api)).expect("there");
    notes.clock().advance(1);
    block_on(move_claim(st, notes.clock(), copy, api, inbox)).expect("back");
    notes.undo(line.claim.message);
    s.screen = Screen::Chat;
    s.chat = notes.chat();
}

#[cfg(any(test, feature = "scenes"))]
/// Could not move: the item stays where it was, with «Tentar de novo».
fn nao_movido(s: &mut State) {
    use crate::worker::{Job, JobError, MoveTo};
    let notes = crate::sample::board_09();
    let mut chat = notes.chat();
    let line = line_of(&chat, DOMAIN);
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
/// `novo-projeto/01`, second screen: «Criar à mão» with a name typed, over the chat of board 01.
fn new_project_with(s: &mut State, name: &str) {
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
    new_project_with(s, "orçamento da sede nova");
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_nome_errado(s: &mut State) {
    new_project_with(s, "#sede");
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_existe(s: &mut State) {
    new_project_with(s, "Api");
}

#[cfg(any(test, feature = "scenes"))]
/// The dialog in the second mode, with the list in `repos`.
fn new_project_list(s: &mut State, repos: crate::screens::new_project::Repos) {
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
/// `novo-projeto/01`, first screen: the list of 81 with three chosen.
fn novo_projeto_github(s: &mut State) {
    use crate::screens::new_project::Repos;
    new_project_list(s, Repos::Asking(0));
    let rows = crate::sample::repo_rows(api_id(s));
    let n = s.new_project.as_mut().expect("the dialog");
    n.marked = [1, 4, 6].iter().map(|&i| rows[i].repo.clone()).collect();
    n.selected = 4;
    n.repos = Some(Repos::Listed(rows));
}

#[cfg(any(test, feature = "scenes"))]
/// Three `gh` accounts, one with a long login: whose repositories the list shows.
fn novo_projeto_contas(s: &mut State) {
    novo_projeto_github(s);
    let n = s.new_project.as_mut().expect("the dialog");
    let logins = [
        "joaopedro-coop",
        "jpedro",
        "joao-pedro-conselho-fiscal-coopsul",
    ];
    n.accounts = (logins.iter().enumerate())
        .map(|(i, login)| ibid_core::host::HostAccount {
            login: (*login).to_owned(),
            active: i == 0,
        })
        .collect();
    n.account = Some(logins[0].to_owned());
}

#[cfg(any(test, feature = "scenes"))]
/// Filtering, with the chosen ones kept.
fn novo_projeto_escolhidos(s: &mut State) {
    novo_projeto_github(s);
    let n = s.new_project.as_mut().expect("the dialog");
    n.marked.push(
        "cooperativa-sul-filiais/emissor-nfe-pelotas"
            .parse()
            .expect("repository"),
    );
    n.filter = rune::TextEdit::new("filiais");
    n.filter.focused = true;
    n.selected = 0;
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_lendo(s: &mut State) {
    new_project_list(s, crate::screens::new_project::Repos::Asking(0));
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_sem_gh(s: &mut State) {
    new_project_list(s, crate::screens::new_project::Repos::NoGh);
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_sem_conta(s: &mut State) {
    new_project_list(s, crate::screens::new_project::Repos::NoAccount);
}

#[cfg(any(test, feature = "scenes"))]
/// GitHub did not answer at 14:20.
fn novo_projeto_falhou(s: &mut State) {
    new_project_list(s, crate::screens::new_project::Repos::Asking(0));
    // 14:20 in the notes' time zone.
    let at = "2026-12-18T17:20:00Z".parse().expect("time");
    s.new_project.as_mut().expect("the dialog").repos =
        Some(crate::screens::new_project::Repos::Failed {
            why: ibid_core::ports::HostError::Offline,
            at,
        });
}

#[cfg(any(test, feature = "scenes"))]
/// Three chosen; two became projects and one did not (a project with its name already exists).
fn novo_projeto_parcial(s: &mut State) {
    use ibid_core::usecases::{ImportError, Taken};
    novo_projeto_github(s);
    let n = s.new_project.as_mut().expect("the dialog");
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
/// «Vincular repositórios» on a hand-made project, with one repository already linked and one chosen.
fn ligar_repositorios(s: &mut State) {
    use crate::screens::new_project::{NewProject, Purpose, Repos};
    let (notes, id) = crate::sample::by_hand();
    page_of(s, &notes, Some(id));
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
    // The already linked one comes checked (unchecking it detaches it from this project); one
    // chosen to link.
    n.marked = vec![rows[1].repo.clone(), rows[4].repo.clone()];
    n.selected = 4;
    n.repos = Some(Repos::Listed(rows));
    s.new_project = Some(n);
}

#[cfg(any(test, feature = "scenes"))]
/// «Vincular repositórios» with the already linked one unchecked: on confirm, it leaves this project.
fn ligar_desmarcado(s: &mut State) {
    ligar_repositorios(s);
    let n = s.new_project.as_mut().expect("the dialog");
    n.marked.remove(0);
    n.selected = 1;
}

#[cfg(any(test, feature = "scenes"))]
/// `n` chosen that did not become projects, for three reasons: one block per reason.
fn new_project_failures(s: &mut State, n: usize) {
    use ibid_core::ports::HostError;
    use ibid_core::usecases::ImportError;
    novo_projeto_github(s);
    let nm = s.new_project.as_mut().expect("the dialog");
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
    new_project_failures(s, 10);
}

#[cfg(any(test, feature = "scenes"))]
/// «Vincular repositórios» with a linked one that GitHub no longer lists (renamed): it comes at the
/// end, checked, and says why; the new name, unchecked, at the start.
fn ligar_sumido(s: &mut State) {
    use ibid_core::usecases::{RepoRow, Taken};
    ligar_repositorios(s);
    let n = s.new_project.as_mut().expect("the dialog");
    let old: ibid_core::host::RepoRef = "cooperativa-sul/relatorios-conselho-antigo"
        .parse()
        .expect("repository");
    if let Some(crate::screens::new_project::Repos::Listed(rows)) = &mut n.repos {
        rows.push(RepoRow {
            repo: old.clone(),
            taken: Some(Taken::Here),
            gone: true,
        });
    }
    n.marked = vec![n.marked[0].clone(), old];
    // Filtered by name: the new one and the old one, side by side.
    n.filter = rune::TextEdit::new("relatorios-conselho");
    n.selected = 0;
}

#[cfg(any(test, feature = "scenes"))]
/// Two repositories with the same name: one became a project; the other says the name belongs to a
/// project.
fn novo_projeto_mesmo_nome(s: &mut State) {
    use crate::screens::new_project::Repos;
    use ibid_core::usecases::{ImportError, RepoRow, Taken};
    new_project_list(s, Repos::Asking(0));
    let id = ibid_core::ids::EntityId::new(s.chat.shell.wall);
    let row = |r: &str, taken| RepoRow {
        repo: r.parse().expect("repository"),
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
    let n = s.new_project.as_mut().expect("the dialog");
    n.not_made = vec![(rows[1].repo.clone(), ImportError::NameTaken)];
    n.marked.clear();
    n.selected = 2;
    n.repos = Some(Repos::Listed(rows));
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_falhas_6(s: &mut State) {
    new_project_failures(s, 6);
}

#[cfg(any(test, feature = "scenes"))]
fn novo_projeto_falhas_30(s: &mut State) {
    new_project_failures(s, 30);
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/03`: the sidebar with the four projects, two with a GitHub repository and a colour,
/// one by hand with a colour and one by hand in the default colour.
fn cores_barra(s: &mut State) {
    s.screen = Screen::Chat;
    s.chat = crate::sample::colored().chat();
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/03`, 1280: the api page with «escolher cor» open from its icon, Turquesa chosen and
/// the focus on Anil.
fn cor_projeto(s: &mut State) {
    use crate::screens::color::{ColorFrom, ColorPopover};
    let notes = crate::sample::colored();
    let api = crate::sample::project_id(&notes, "api");
    page_of(s, &notes, Some(api));
    s.colors.open = Some(ColorPopover {
        project: api,
        from: ColorFrom::Head,
        focus: ibid_core::model::ProjectColor::Indigo,
        on_other: false,
        custom: None,
    });
}

#[cfg(any(test, feature = "scenes"))]
/// Board `projeto/cor`: «Outra cor…» open on api's popover, from the blue it starts at.
fn cor_outra(s: &mut State) {
    cor_projeto(s);
    if let Some(p) = &mut s.colors.open {
        p.custom = Some(crate::screens::color::Custom::from_color(
            ibid_core::model::Rgb::new(0x3A, 0x7B, 0xD5),
        ));
    }
}

#[cfg(any(test, feature = "scenes"))]
/// The api row's menu in the sidebar (right click, Shift F10 or the Menu key), on the chat; at 720
/// the sidebar is open on top.
fn menu_projeto_barra(s: &mut State) {
    cores_barra(s);
    let api = s
        .chat
        .shell
        .projects
        .iter()
        .find(|p| p.name == "api")
        .map(|p| p.id);
    s.projects.row_menu = api;
    s.chat.shell.drawer = true;
}

#[cfg(any(test, feature = "scenes"))]
/// `projeto/03`, 720: the sidebar open on top, «escolher cor» opened from the api row's menu.
fn cor_projeto_estreita(s: &mut State) {
    cor_projeto(s);
    s.chat.shell.drawer = true;
    if let Some(p) = &mut s.colors.open {
        p.from = crate::screens::color::ColorFrom::Row;
    }
}
