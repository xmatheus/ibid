//! The scenes of the item panel (`--snap --scene item…`, board `item/01`): over the site page of
//! `sample::project_01`, or over the chat of `sample::board_09`.

use ibid_core::card::CardLine;
use ibid_core::ids::ClaimId;
use ibid_core::item_page::ItemAction;
use ibid_core::ports::StoreError;
use ibid_core::state::Standing;
use ibid_core::usecases::{ItemError, conclude_item, item_page, restore_item, retract_item};
use pollster::block_on;

use super::{line_of, page_mut, site_page};
use crate::sample::{Item, Notes, reply};
use crate::screens::item::{ItemPanel, action_key};
use crate::screens::picker::{self, Moved, Took, UNDO_FOR};
use crate::screens::project::RowKey;
use crate::state::{Screen, State};
use crate::worker::JobError;

const ANALYTICS: &str = "Remover o Google Analytics de todas as páginas";

/// The panel open on item `id`, already read, with focus returning to `back_to` on close.
fn painel(s: &mut State, notes: &Notes, id: ClaimId, back_to: String) {
    let page = block_on(item_page(notes.store(), id))
        .expect("read the sample item")
        .expect("the sample item exists");
    s.panel = Some(ItemPanel {
        id,
        page: Some(page),
        asked: None,
        acting: None,
        error: None,
        origin_full: false,
        back_to,
        after: None,
        editing: None,
        as_page: false,
    });
}

/// The line of item `text` on the open page, in any list of the section.
fn achar(s: &mut State, text: &str) -> CardLine {
    let p = page_mut(s);
    let read = p.source.clone().expect("the page reads the sample notes");
    let page = read(&crate::sample::every_row()).expect("the page read");
    page.sections
        .iter()
        .flat_map(|x| x.listed.iter().chain(&x.past))
        .find(|l| l.claim.text == text)
        .cloned()
        .expect("the sample item on the page")
}

/// The site page with item `text` chosen and open in the panel; `notes` changes the notes before
/// the page is read.
fn no_site(s: &mut State, text: &str, notes: impl FnOnce(&Notes)) -> (Notes, ClaimId) {
    let (n, project) = crate::sample::project_01();
    notes(&n);
    site_page(s, &n, project);
    let line = achar(s, text);
    let key = escolher(s, &line);
    painel(s, &n, line.claim.id, key);
    (n, line.claim.id)
}

/// Board `item/01`, first screen: the possibly overdue task open beside the list.
pub(super) fn item(s: &mut State) {
    no_site(s, ANALYTICS, |_| {});
}

/// Board `item/04`: the same item as a page (Configurações › Aparência › «Em página»).
pub(super) fn item_pagina(s: &mut State) {
    item(s);
    s.chat.shell.item_opening = ibid_core::usecases::ItemOpening::Page;
    if let Some(p) = s.panel.as_mut() {
        p.as_page = true;
    }
}

/// Board `item/01`, third screen: the panel opened by the text of the card line, in the chat.
pub(super) fn item_no_chat(s: &mut State) {
    let notes = crate::sample::board_09();
    let chat = notes.chat();
    let line = line_of(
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

/// Current, in two projects (notas and api).
pub(super) fn item_dois_projetos(s: &mut State) {
    let notes = crate::sample::board_09();
    let chat = notes.chat();
    let line = line_of(&chat, "Autenticação via gh CLI");
    s.screen = Screen::Chat;
    s.chat = chat;
    painel(s, &notes, line.claim.id, "field".into());
}

/// Replaced: points to the one that holds now.
pub(super) fn item_substituida(s: &mut State) {
    no_site(s, "Lançamento em fevereiro", |_| {});
}

/// Concluded by the note "certificado SSL trocado".
pub(super) fn item_concluida(s: &mut State) {
    no_site(s, "Trocar o certificado SSL do site", |_| {});
}

/// Undone: the item does not hold; «Refazer» brings it back.
pub(super) fn item_desfeita(s: &mut State) {
    no_site(s, "Contratar um fotógrafo para a assembleia", |_| {});
}

/// Pending: waits for the answer to a question; no action.
pub(super) fn item_pendente(s: &mut State) {
    no_site(s, "Prazo do jurídico passa para 22/01", |_| {});
}

/// The 600-letter item: the person with a long name, the 38-letter project, the long origin note
/// and 30 steps in the history. The body scrolls; the bar and the foot stay.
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
            .expect("the note")
            .lines[0]
            .claim
            .id;
        idas_e_voltas(n, id, 14);
    });
}

/// Undoes and redoes item `times` times, one minute between each.
fn idas_e_voltas(n: &Notes, id: ClaimId, times: usize) {
    for _ in 0..times {
        n.clock().advance(60);
        block_on(retract_item(n.store(), n.clock(), id)).expect("undo sample");
        n.clock().advance(60);
        block_on(restore_item(n.store(), n.clock(), id)).expect("redo sample");
    }
}

/// History with eight steps: the newest on top, « · 8 passos» in the title.
pub(super) fn item_historico(s: &mut State) {
    const DOMAIN: &str = "O domínio continua coopsul.com.br";
    let (n, project) = crate::sample::project_01();
    site_page(s, &n, project);
    let id = achar(s, DOMAIN).claim.id;
    idas_e_voltas(&n, id, 3);
    no_site_de(s, &n, project, id);
}

/// The page re-read after changing the notes, with item `id` open.
fn no_site_de(s: &mut State, n: &Notes, project: ibid_core::ids::EntityId, id: ClaimId) {
    site_page(s, n, project);
    let read = page_mut(s)
        .source
        .clone()
        .expect("the page reads the sample notes");
    let line = read(&crate::sample::every_row())
        .and_then(|pg| {
            pg.sections
                .iter()
                .flat_map(|x| x.listed.iter().chain(&x.past))
                .find(|l| l.claim.id == id)
                .cloned()
        })
        .expect("the item on the page");
    let key = escolher(s, &line);
    painel(s, n, id, key);
}

/// Chooses the item's line on the page, with its list open up to it and scrolled into view; returns
/// the line's key.
fn escolher(s: &mut State, line: &CardLine) -> String {
    use crate::screens::project::listed;
    use ibid_core::project_page::SECTION_FIRST;
    let p = page_mut(s);
    let kind = line.claim.kind;
    if !matches!(line.standing, Standing::Current | Standing::Pending(_)) {
        p.past_open.insert(kind);
    }
    let read = p.source.clone().expect("the page reads the sample notes");
    let at = read(&crate::sample::every_row()).and_then(|pg| {
        pg.sections
            .iter()
            .find(|x| x.kind == kind)
            .and_then(|x| listed(x).iter().position(|l| l.claim.id == line.claim.id))
    });
    if let Some(i) = at {
        let shown = p.shown.entry(kind).or_default();
        *shown = (*shown).max((i + 1).saturating_sub(SECTION_FIRST));
    }
    p.page = read(&p.want());
    let row = RowKey::Item(line.claim.id);
    let key = row.key();
    p.selected = Some(row);
    p.reveal = Some(key.clone());
    key
}

const DOMINIO_RENOVAR: &str =
    "Renovar o domínio coopsul.com.br no registro.br (o boleto vai para o email antigo)";

/// The item moved to «financeiro»: the original says where it went, never «substituído por ele
/// mesmo».
pub(super) fn item_movida(s: &mut State) {
    let (n, project) = crate::sample::project_01();
    let copy = mover(&n);
    let page = block_on(item_page(n.store(), copy))
        .expect("read the sample copy")
        .expect("the sample copy");
    let original = ibid_core::item_page::moved_from(&page.line)
        .expect("the original")
        .id;
    site_page(s, &n, project);
    painel(s, &n, original, "field".into());
}

/// The moved copy, in the panel: «Desfazer».
pub(super) fn item_copia_movida(s: &mut State) {
    let (n, project) = crate::sample::project_01();
    let copy = mover(&n);
    site_page(s, &n, project);
    s.chat = n.chat();
    painel(s, &n, copy, "field".into());
}

/// After «Desfazer» on the copy: the panel on the item, back on the site.
pub(super) fn item_movimento_desfeito(s: &mut State) {
    let (n, project) = crate::sample::project_01();
    let copy = mover(&n);
    n.clock().advance(60);
    block_on(retract_item(n.store(), n.clock(), copy)).expect("undo the sample move");
    site_page(s, &n, project);
    let line = achar(s, DOMINIO_RENOVAR);
    let key = escolher(s, &line);
    painel(s, &n, line.claim.id, key);
}

/// «Editar» open on the site's domain renewal, with a word already added at the end.
pub(super) fn item_editando(s: &mut State) {
    no_site(s, DOMINIO_RENOVAR, |_| {});
    if let Some(p) = &mut s.panel {
        let mut field = rune::TextEdit::new(format!("{DOMINIO_RENOVAR} até 10/01"));
        field.focused = true;
        p.editing = Some(crate::screens::item::Editing {
            field,
            asked: None,
            failed: false,
            replaced: false,
        });
    }
}

/// Right after «Salvar»: the panel on the new item, «Editada por você às …» under its text and,
/// on the card, «Desfazer» for 8 s.
pub(super) fn item_editada_agora(s: &mut State) {
    let (n, project) = crate::sample::project_01();
    site_page(s, &n, project);
    let old = achar(s, DOMINIO_RENOVAR).claim.id;
    n.clock().advance(60);
    let now = block_on(ibid_core::usecases::edit_claim(
        n.store(),
        n.clock(),
        old,
        "Renovar o domínio coopsul.com.br até 10/01 (o boleto vai para o email antigo)",
    ))
    .expect("edit sample");
    no_site_de(s, &n, project, now);
    s.moved = Some(Moved {
        was: old,
        now,
        until: s.chat.shell.clock + UNDO_FOR,
        what: Took::Edit,
    });
}

/// Moves the site's domain renewal to «financeiro»; returns the copy.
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
        &crate::sample::every_row(),
    ))
    .expect("the sample page")
    .expect("the sample project")
    .sections
    .iter()
    .flat_map(|x| x.listed.iter())
    .find(|l| l.claim.text == DOMINIO_RENOVAR)
    .expect("the renewal")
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
    .expect("move sample")
}

/// The eight-step history seen in the following year: the dates carry the year.
pub(super) fn item_historico_ano_que_vem(s: &mut State) {
    item_historico(s);
    let next_year = chrono::DateTime::parse_from_rfc3339("2027-01-04T10:00:00Z")
        .expect("sample date")
        .to_utc();
    s.chat.shell.now = next_year;
}

/// «Mover» open: the same list as board 09, attached to the button.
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
        .expect("the item in the panel");
    s.picker = picker::new(&line, &action_key(ItemAction::Move));
}

/// Could not conclude: the item stays as it was, and «Concluir» becomes «Tentar de novo».
pub(super) fn item_nao_concluida(s: &mut State) {
    no_site(s, ANALYTICS, |_| {});
    if let Some(p) = &mut s.panel {
        p.error = Some((
            ItemAction::Complete,
            JobError::Item(ItemError::Store(StoreError::Backend("disco cheio".into()))),
        ));
    }
}

/// Right after concluding: «Desfazer» stays 8 s in place of the actions.
pub(super) fn item_concluida_agora(s: &mut State) {
    let (n, project) = crate::sample::project_01();
    site_page(s, &n, project);
    let id = achar(s, ANALYTICS).claim.id;
    n.clock().advance(60);
    block_on(conclude_item(n.store(), n.clock(), id)).expect("conclude sample");
    no_site_de(s, &n, project, id);
    s.moved = Some(Moved {
        was: id,
        now: id,
        until: s.chat.shell.clock + UNDO_FOR,
        what: Took::Completion,
    });
}

/// The item shown as a page, the setting kept.
fn em_pagina(s: &mut State) {
    s.chat.shell.item_opening = ibid_core::usecases::ItemOpening::Page;
    if let Some(p) = s.panel.as_mut() {
        p.as_page = true;
    }
}

/// The page with two columns: the long text (6 lines and more) and 30 steps of history, which
/// scroll with the page.
pub(super) fn item_pagina_longa(s: &mut State) {
    item_longo(s);
    em_pagina(s);
}

/// The page with «Editar» open: the field takes the text's place in the main column.
pub(super) fn item_pagina_editando(s: &mut State) {
    item_editando(s);
    em_pagina(s);
}

/// The page right after editing: the 8 s strip over the field at the foot.
pub(super) fn item_pagina_editada_agora(s: &mut State) {
    item_editada_agora(s);
    em_pagina(s);
}

/// Right after «Excluir» in the panel: the item crossed out, «Excluída», and the 8 s strip with
/// «Desfazer».
pub(super) fn item_excluida_agora(s: &mut State) {
    let (n, project) = crate::sample::project_01();
    site_page(s, &n, project);
    let line = achar(s, ANALYTICS);
    let id = line.claim.id;
    let key = escolher(s, &line);
    n.clock().advance(60);
    block_on(ibid_core::usecases::delete_item(n.store(), n.clock(), id)).expect("delete sample");
    // The page as the worker reads it again: the item has left its list; the panel stays on it.
    site_page(s, &n, project);
    painel(s, &n, id, key);
    s.moved = Some(Moved {
        was: id,
        now: id,
        until: s.chat.shell.clock + UNDO_FOR,
        what: Took::Delete,
    });
}
