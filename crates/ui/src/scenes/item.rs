//! As cenas do painel do item (`--snap --scene item…`, board `item/01`): sobre a página do site
//! de `sample::project_01`, ou sobre o chat de `sample::board_09`.

use ibid_core::card::CardLine;
use ibid_core::ids::ClaimId;
use ibid_core::item_page::ItemAction;
use ibid_core::ports::StoreError;
use ibid_core::state::Standing;
use ibid_core::usecases::{ItemError, conclude_item, item_page, restore_item, retract_item};
use pollster::block_on;

use super::{linha, pagina_do_site, pagina_mut};
use crate::sample::{Item, Notes, reply};
use crate::screens::item::{ItemPanel, action_key};
use crate::screens::picker::{self, Moved, Took, UNDO_FOR};
use crate::screens::project::RowKey;
use crate::state::{Screen, State};
use crate::worker::JobError;

const ANALYTICS: &str = "Remover o Google Analytics de todas as páginas";

/// O painel aberto no item `id`, já lido, com o foco voltando a `back_to` ao fechar.
fn painel(s: &mut State, notes: &Notes, id: ClaimId, back_to: String) {
    let page = block_on(item_page(notes.store(), id))
        .expect("ler o item de exemplo")
        .expect("o item de exemplo existe");
    s.panel = Some(ItemPanel {
        id,
        page: Some(page),
        asked: None,
        acting: None,
        error: None,
        origin_full: false,
        back_to,
        after: None,
    });
}

/// A linha do item `text` na página aberta, em qualquer lista da seção.
fn achar(s: &mut State, text: &str) -> CardLine {
    let p = pagina_mut(s);
    let page = p.page.as_ref().expect("a página lida");
    page.sections
        .iter()
        .flat_map(|x| {
            x.current
                .iter()
                .chain(&x.pending)
                .chain(&x.replaced)
                .chain(&x.concluded)
                .chain(&x.undone)
        })
        .find(|l| l.claim.text == text)
        .cloned()
        .expect("o item de exemplo na página")
}

/// A página do site com o item `text` escolhido e aberto no painel; `notes` muda as notas
/// antes de a página ser lida.
fn no_site(s: &mut State, text: &str, notes: impl FnOnce(&Notes)) -> (Notes, ClaimId) {
    let (n, project) = crate::sample::project_01();
    notes(&n);
    pagina_do_site(s, &n, project);
    let line = achar(s, text);
    let key = escolher(s, &line);
    painel(s, &n, line.claim.id, key);
    (n, line.claim.id)
}

/// Board `item/01`, primeira tela: a tarefa possivelmente vencida aberta ao lado da lista.
pub(super) fn item(s: &mut State) {
    no_site(s, ANALYTICS, |_| {});
}

/// Board `item/01`, terceira tela: o painel aberto pelo texto da linha do cartão, no chat.
pub(super) fn item_no_chat(s: &mut State) {
    let notes = crate::sample::board_09();
    let chat = notes.chat();
    let line = linha(
        &chat,
        "Autenticação por OAuth device flow, no lugar do gh CLI",
    );
    s.screen = Screen::Chat;
    s.chat = chat;
    let i = s
        .chat
        .stream
        .cards
        .iter()
        .find(|c| c.message.id == line.claim.message)
        .and_then(|c| c.lines.iter().position(|l| l.claim.id == line.claim.id))
        .unwrap_or(0);
    let key = format!("what-{}-{i}", line.claim.message.0);
    painel(s, &notes, line.claim.id, key);
}

/// Atual, em dois projetos (notas e api).
pub(super) fn item_dois_projetos(s: &mut State) {
    let notes = crate::sample::board_09();
    let chat = notes.chat();
    let line = linha(&chat, "Autenticação via gh CLI");
    s.screen = Screen::Chat;
    s.chat = chat;
    painel(s, &notes, line.claim.id, "field".into());
}

/// Substituída: aponta para a que vale agora.
pub(super) fn item_substituida(s: &mut State) {
    no_site(s, "Lançamento em fevereiro", |_| {});
}

/// Concluída pela nota "certificado SSL trocado".
pub(super) fn item_concluida(s: &mut State) {
    no_site(s, "Trocar o certificado SSL do site", |_| {});
}

/// Desfeita: o item não vale; «Refazer» o traz de volta.
pub(super) fn item_desfeita(s: &mut State) {
    no_site(s, "Contratar um fotógrafo para a assembleia", |_| {});
}

/// Pendente: espera a resposta a uma pergunta; nenhuma ação.
pub(super) fn item_pendente(s: &mut State) {
    no_site(s, "Prazo do jurídico passa para 22/01", |_| {});
}

/// O item de 600 letras: a pessoa de nome longo, o projeto de 38, a nota de origem longa e 30
/// passos no histórico. O corpo rola; a barra e o pé ficam.
pub(super) const LONGO: &str = "Conferir com a Maria Fernanda de Albuquerque Santos se as autorizações de imagem da assembleia de 2025 valem para o site novo ou se precisam ser assinadas de novo, porque o termo antigo falava só em \"material impresso e murais da sede\" e o jurídico acha que isso não cobre publicação na internet, principalmente das fotos com crianças, que pedem a assinatura dos dois responsáveis; se for preciso assinar de novo, combinar com a secretaria uma mesa na entrada da próxima assembleia, imprimir os termos novos com antecedência, separar as fotos por família e só publicar no site as que tiverem a autorização nova digitalizada e guardada na pasta do jurídico";

pub(super) fn item_longo(s: &mut State) {
    no_site(s, LONGO, |n| {
        let msg = n.note(
            &format!(
                "falei com o jurídico sobre as fotos da assembleia, eles acham que o termo antigo não cobre internet. precisa ver com a @\"Maria Fernanda de Albuquerque Santos\" se assina de novo, principalmente as fotos com criança. antes de 15/01 porque o site sai em março #{}",
                crate::sample::SITE
            ),
            Some(Ok(reply(
                &[Item {
                    people: &["Maria Fernanda de Albuquerque Santos"],
                    due: Some("2027-01-15"),
                    ..crate::sample::item("task", LONGO, &[crate::sample::SITE])
                }],
                &[],
                None,
            ))),
        );
        let id = n
            .chat()
            .stream
            .cards
            .iter()
            .find(|c| c.message.id == msg)
            .expect("a nota")
            .lines[0]
            .claim
            .id;
        idas_e_voltas(n, id, 14);
    });
}

/// Desfaz e refaz o item `times` vezes, um minuto entre cada uma.
fn idas_e_voltas(n: &Notes, id: ClaimId, times: usize) {
    for _ in 0..times {
        n.clock().advance(60);
        block_on(retract_item(n.store(), n.clock(), id)).expect("desfazer exemplo");
        n.clock().advance(60);
        block_on(restore_item(n.store(), n.clock(), id)).expect("refazer exemplo");
    }
}

/// Histórico com oito passos: o mais novo em cima, « · 8 passos» no título.
pub(super) fn item_historico(s: &mut State) {
    const DOMINIO: &str = "O domínio continua coopsul.com.br";
    let (n, project) = crate::sample::project_01();
    pagina_do_site(s, &n, project);
    let id = achar(s, DOMINIO).claim.id;
    idas_e_voltas(&n, id, 3);
    no_site_de(s, &n, project, id);
}

/// A página relida depois de mudar as notas, com o item `id` aberto.
fn no_site_de(s: &mut State, n: &Notes, project: ibid_core::ids::EntityId, id: ClaimId) {
    pagina_do_site(s, n, project);
    let line = pagina_mut(s)
        .page
        .as_ref()
        .and_then(|pg| {
            pg.sections
                .iter()
                .flat_map(|x| x.current.iter().chain(&x.concluded))
                .find(|l| l.claim.id == id)
                .cloned()
        })
        .expect("o item na página");
    let key = escolher(s, &line);
    painel(s, n, id, key);
}

/// Escolhe a linha do item na página, com a lista dele aberta até ela e rolada até a vista;
/// devolve a chave da linha.
fn escolher(s: &mut State, line: &CardLine) -> String {
    use crate::screens::project::listed;
    use ibid_core::project_page::SECTION_FIRST;
    let p = pagina_mut(s);
    let kind = line.claim.kind;
    if !matches!(line.standing, Standing::Current | Standing::Pending(_)) {
        p.past_open.insert(kind);
    }
    let at = p.page.as_ref().and_then(|pg| {
        pg.sections
            .iter()
            .find(|x| x.kind == kind)
            .and_then(|x| listed(x).iter().position(|l| l.claim.id == line.claim.id))
    });
    if let Some(i) = at {
        let shown = p.shown.entry(kind).or_default();
        *shown = (*shown).max((i + 1).saturating_sub(SECTION_FIRST));
    }
    let row = RowKey::Item(line.claim.id);
    let key = row.key();
    p.selected = Some(row);
    p.reveal = Some(key.clone());
    key
}

const DOMINIO_RENOVAR: &str =
    "Renovar o domínio coopsul.com.br no registro.br (o boleto vai para o email antigo)";

/// O item movido para «financeiro»: o original diz para onde foi, nunca «substituído por ele
/// mesmo».
pub(super) fn item_movida(s: &mut State) {
    let (n, project) = crate::sample::project_01();
    let copy = mover(&n);
    let page = block_on(item_page(n.store(), copy))
        .expect("ler a cópia de exemplo")
        .expect("a cópia de exemplo");
    let original = ibid_core::item_page::moved_from(&page.line)
        .expect("o original")
        .id;
    pagina_do_site(s, &n, project);
    painel(s, &n, original, "field".into());
}

/// A cópia movida, no painel: «Desfazer o movimento».
pub(super) fn item_copia_movida(s: &mut State) {
    let (n, project) = crate::sample::project_01();
    let copy = mover(&n);
    pagina_do_site(s, &n, project);
    s.chat = n.chat();
    painel(s, &n, copy, "field".into());
}

/// Depois de «Desfazer o movimento» na cópia: o painel no item, de volta ao site.
pub(super) fn item_movimento_desfeito(s: &mut State) {
    let (n, project) = crate::sample::project_01();
    let copy = mover(&n);
    n.clock().advance(60);
    block_on(retract_item(n.store(), n.clock(), copy)).expect("desfazer o movimento exemplo");
    pagina_do_site(s, &n, project);
    let line = achar(s, DOMINIO_RENOVAR);
    let key = escolher(s, &line);
    painel(s, &n, line.claim.id, key);
}

/// Move a renovação do domínio do site para «financeiro»; devolve a cópia.
fn mover(n: &Notes) -> ClaimId {
    use crate::sample::{SITE, project_id};
    use ibid_core::ports::Clock;
    n.project("financeiro");
    let site = project_id(n, SITE);
    let to = project_id(n, "financeiro");
    let id = block_on(ibid_core::usecases::project_page(
        n.store(),
        site,
        n.clock().now(),
    ))
    .expect("a página de exemplo")
    .expect("o projeto de exemplo")
    .sections
    .iter()
    .flat_map(|x| x.current.iter())
    .find(|l| l.claim.text == DOMINIO_RENOVAR)
    .expect("a renovação")
    .claim
    .id;
    n.clock().advance(60);
    block_on(ibid_core::usecases::move_claim(
        n.store(),
        n.clock(),
        id,
        site,
        to,
    ))
    .expect("mover exemplo")
}

/// O histórico de oito passos visto no ano seguinte: as datas levam o ano.
pub(super) fn item_historico_ano_que_vem(s: &mut State) {
    item_historico(s);
    let next_year = chrono::DateTime::parse_from_rfc3339("2027-01-04T10:00:00Z")
        .expect("data de exemplo")
        .to_utc();
    s.chat.shell.now = next_year;
}

/// «Mover» aberto: a mesma lista do board 09, presa ao botão.
pub(super) fn item_mover(s: &mut State) {
    no_site(
        s,
        "Renovar o domínio coopsul.com.br no registro.br (o boleto vai para o email antigo)",
        |_| {},
    );
    let line = s
        .panel
        .as_ref()
        .and_then(|p| p.page.as_ref())
        .map(|p| p.line.clone())
        .expect("o item no painel");
    s.picker = picker::new(&line, &action_key(ItemAction::Move));
}

/// Não deu para concluir: o item fica como estava, e «Concluir» vira «Tentar de novo».
pub(super) fn item_nao_concluida(s: &mut State) {
    no_site(s, ANALYTICS, |_| {});
    if let Some(p) = &mut s.panel {
        p.error = Some((
            ItemAction::Complete,
            JobError::Item(ItemError::Store(StoreError::Backend("disco cheio".into()))),
        ));
    }
}

/// Logo depois de concluir: «Desfazer» fica 8 s no lugar das ações.
pub(super) fn item_concluida_agora(s: &mut State) {
    let (n, project) = crate::sample::project_01();
    pagina_do_site(s, &n, project);
    let id = achar(s, ANALYTICS).claim.id;
    n.clock().advance(60);
    block_on(conclude_item(n.store(), n.clock(), id)).expect("concluir exemplo");
    no_site_de(s, &n, project, id);
    s.moved = Some(Moved {
        was: id,
        now: id,
        until: s.chat.shell.clock + UNDO_FOR,
        what: Took::Completion,
    });
}
