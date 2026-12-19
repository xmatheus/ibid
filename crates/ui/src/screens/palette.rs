//! A busca (`Ctrl K`, board `busca/01`): uma lista presa no alto da janela, sobre qualquer tela
//! menos a de erro. Busca itens, projetos e pessoas na thread de buscar (só a consulta mais nova
//! roda); uma pessoa escolhida vira filtro, não uma tela.

use ibid_core::card::CardLine;
use ibid_core::ids::{ClaimId, EntityId};
use ibid_core::palette::{Found, PaletteQuery};
use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::i18n::T;
use crate::nav::{Dest, go};
use crate::state::{Recent, State};
use crate::worker::{Job, Seq};

/// A chave do campo da busca.
pub const FIELD: &str = "palette-field";

/// Quantos abertos pela busca a seção «Recentes» guarda.
const RECENTS: usize = 5;

pub struct Palette {
    pub field: TextEdit,
    /// A pessoa do filtro: só os itens que a citam.
    pub person: Option<(EntityId, String)>,
    /// A última resposta que valeu; fica à mostra enquanto a próxima não chega.
    pub found: Option<Found>,
    /// O texto que achou `found`: os trechos em negrito saem dele, não do que se digita agora.
    pub found_for: String,
    /// A busca pedida por último, ainda sem resposta.
    pub asked: Option<Seq>,
    pub selected: usize,
    /// Quem tinha o foco ao abrir: recebe de volta ao fechar.
    pub back_to: Option<String>,
    /// A última busca pedida não deu: a lista diz isso no lugar das linhas.
    pub failed: bool,
}

/// Uma linha da lista.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    /// «Ir para»: o destino e o nome.
    Go(Dest, String),
    Project(EntityId, String),
    /// A pessoa e quantos itens em vigor a citam.
    Person(EntityId, String, usize),
    Item(Box<CardLine>),
    Recent(Recent),
}

/// A chave da linha `i`.
pub fn row_key(i: usize) -> String {
    format!("palette-row-{i}")
}

/// Abre a busca com o campo vazio e o foco nele. Fecha o que estava aberto por cima (barra
/// lateral, menus); com o diálogo de apagar aberto, não abre: a confirmação fica na frente.
pub fn open(s: &mut State, tx: &mut Tx) {
    if !s.screen.live() || s.palette.is_some() || s.chat.stream.purge.is_some() {
        return;
    }
    let back_to = tx.focused().map(str::to_owned);
    s.chat.shell.drawer = false;
    s.chat.stream.menu = None;
    s.settings.model_menu = None;
    let mut field = TextEdit::new("");
    field.focused = true;
    s.palette = Some(Palette {
        field,
        person: None,
        found: None,
        found_for: String::new(),
        asked: None,
        selected: 0,
        back_to,
        failed: false,
    });
    tx.focus_when_shown(FIELD, false);
}

/// Fecha a busca e devolve o foco a quem o tinha ao abrir (ou ao campo de escrever).
pub fn close(s: &mut State, tx: &mut Tx) {
    if let Some(p) = s.palette.take() {
        tx.focus(p.back_to.as_deref().unwrap_or("field"), false);
    }
}

/// O texto mudou: pede a busca. A lista continua mostrando a resposta anterior até a nova chegar.
pub fn changed(s: &mut State) {
    ask(s);
}

/// Pede a busca do texto e da pessoa de agora; sem nenhum dos dois, a lista volta às seções do
/// campo vazio sem pedir nada.
fn ask(s: &mut State) {
    let Some(p) = &mut s.palette else {
        return;
    };
    p.failed = false;
    if p.field.text.trim().is_empty() && p.person.is_none() {
        p.found = None;
        p.asked = None;
        p.selected = 0;
        return;
    }
    let q = PaletteQuery {
        text: p.field.text.clone(),
        person: p.person.as_ref().map(|(id, _)| *id),
    };
    if let Some(seq) = s.worker.as_ref().and_then(|w| w.send(Job::Find(q)).ok()) {
        p.asked = Some(seq);
        s.finds.insert(seq);
    }
}

/// A resposta da busca `seq`: entra só se é a do último pedido, e o leitor de tela ouve o total
/// (ou que nada foi achado). As mais antigas não respondem mais (a thread de buscar as pulou).
pub fn landed(s: &mut State, tx: &mut Tx, seq: Seq, found: Found) {
    s.finds.retain(|&f| f > seq);
    let tr = T(s.lang);
    if let Some(p) = &mut s.palette
        && p.asked == Some(seq)
    {
        p.found_for = p.field.text.trim().to_owned();
        p.found = Some(found);
        p.asked = None;
        p.selected = 0;
        p.failed = false;
        let heard = total_text(p, &tr).unwrap_or_else(|| tr.nothing_with(&searched(p)));
        tx.announce(heard, rune::LiveRegion::Polite);
    }
}

/// A busca `seq` não deu: a lista sai e diz que a busca falhou. Nunca vira erro no campo.
pub fn failed(s: &mut State, seq: Seq) {
    s.finds.retain(|&f| f > seq);
    if let Some(p) = &mut s.palette
        && p.asked == Some(seq)
    {
        p.asked = None;
        p.found = None;
        p.failed = true;
    }
}

/// O que foi buscado, para «Nada com …»: o texto, ou `@pessoa` quando só ela filtra.
pub fn searched(p: &Palette) -> String {
    match (&p.person, p.found_for.is_empty()) {
        (Some((_, name)), true) => format!("@{name}"),
        _ => p.found_for.clone(),
    }
}

/// O total do pé («8 resultados», «mais de 200 resultados»); `None` sem resultado nenhum.
pub fn total_text(p: &Palette, tr: &T) -> Option<String> {
    let f = p.found.as_ref()?;
    if f.items.is_empty() && f.projects.is_empty() && f.people.is_empty() {
        return None;
    }
    Some(if f.capped {
        tr.results_over()
    } else if p.person.is_some() {
        tr.results(f.total)
    } else {
        tr.results(f.total + f.projects.len() + f.people.len())
    })
}

/// As linhas na ordem da lista, cada uma com o título da seção que começa nela.
pub fn rows(p: &Palette, s: &State, tr: &T) -> Vec<(Option<String>, Row)> {
    let mut out = Vec::new();
    let mut section = |title: String, rows: Vec<Row>| {
        for (i, r) in rows.into_iter().enumerate() {
            out.push(((i == 0).then(|| title.clone()), r));
        }
    };
    if p.field.text.trim().is_empty() && p.person.is_none() {
        section(
            tr.section_recent().into(),
            s.recent.iter().cloned().map(Row::Recent).collect(),
        );
        section(
            tr.section_go().into(),
            vec![
                Row::Go(Dest::Chat, tr.chat().into()),
                Row::Go(Dest::Inbox, tr.inbox().into()),
                Row::Go(Dest::Settings, tr.settings().into()),
                Row::Go(Dest::NewProject, tr.new_project().into()),
            ],
        );
        return out;
    }
    let Some(f) = &p.found else {
        return out;
    };
    let items = || {
        f.items
            .iter()
            .map(|l| Row::Item(Box::new(l.clone())))
            .collect()
    };
    if let Some((_, name)) = &p.person {
        section(tr.items_of(name, &tr.total(f.total, f.capped)), items());
        return out;
    }
    section(
        tr.projects().into(),
        f.projects
            .iter()
            .map(|r| Row::Project(r.id, r.name.clone()))
            .collect(),
    );
    section(
        tr.section_people().into(),
        f.people
            .iter()
            .map(|(e, n)| Row::Person(e.id, e.name.clone(), *n))
            .collect(),
    );
    let title = if f.total > f.items.len() {
        tr.section_count(tr.section_items(), &tr.total(f.total, f.capped))
    } else {
        tr.section_items().into()
    };
    section(title, items());
    out
}

/// Tab: a primeira linha da próxima seção (`back`: da anterior), dando a volta.
pub fn next_section(rows: &[(Option<String>, Row)], from: usize, back: bool) -> usize {
    let starts: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, (title, _))| title.is_some())
        .map(|(i, _)| i)
        .collect();
    let (Some(&first), Some(&last)) = (starts.first(), starts.last()) else {
        return 0;
    };
    if back {
        let here = starts.iter().rev().find(|&&i| i <= from).copied();
        let here = here.unwrap_or(first);
        starts
            .iter()
            .rev()
            .find(|&&i| i < here)
            .copied()
            .unwrap_or(last)
    } else {
        starts.iter().find(|&&i| i > from).copied().unwrap_or(first)
    }
}

/// As teclas com a busca aberta (`App::on_key_capture`, antes do campo): ↑ ↓ escolhem dando a
/// volta, Enter abre, Tab pula de seção (Shift Tab volta) e nunca sai da busca, Backspace no
/// texto vazio tira a pessoa do filtro. O resto vai para o campo.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // A tela de erro não tem busca: uma que ficou aberta sai sem pegar a tecla.
    if !s.screen.live() {
        s.palette = None;
        return false;
    }
    let Some(p) = &s.palette else {
        return false;
    };
    if ev.mods.ctrl || ev.mods.alt || ev.mods.cmd || ev.mods.logo {
        return false;
    }
    let all = rows(p, s, &T(s.lang));
    let n = all.len();
    let selected = p.selected.min(n.saturating_sub(1));
    let to = match ev.key {
        Key::Down | Key::Up if n == 0 => return true,
        Key::Down => (selected + 1) % n,
        Key::Up => (selected + n - 1) % n,
        Key::Tab if n == 0 => return true,
        Key::Tab => next_section(&all, selected, ev.mods.shift),
        Key::Enter => {
            if let Some((_, row)) = all.into_iter().nth(selected) {
                choose(s, tx, row);
            }
            return true;
        }
        Key::Backspace if p.field.text.is_empty() && p.person.is_some() => {
            if let Some(p) = &mut s.palette {
                p.person = None;
                p.found = None;
            }
            ask(s);
            return true;
        }
        _ => return false,
    };
    if let Some(p) = &mut s.palette {
        p.selected = to;
    }
    tx.scroll_into_view(row_key(to));
    true
}

/// Um clique na linha `i`.
pub fn pick(s: &mut State, tx: &mut Tx, i: usize) {
    let Some(p) = &s.palette else {
        return;
    };
    if let Some((_, row)) = rows(p, s, &T(s.lang)).into_iter().nth(i) {
        choose(s, tx, row);
    }
}

/// Abre a linha: um destino ou um projeto vai para a tela dele; uma pessoa vira o filtro; um
/// item abre (`open_item`). Projetos, pessoas e itens entram nos recentes.
pub fn choose(s: &mut State, tx: &mut Tx, row: Row) {
    match row {
        Row::Go(dest, _) => {
            // «Novo projeto» abre por cima: fechado, ele devolve o foco a quem abriu a busca.
            let opener = s.palette.as_ref().and_then(|p| p.back_to.clone());
            close(s, tx);
            go(s, tx, dest);
            if let Some(n) = &mut s.new_project {
                n.back_to = opener;
            }
        }
        Row::Project(id, name) | Row::Recent(Recent::Project(id, name)) => {
            remember(s, Recent::Project(id, name));
            close(s, tx);
            go(s, tx, Dest::Project(id));
        }
        Row::Person(id, name, _) | Row::Recent(Recent::Person(id, name)) => {
            remember(s, Recent::Person(id, name.clone()));
            if let Some(p) = &mut s.palette {
                p.person = Some((id, name));
                p.field.clear();
                p.selected = 0;
                // Nada da consulta anterior fica sob o título da pessoa.
                p.found = None;
                p.found_for.clear();
            }
            ask(s);
        }
        Row::Item(line) | Row::Recent(Recent::Item(line)) => {
            let id = line.claim.id;
            // Ao fechar o painel, o foco volta a quem o tinha antes da busca.
            let back = s.palette.as_ref().and_then(|p| p.back_to.clone());
            remember(s, Recent::Item(line));
            close(s, tx);
            open_item(s, tx, id, back.as_deref().unwrap_or("field"));
        }
    }
}

/// Abre o item `claim` no painel do item, sobre a tela atual; ao fechar, o foco vai a `back_to`.
pub fn open_item(s: &mut State, tx: &mut Tx, claim: ClaimId, back_to: &str) {
    crate::screens::item::open(s, tx, claim, back_to);
}

/// A mensagem do cartão mudou: os itens dela nos recentes ficam como estão agora.
pub fn refresh_recent(s: &mut State, card: &ibid_core::card::Card) {
    for r in &mut s.recent {
        if let Recent::Item(l) = r
            && let Some(now) = card
                .lines
                .iter()
                .chain(&card.undone_lines)
                .find(|n| n.claim.id == l.claim.id)
        {
            **l = now.clone();
        }
    }
}

/// O item `was` foi movido: o recente passa a abrir a cópia `now`, a que vale.
// shortcut: o texto e os projetos do recente ficam os de antes até a busca achar a cópia de
// novo; o painel aberto por ele lê a cópia inteira.
pub fn moved_recent(s: &mut State, was: ClaimId, now: ClaimId) {
    for r in &mut s.recent {
        if let Recent::Item(l) = r
            && l.claim.id == was
        {
            l.claim.id = now;
        }
    }
}

/// A mensagem `id` foi apagada: os itens dela saem dos recentes.
pub fn forget_message(s: &mut State, id: ibid_core::ids::MessageId) {
    s.recent
        .retain(|r| !matches!(r, Recent::Item(l) if l.claim.message == id));
}

/// A barra lateral mudou: os projetos que saíram dela saem dos recentes.
// shortcut: uma pessoa só some do banco numa junção de entidades, que a janela não faz; se a
// janela passar a juntar pessoas, os recentes delas saem aqui também.
pub fn forget_gone_projects(s: &mut State) {
    let projects = &s.chat.shell.projects;
    s.recent.retain(|r| match r {
        Recent::Project(id, _) => projects.iter().any(|p| p.id == *id),
        _ => true,
    });
}

/// Põe `r` no começo dos recentes, sem repetir, no máximo `RECENTS`.
fn remember(s: &mut State, r: Recent) {
    let id = |r: &Recent| match r {
        Recent::Project(id, _) | Recent::Person(id, _) => id.0,
        Recent::Item(line) => line.claim.id.0,
    };
    s.recent.retain(|x| id(x) != id(&r));
    s.recent.insert(0, r);
    s.recent.truncate(RECENTS);
}

/// As notas da busca do board: projetos, duas pessoas e itens com «mar», dois deles que não
/// valem mais (um substituído, um concluído). Para as cenas e os testes.
#[cfg(any(test, feature = "scenes"))]
pub(crate) mod sample {
    use ibid_core::ids::MessageId;
    use ibid_core::palette::{Found, PaletteQuery};
    use ibid_core::usecases::find;
    use pollster::block_on;

    use crate::sample::{Item, Notes, RELATORIOS, SITE, item, reply};

    pub(crate) const MARKETING: &str = "marketing-cooperativa-2027";
    pub(crate) const MARIA: &str = "Maria Fernanda de Albuquerque Santos";
    pub(crate) const MARCOS: &str = "Marcos Tavares";

    /// As notas e a mensagem de «Lançamento passa para março de 2027».
    pub(crate) fn notes() -> (Notes, MessageId) {
        let n = Notes::new();
        for p in [SITE, MARKETING, RELATORIOS, "infra"] {
            n.project(p);
        }
        let ok = |items: &[Item], rel: &[(&str, usize, &str)]| Some(Ok(reply(items, rel, None)));
        let tag = format!("#{SITE}");
        n.at("2026-12-02T12:00:00Z");
        n.note(
            &format!("{tag} lançamento no fim de março, junto da assembleia"),
            ok(
                &[item(
                    "decision",
                    "Lançamento no fim de março, junto da assembleia",
                    &[SITE],
                )],
                &[],
            ),
        );
        n.at("2026-12-05T12:00:00Z");
        let launch = n.note(
            &format!("{tag} o lançamento passa para março de 2027, não no fim de março"),
            ok(
                &[item(
                    "decision",
                    "Lançamento passa para março de 2027",
                    &[SITE],
                )],
                &[("supersedes", 0, "k1")],
            ),
        );
        n.at("2026-12-08T12:00:00Z");
        n.note(
            &format!("{tag} @Maria marca a sessão de fotos da assembleia"),
            ok(
                &[Item {
                    people: &[MARIA],
                    ..item("task", "Marcar a sessão de fotos da assembleia", &[SITE])
                }],
                &[],
            ),
        );
        n.at("2026-12-10T12:00:00Z");
        n.note(
            &format!("{tag} a sessão de fotos da assembleia foi feita"),
            ok(
                &[Item {
                    people: &[MARIA],
                    ..item("fact", "A sessão de fotos da assembleia foi feita", &[SITE])
                }],
                &[("concludes", 0, "k1")],
            ),
        );
        n.at("2026-12-11T12:00:00Z");
        n.note(
            "a Maria marca a reunião do conselho fiscal de janeiro",
            ok(
                &[Item {
                    people: &[MARIA],
                    ..item(
                        "task",
                        "Marcar a reunião do conselho fiscal de janeiro",
                        &[RELATORIOS],
                    )
                }],
                &[],
            ),
        );
        n.at("2026-12-12T12:00:00Z");
        n.note(
            &format!("{tag} fotos da assembleia de março só com autorização assinada"),
            ok(
                &[item(
                    "fact",
                    "Fotos da assembleia de março só com autorização assinada",
                    &[SITE],
                )],
                &[],
            ),
        );
        n.at("2026-12-13T12:00:00Z");
        n.note(
            "a Maria manda as fotos com as autorizações",
            ok(
                &[Item {
                    people: &[MARIA],
                    ..item(
                        "task",
                        "Mandar as fotos da assembleia com as autorizações assinadas",
                        &[SITE],
                    )
                }],
                &[],
            ),
        );
        n.at("2026-12-14T12:00:00Z");
        n.note(
            "o Marcos revisa o texto da página de adesão",
            ok(
                &[Item {
                    people: &[MARCOS],
                    ..item("task", "Revisar o texto da página de adesão", &[MARKETING])
                }],
                &[],
            ),
        );
        n.at("2026-12-18T17:06:00Z");
        (n, launch)
    }

    /// O que a busca acha nas notas, como a thread de buscar responderia.
    pub(crate) fn found(n: &Notes, text: &str, person: Option<&str>) -> Found {
        let person = person.map(|name| {
            use ibid_core::model::EntityKind;
            use ibid_core::ports::Store;
            block_on(n.store().entity_by_name(EntityKind::Person, name))
                .expect("ler a pessoa de exemplo")
                .expect("a pessoa de exemplo existe")
                .id
        });
        let q = PaletteQuery {
            text: text.into(),
            person,
        };
        block_on(find(n.store(), &q)).expect("buscar nas notas de exemplo")
    }
}

#[cfg(test)]
mod tests {
    use ibid_core::palette::Found;
    use rune::TextEdit;

    use super::sample::{MARCOS, MARIA, MARKETING, found, notes};
    use super::{Palette, Row, next_section, remember, rows};
    use crate::i18n::{Lang, T};
    use crate::nav::Dest;
    use crate::state::{Recent, State};
    use crate::testing::chat_state;

    fn palette(text: &str, found: Option<Found>) -> Palette {
        Palette {
            field: TextEdit::new(text),
            person: None,
            found,
            found_for: text.into(),
            asked: None,
            selected: 0,
            back_to: None,
            failed: false,
        }
    }

    fn titles(all: &[(Option<String>, Row)]) -> Vec<(usize, String)> {
        all.iter()
            .enumerate()
            .filter_map(|(i, (t, _))| t.clone().map(|t| (i, t)))
            .collect()
    }

    #[test]
    fn the_empty_field_without_recents_starts_at_go_to() {
        let s = chat_state(Default::default());
        let tr = T(Lang::Pt);
        let all = rows(&palette("  ", None), &s, &tr);
        assert_eq!(titles(&all), [(0, "Ir para".to_owned())]);
        let go: Vec<_> = all.iter().map(|(_, r)| r.clone()).collect();
        assert_eq!(
            go,
            [
                Row::Go(Dest::Chat, "Chat".into()),
                Row::Go(Dest::Inbox, "Notas sem projeto".into()),
                Row::Go(Dest::Settings, "Ajustes".into()),
                Row::Go(Dest::NewProject, "Novo projeto".into()),
            ]
        );
    }

    #[test]
    fn with_recents_they_come_first() {
        let (n, _) = notes();
        let mut s: State = chat_state(n.chat());
        let id = s.chat.shell.projects[0].id;
        s.recent = vec![Recent::Project(id, "água viva".into())];
        let all = rows(&palette("", None), &s, &T(Lang::Pt));
        assert_eq!(
            titles(&all),
            [(0, "Recentes".to_owned()), (1, "Ir para".to_owned())]
        );
        assert_eq!(
            all[0].1,
            Row::Recent(Recent::Project(id, "água viva".into()))
        );
    }

    #[test]
    fn a_found_with_projects_people_and_items_yields_three_titled_sections_in_order() {
        let (n, _) = notes();
        let s = chat_state(n.chat());
        let f = found(&n, "mar", None);
        assert_eq!(f.projects.len(), 1);
        assert_eq!(f.people.len(), 2);
        let all = rows(&palette("mar", Some(f.clone())), &s, &T(Lang::Pt));
        assert_eq!(
            titles(&all),
            [
                (0, "Projetos".to_owned()),
                (1, "Pessoas".to_owned()),
                (3, "Itens".to_owned())
            ]
        );
        assert!(matches!(&all[0].1, Row::Project(_, name) if name == MARKETING));
        // Por nome: «Marcos» antes de «Maria».
        assert!(matches!(&all[1].1, Row::Person(_, name, 1) if name == MARCOS));
        assert!(
            matches!(&all[2].1, Row::Person(_, name, 3) if name == MARIA),
            "{:?}",
            all[2].1
        );
        assert_eq!(all.len(), 3 + f.items.len());

        // Mais itens do que os mostrados: o total no título.
        let mut more = f;
        more.total = 46;
        let all = rows(&palette("mar", Some(more)), &s, &T(Lang::Pt));
        assert_eq!(all[3].0.as_deref(), Some("Itens · 46"));
    }

    #[test]
    fn tab_goes_to_the_first_row_of_the_next_section_and_shift_tab_to_the_previous() {
        let (n, _) = notes();
        let s = chat_state(n.chat());
        let all = rows(
            &palette("mar", Some(found(&n, "mar", None))),
            &s,
            &T(Lang::Pt),
        );
        // Projetos em 0, Pessoas em 1, Itens em 3.
        assert_eq!(next_section(&all, 0, false), 1);
        assert_eq!(next_section(&all, 2, false), 3);
        assert_eq!(next_section(&all, 5, false), 0, "dá a volta");
        assert_eq!(next_section(&all, 5, true), 1);
        assert_eq!(next_section(&all, 2, true), 0);
        assert_eq!(next_section(&all, 0, true), 3, "dá a volta para trás");
        assert_eq!(next_section(&[], 0, false), 0);
    }

    #[test]
    fn recents_keep_the_five_newest_first_without_repeats() {
        let mut s = chat_state(Default::default());
        let ids: Vec<_> = (0..=6)
            .map(|_| ibid_core::ids::EntityId::new(chrono::Utc::now()))
            .collect();
        for (n, id) in ids.iter().enumerate().skip(1) {
            remember(&mut s, Recent::Project(*id, format!("p{n}")));
        }
        remember(&mut s, Recent::Project(ids[3], "p3".into()));
        let names: Vec<_> = s
            .recent
            .iter()
            .map(|r| match r {
                Recent::Project(_, n) => n.as_str(),
                _ => "",
            })
            .collect();
        assert_eq!(names, ["p3", "p6", "p5", "p4", "p2"]);
    }

    #[test]
    fn a_capped_person_filter_titles_more_than_200() {
        let (n, _) = notes();
        let s = chat_state(n.chat());
        let mut f = found(&n, "", Some(MARIA));
        f.capped = true;
        f.total = 200;
        let mut p = palette("", Some(f));
        p.person = Some((
            ibid_core::ids::EntityId::new(chrono::Utc::now()),
            MARIA.into(),
        ));
        let all = rows(&p, &s, &T(Lang::Pt));
        assert_eq!(
            all[0].0.as_deref(),
            Some(format!("Itens de {MARIA} · mais de 200").as_str())
        );
    }

    #[test]
    fn a_person_filter_titles_the_section_with_the_name_and_count() {
        let (n, _) = notes();
        let s = chat_state(n.chat());
        let f = found(&n, "", Some(MARIA));
        let mut p = palette("", Some(f.clone()));
        let id = match &rows(
            &palette("mar", Some(found(&n, "mar", None))),
            &s,
            &T(Lang::Pt),
        )[2]
        .1
        {
            Row::Person(id, ..) => *id,
            r => panic!("esperava a pessoa, veio {r:?}"),
        };
        p.person = Some((id, MARIA.into()));
        let all = rows(&p, &s, &T(Lang::Pt));
        assert_eq!(
            titles(&all),
            [(0, format!("Itens de {MARIA} · {}", f.total))]
        );
        assert!(f.total >= 4, "os itens dela, também os que não valem mais");
        assert!(all.iter().all(|(_, r)| matches!(r, Row::Item(_))));
    }
}
