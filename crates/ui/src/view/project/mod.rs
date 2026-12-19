//! A página de um projeto (boards `projeto/01` e `projeto/02`, opção A): o cabeçalho com o nome,
//! quando foi criado, os repositórios e o que vale; a nota que ficou sem organizar; as seções por
//! tipo e, por último, as issues e PRs abertos.

mod host;
pub(crate) mod row;
mod sections;
pub(crate) mod sent;
#[cfg(test)]
mod tests_page;

use ibid_core::project_page::ProjectPage;
use rune::{El, ScrollSpec, Tx, col, icon, row, text};

use super::parts::{Button, Tag, chip, error_row, key_hints, link, outside_tab, tag};
use crate::i18n::T;
use crate::icons;
use crate::screens::project::{ProjectScreen, RowKey, refresh, rows};
use crate::state::State;
use crate::theme::{Theme, size, space, type_};

pub(crate) fn view(s: &State, p: &ProjectScreen, t: &Theme, tr: &T, narrow: bool) -> El {
    let mut column = col()
        .key("page-col")
        .w_full()
        .max_w(size::CONTENT)
        .child(head(s, p, t, tr, narrow));
    if p.failed {
        column = column.child(
            error_row(
                t,
                "page-error",
                tr.error_tag(),
                text(tr.create_no_answer())
                    .key("page-error-why")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                Some(
                    Button::new("page-retry", tr.try_again())
                        .on_press(refresh)
                        .el(t),
                ),
            )
            .key("page-error-row"),
        );
    } else if p.gone() {
        column = column.child(
            text(tr.project_gone())
                .key("page-gone")
                .font(type_::BODY)
                .color(t.text_muted)
                .wrap(),
        );
    }
    // Sem item nenhum; "Notas sem projeto" que ainda não existe no banco também.
    let no_items = match &p.page {
        Some(page) => page.sections.iter().all(|s| {
            s.current.is_empty()
                && s.pending.is_empty()
                && s.replaced.is_empty()
                && s.concluded.is_empty()
                && s.undone.is_empty()
        }),
        None => p.inbox() && p.answered && p.asked.is_none() && !p.failed,
    };
    if let Some(page) = &p.page {
        column = column.child(list(s, p, page, t, tr, no_items && !p.failed));
    } else if no_items && !p.failed {
        column = column.child(empty(p, t, tr));
    }
    // `.page`: 24 dos lados, a coluna de 640 no meio; rola e esmaece na borda de onde rola.
    col()
        .key("page")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(space::S32)
        .child(
            col()
                .w_full()
                .px(space::S24)
                .pb(space::S24)
                .items_center()
                .child(column),
        )
}

/// A lista da página: a linha das notas sem organizar, as seções e as issues e PRs. É uma parada
/// só do Tab, na linha escolhida (ou na primeira); as setas andam pelas linhas (`on_key`), e o
/// Tab sai pelos controles da linha escolhida e pelos links fora das linhas.
fn list(
    s: &State,
    p: &ProjectScreen,
    page: &ProjectPage,
    t: &Theme,
    tr: &T,
    empty_too: bool,
) -> El {
    let all = rows(p);
    let active = p
        .selected
        .as_ref()
        .filter(|r| all.contains(r))
        .or(all.first())
        .cloned();
    let mut list = col()
        .key("page-rows")
        .role("list")
        .label(tr.page_rows())
        .focus_group();
    if let Some(a) = &active {
        list = list.focus_group_active(a.key());
    }
    if empty_too {
        list = list.child(empty(p, t, tr));
    }
    if !page.unorganized.is_empty() {
        let off = active.as_ref() != Some(&RowKey::Unorganized);
        list = list.child(outside_tab(off, || unorganized(p, page, t, tr)));
    }
    for sec in &page.sections {
        list = list.children(sections::section(s, p, page, sec, t, tr, active.as_ref()));
    }
    list.children(host::section(s, p, page, t, tr, active.as_ref()))
}

/// A nota (ou as notas) marcada com o projeto que não foi organizada: a etiqueta, o começo dela
/// e «ver no chat», na mais nova.
fn unorganized(p: &ProjectScreen, page: &ProjectPage, t: &Theme, tr: &T) -> El {
    let at = RowKey::Unorganized;
    let says = match page.unorganized.as_slice() {
        [one] => tr.left_unorganized(&row::start_of(
            row::without_trailing_projects(&one.text),
            60,
        )),
        many => tr.left_unorganized_n(many.len()),
    };
    let newest = page.unorganized.first().map(|m| m.id);
    let mut line = row()
        .key(at.key())
        .mt(space::S16)
        .min_h(size::ROW)
        .py(space::S4)
        .px(space::S8)
        .mx(-space::S8)
        .radius(crate::theme::radius::MD)
        .items_center()
        .gap(space::S8)
        .child(tag(
            t,
            Tag::Danger,
            "unorganized-tag",
            tr.not_organized().into(),
        ))
        .child(
            text(says)
                .key("unorganized-says")
                .font(type_::SMALL)
                .color(t.text_muted)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        );
    if let Some(m) = newest {
        line = line.child(
            link(t, "unorganized-see", tr.see_in_chat_lc().into(), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    crate::nav::go(s, tx, crate::nav::Dest::ChatAt(m))
                },
            ),
        );
    }
    line = if p.selected.as_ref() == Some(&at) {
        line.fill(t.tint_selected)
    } else {
        line.hover_fill(t.tint_hover)
    };
    let label = tr.not_organized().to_owned();
    sections::focusable(line, at, label)
}

/// A dica de teclas do campo quando a página tem linhas e as teclas dela agem (o foco numa linha,
/// ou em lugar nenhum): andar e abrir, ou, numa issue ou PR, os itens que a citam e abrir no
/// navegador.
pub(crate) fn hints(s: &State, p: &ProjectScreen, t: &Theme, tr: &T) -> Option<El> {
    if s.chat.composer.field.focused || !p.keys_act || rows(p).is_empty() {
        return None;
    }
    let pairs: &[(&str, &str)] = match p.selected {
        // Com o painel aberto, as setas trocam o item dele.
        Some(RowKey::Item(_)) if s.panel.is_some() => &[
            (tr.up_down(), tr.hint_panel_follows()),
            (tr.esc(), tr.hint_closes()),
        ],
        Some(RowKey::Host(_)) => &[
            (tr.enter(), tr.hint_citing()),
            (tr.ctrl_enter(), tr.hint_browser()),
        ],
        _ => &[(tr.up_down(), tr.hint_walk()), (tr.enter(), tr.hint_open())],
    };
    Some(key_hints(t, "page-hint", pairs))
}

/// `.page-head`: o ícone (livro com repositório ligado, pasta sem) e o nome, em até duas linhas;
/// embaixo, quando foi criado e cada repositório, que abre a página dele no navegador.
fn head(s: &State, p: &ProjectScreen, t: &Theme, tr: &T, narrow: bool) -> El {
    let inbox = p.inbox();
    let repos = p.page.as_ref().map_or(&[][..], |page| &page.repos[..]);
    let (ic, which) = if repos.is_empty() {
        (&icons::FOLDER, "page-icon-folder")
    } else {
        (&icons::BOOK, "page-icon-book")
    };
    let name = if inbox {
        tr.inbox().to_owned()
    } else {
        p.stored_name().to_owned()
    };
    let title = row()
        .key("page-title")
        .items_start()
        .gap(space::S8)
        .child(
            icon(ic, size::PAGE_ICON)
                .key(which)
                .color(t.text_muted)
                // No meio da primeira linha de 32.
                .mt((type_::TITLE.line_height - size::PAGE_ICON) / 2.0),
        )
        .child(
            text(name)
                .key("page-name")
                .role("heading")
                .font(type_::TITLE)
                .color(t.text)
                .wrap_anywhere()
                .max_lines(2)
                .grow(1.0)
                .min_w(0.0),
        );
    let mut head = col()
        .key("page-head")
        .pt(space::S32)
        .pb(space::S16)
        .child(title);
    // "Notas sem projeto" não tem data nem repositório.
    if let (Some(page), false) = (&p.page, inbox) {
        let tz = s.chat.shell.tz;
        let today = s.chat.shell.now.with_timezone(&tz).date_naive();
        let created = page.created_at.with_timezone(&tz).date_naive();
        let meta = row()
            .key("page-meta")
            .mt(space::S4)
            .flex_wrap()
            .items_center()
            .gap(space::S16)
            .child(
                text(tr.created_on(created, today))
                    .key("page-created")
                    .font(type_::SMALL)
                    .color(t.text_muted),
            )
            .children(repos.iter().enumerate().map(|(i, (repo, _))| {
                // Só o dono e o nome guardados; abrir a página não escreve nada no GitHub.
                let url = format!("https://github.com/{}/{}", repo.owner(), repo.name());
                link(t, &format!("page-repo-{i}"), repo.to_string(), false).on_press(
                    move |s: &mut State| {
                        (s.open_url)(&url);
                    },
                )
            }));
        // Ligar: sem repositório, «Ligar a um repositório do GitHub»; com, «Ligar outro».
        let to_link = p.id.map(|project| {
            let name = p.stored_name().to_owned();
            let (key, label) = if repos.is_empty() {
                ("page-link-repo", tr.link_a_repo())
            } else {
                ("page-link-another", tr.link_another())
            };
            link(t, key, label.into(), false).on_press(move |s: &mut State, tx: &mut Tx| {
                let purpose = crate::screens::new_project::Purpose::Link {
                    project,
                    name: name.clone(),
                };
                crate::screens::new_project::open(s, tx, purpose);
            })
        });
        // Na janela estreita, só a segunda linha (e o link de ligar).
        if !narrow {
            head = head.child(meta.children(to_link));
        } else if let Some(l) = to_link {
            head = head.child(row().mt(space::S4).child(l));
        }
        head = head.child(standing(s, page, t, tr));
    }
    head
}

/// A segunda linha do cabeçalho: quantos itens as seções listam, as issues e PRs abertos (leva à seção) e
/// quando foram lidos.
fn standing(s: &State, page: &ProjectPage, t: &Theme, tr: &T) -> El {
    // O que as seções listam (o que vale e o que espera): a soma dos números delas.
    let listed: usize = page.sections.iter().map(|s| s.listed().len()).sum();
    let issues = page
        .host_items
        .iter()
        .filter(|h| h.item.kind == ibid_core::host::HostItemKind::Issue)
        .count();
    let prs = page.host_items.len() - issues;
    let mut line = row()
        .key("page-standing")
        .mt(space::S4)
        .flex_wrap()
        .items_center()
        .gap(space::S16)
        .child(
            text(tr.items_n(listed))
                .key("page-items")
                .font(type_::SMALL)
                .color(t.text_muted),
        );
    if !page.repos.is_empty() {
        if issues + prs > 0 {
            line = line.child(
                link(t, "page-open-on-host", tr.open_on_host(issues, prs), false)
                    .on_press(|_: &mut State, tx: &mut Tx| tx.scroll_into_view("section-host")),
            );
        }
        let r = host::Reading::of(s, page);
        let said = if r.busy {
            tr.reading_host().to_owned()
        } else {
            r.said(s, tr)
        };
        line = line.child(
            text(said)
                .key("page-read")
                .font(type_::SMALL)
                .color(t.text_muted),
        );
    }
    line
}

/// `.empty`: o projeto sem item, e onde escrever para ele ter.
fn empty(p: &ProjectScreen, t: &Theme, tr: &T) -> El {
    let body = if p.inbox() {
        text(tr.no_items_inbox())
    } else {
        // A marcação como no fluxo: `#água viva`, sem as aspas.
        let tag = format!("#{}", p.stored_name());
        let sentence = tr.no_items_body(&tag);
        let at = sentence.find(&tag).unwrap_or(0);
        text(sentence).pills(vec![(at..at + tag.len(), chip(t))])
    };
    col()
        .key("page-empty")
        .mt(space::S24)
        .child(
            text(tr.no_items_title())
                .key("page-empty-title")
                .font(type_::TITLE)
                .color(t.text)
                .mb(space::S8)
                .wrap(),
        )
        .child(
            body.key("page-empty-body")
                .font(type_::BODY)
                .color(t.text_muted)
                .wrap(),
        )
}

#[cfg(test)]
mod tests {
    use rune::Runtime;

    use crate::sample::{PORTAL, RELATORIOS, by_hand, page, portal};
    use crate::screens::project::ProjectScreen;
    use crate::state::{Screen, State};
    use crate::testing::{chat_state, click, el, opened, rt_sized, text_of};

    /// A página de `id` já lida, numa janela de `size`.
    fn at(
        notes: &crate::sample::Notes,
        id: ibid_core::ids::EntityId,
        size: (f32, f32),
    ) -> Runtime<State> {
        let mut p = ProjectScreen::new(Some(id), String::new());
        p.page = Some(page(notes, id));
        let s = State {
            screen: Screen::Project(Box::new(p)),
            ..chat_state(notes.chat())
        };
        rt_sized(s, size, false)
    }

    #[test]
    fn the_header_says_when_it_was_created_and_links_each_repository() {
        let (notes, id) = portal();
        let mut rt = at(&notes, id, crate::app::SIZE);
        assert_eq!(text_of(&rt, "page-name"), PORTAL);
        assert!(
            rt.find("page-icon-book").is_some(),
            "livro: tem repositório"
        );
        assert_eq!(text_of(&rt, "page-created"), "Criado em 18/12");
        let repo = el(&rt, "page-repo-0");
        assert_eq!(repo.role, "link");
        assert_eq!(
            text_of(&rt, "page-repo-0"),
            format!("cooperativa-sul/{PORTAL}")
        );
        assert_eq!(text_of(&rt, "page-empty-title"), "Nenhum item ainda");
        assert_eq!(
            text_of(&rt, "page-empty-body"),
            format!(
                "Escreva uma nota aqui embaixo, ou no chat com #{PORTAL}. O ibid organiza o que ela diz e guarda aqui."
            )
        );
        assert_eq!(
            el(&rt, "field").label.as_deref(),
            Some(format!("Escreva uma nota em {PORTAL}").as_str())
        );
        click(&mut rt, "page-repo-0");
        assert_eq!(
            opened(),
            [format!("https://github.com/cooperativa-sul/{PORTAL}")],
            "abre a página dele no navegador, pelo `open_url` (aqui, só anotado)"
        );
    }

    #[test]
    fn a_project_made_by_hand_has_a_folder_and_no_repository() {
        let (notes, id) = by_hand();
        let rt = at(&notes, id, crate::app::SIZE);
        assert!(rt.find("page-icon-folder").is_some());
        assert_eq!(text_of(&rt, "page-created"), "Criado em 02/12");
        assert!(rt.find("page-repo-0").is_none());
        let en = {
            let mut rt = at(&notes, id, crate::app::SIZE);
            rt.update(|s, _| s.lang = crate::i18n::Lang::En);
            rt.frame(0.016);
            text_of(&rt, "page-created")
        };
        assert_eq!(en, "Created on Dec 2");
    }

    #[test]
    fn a_long_project_name_wraps_to_two_lines_and_stays_inside() {
        let notes = crate::sample::Notes::new();
        let long = format!("{RELATORIOS} — {RELATORIOS} — {RELATORIOS} — {RELATORIOS}");
        notes.project(&long);
        let id = crate::sample::project_id(&notes, &long);
        for size in [crate::theme::size::MIN_WINDOW, crate::app::SIZE] {
            let rt = at(&notes, id, size);
            let name = el(&rt, "page-name");
            let column = el(&rt, "page-col").rect;
            let lh = crate::theme::type_::TITLE.line_height;
            assert_eq!(name.rect[3], 2.0 * lh, "{size:?}: duas linhas");
            assert!(name.text_cut, "{size:?}: o resto cortado");
            assert!(
                name.rect[0] >= column[0]
                    && name.rect[0] + name.rect[2] <= column[0] + column[2] + 0.5,
                "{size:?}: dentro da coluna {:?} {column:?}",
                name.rect
            );
            assert!(
                name.rect[0] + name.rect[2] <= size.0,
                "{size:?}: dentro da janela"
            );
        }
    }

    #[test]
    fn a_failed_read_says_so_and_try_again_asks_again() {
        let (notes, id) = by_hand();
        let mut p = ProjectScreen::new(Some(id), RELATORIOS.into());
        p.failed = true;
        let mut rt = rt_sized(
            State {
                screen: Screen::Project(Box::new(p)),
                ..chat_state(notes.chat())
            },
            crate::app::SIZE,
            false,
        );
        let (worker, inbox) = crate::worker::Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        assert_eq!(
            text_of(&rt, "page-name"),
            RELATORIOS,
            "o nome da barra lateral"
        );
        assert_eq!(text_of(&rt, "page-error"), "Erro");
        assert_eq!(
            text_of(&rt, "page-error-why"),
            "o banco de notas não respondeu"
        );
        assert!(rt.find("page-empty").is_none());
        click(&mut rt, "page-retry");
        let asked: Vec<_> = inbox
            .try_iter()
            .map(|(_, j)| j)
            .filter(|j| {
                matches!(
                    j,
                    crate::worker::Job::Project(_) | crate::worker::Job::Inbox
                )
            })
            .collect();
        assert_eq!(asked, [crate::worker::Job::Project(id)]);
        assert!(rt.find("page-error").is_none(), "pedindo de novo");
    }

    #[test]
    fn a_project_that_no_longer_exists_says_so() {
        let (notes, id) = by_hand();
        let mut p = ProjectScreen::new(Some(id), RELATORIOS.into());
        p.answered = true;
        let rt = rt_sized(
            State {
                screen: Screen::Project(Box::new(p)),
                ..chat_state(notes.chat())
            },
            crate::app::SIZE,
            false,
        );
        assert_eq!(text_of(&rt, "page-gone"), "Este projeto não existe mais.");
        assert!(rt.find("page-empty").is_none());
    }

    #[test]
    fn the_inbox_page_with_no_note_says_what_lands_there() {
        let notes = crate::sample::Notes::new();
        let rt = rt_sized(
            State {
                screen: Screen::Project(Box::new(ProjectScreen {
                    answered: true,
                    ..ProjectScreen::new(None, String::new())
                })),
                ..chat_state(notes.chat())
            },
            crate::app::SIZE,
            false,
        );
        assert_eq!(text_of(&rt, "page-name"), "Notas sem projeto");
        assert_eq!(
            text_of(&rt, "page-empty-body"),
            "As notas que o ibid não soube em que projeto guardar aparecem aqui."
        );
    }
}
