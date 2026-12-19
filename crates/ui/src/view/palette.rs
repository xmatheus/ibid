//! A busca (`Ctrl K`, board `busca/01`): `.popup.is-palette` sobre o véu, 640 de largura a 96 do
//! alto, com o campo, a lista em seções e o pé com as teclas e o total. E o controle «Buscar ou
//! ir para» que a abre, no alto da barra lateral e na faixa da janela estreita.

use ibid_core::card::CardLine;
use ibid_core::model::INBOX_NAME;
use ibid_core::palette::hits;
use ibid_core::state::Standing;
use rune::{El, ScrollSpec, Span, TextCase, Tx, col, icon, rich, row, text, text_input};

use super::parts::{Tag, kbd, key_hints, scrim, tag};
use crate::i18n::{T, kind_name};
use crate::icons;
use crate::nav::Dest;
use crate::screens::palette::{self, FIELD, Palette, Row, row_key, rows};
use crate::state::{Recent, State};
use crate::theme::{Theme, radius, shadow, size, space, type_};

/// A busca aberta, sobre o véu. Um clique fora ou `Esc` fecha e devolve o foco.
pub(crate) fn view(s: &State, p: &Palette, t: &Theme, tr: &T, narrow: bool) -> El {
    let all = rows(p, s, tr);
    let selected = p.selected.min(all.len().saturating_sub(1));
    let empty_field = p.field.text.trim().is_empty() && p.person.is_none();
    let field = text_input(&p.field, type_::BODY)
        .key(FIELD)
        .label(tr.find_placeholder())
        .color(t.text)
        .grow(1.0)
        .min_w(size::KIND_W)
        .on_edit_opt(|s: &mut State| s.palette.as_mut().map(|p| &mut p.field))
        .on_input_change(|s: &mut State, _: &mut Tx| palette::changed(s))
        // O campo guarda o foco; a linha escolhida é a ativa para o leitor de tela.
        .active_descendant(if all.is_empty() {
            String::new()
        } else {
            row_key(selected)
        });
    // Com a pessoa no filtro, o campo sem a dica: o chip já diz o que se busca.
    let field = if p.person.is_none() {
        field.placeholder(tr.find_placeholder(), t.text_placeholder)
    } else {
        field
    };
    let chip = p.person.as_ref().map(|(_, name)| {
        row()
            .key("palette-chip")
            .min_w(0.0)
            .shrink()
            .px(space::S4)
            .radius(radius::SM)
            .fill(t.fill_2)
            .child(
                text(format!("@{name}"))
                    .font(type_::SMALL)
                    .color(t.text)
                    .min_w(0.0)
                    .truncate(),
            )
    });
    let filter = row()
        .key("palette-filter")
        .h(size::PALETTE_FILTER)
        .px(space::S16)
        .gap(space::S8)
        .items_center()
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider)
        .child(icon(&icons::SEARCH, size::ICON).color(t.text_muted))
        .children(chip)
        .child(field)
        .child(kbd(t, tr.esc()));
    let nothing = !empty_field
        && p.found
            .as_ref()
            .is_some_and(|f| f.items.is_empty() && f.projects.is_empty() && f.people.is_empty());
    let body = if p.failed {
        col().key("palette-failed").padding(space::S4).child(
            text(tr.search_failed())
                .key("palette-failed-text")
                .font(type_::SMALL)
                .color(t.text)
                .wrap()
                .padding(space::S8),
        )
    } else if nothing {
        let q = palette::searched(p);
        // `.popup .note`: 8 dentro dos 4 da lista, como as linhas.
        col().key("palette-nothing").padding(space::S4).child(
            col()
                .padding(space::S8)
                .gap(space::S8)
                .child(
                    text(tr.nothing_with(&q))
                        .key("palette-nothing-title")
                        .font(type_::SMALL)
                        .color(t.text)
                        .wrap(),
                )
                .child(
                    text(tr.nothing_help())
                        .key("palette-nothing-help")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .wrap(),
                ),
        )
    } else {
        let mut list = col()
            .key("palette-list")
            .role("listbox")
            .label(tr.results_label())
            .w_full()
            .padding(space::S4)
            .max_h(size::PALETTE_LIST)
            .min_h(0.0)
            .shrink()
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .scroll_edge_fade(space::S32);
        for (i, (title, r)) in all.iter().enumerate() {
            if let Some(title) = title {
                list = list.child(section(t, i, title));
            }
            list = list.child(opt(s, p, r, i, i == selected, (t, tr)));
        }
        list
    };
    let pairs: Vec<(&str, &str)> = if p.person.is_some() {
        vec![
            (tr.enter(), tr.hint_open()),
            (tr.backspace(), tr.hint_unfilter()),
            (tr.esc(), tr.hint_closes()),
        ]
    } else {
        vec![
            (tr.up_down(), tr.hint_choose()),
            (tr.enter(), tr.hint_open()),
            (tr.tab(), tr.hint_next_group()),
            (tr.esc(), tr.hint_closes()),
        ]
    };
    let count = palette::total_text(p, tr)
        .filter(|_| !empty_field)
        .map(|shown| {
            text(shown)
                .key("palette-count")
                .font(type_::HINT)
                .color(t.text_muted)
        });
    let foot = row()
        .key("palette-foot")
        .px(space::S16)
        .py(space::S8)
        .gap(space::S8)
        .items_center()
        .border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider)
        .child(key_hints(t, "palette-hints", &pairs).grow(1.0))
        .children(count);
    let panel = col()
        .key("palette")
        .role("dialog")
        .label(tr.find_control())
        .modal_tx(true, |s: &mut State, tx: &mut Tx| palette::close(s, tx))
        // Clicar numa linha não tira o foco do campo.
        .preserve_focus_on_press(true)
        .w(size::CONTENT)
        .max_w_frac(1.0)
        .min_h(0.0)
        .shrink()
        .fill(t.surface)
        .radius(radius::LG)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::STRONG_Y, shadow::STRONG_BLUR, t.shadow_strong)
        .child(filter)
        .child(body)
        .child(foot);
    // `.scrim.is-top`: 96 do alto; na janela estreita, 48 (`padding-top: var(--space-6)`).
    let top = if narrow { space::S48 } else { size::SCRIM_TOP };
    scrim(t, "palette-scrim", Some(top), panel)
}

/// `.popup .sec`: 11/16, caixa alta, cinza.
fn section(t: &Theme, i: usize, title: &str) -> El {
    text(title.to_owned())
        .key(format!("palette-sec-{i}"))
        .text_case(TextCase::Uppercase)
        .font(type_::GROUP_UPPER)
        .color(t.text_muted)
        .px(space::S8)
        .pt(space::S8)
        .pb(space::S4)
        .min_w(0.0)
        .truncate()
}

/// O nome ou o texto, numa linha com "…", com os trechos que a consulta casa em negrito. Um
/// trecho que não cai em fronteira de letra (não acontece com `hits`) fica sem negrito.
fn label(t: &Theme, i: usize, shown: &str, query: &str, muted: bool) -> El {
    let spans = bold(shown, query);
    #[cfg(test)]
    let ranges: Vec<_> = spans.iter().map(|s| s.start..s.end).collect();
    let l = rich(shown.to_owned(), spans)
        .key(format!("{}-label", row_key(i)))
        .font(type_::SMALL)
        .color(if muted { t.text_muted } else { t.text })
        .grow(1.0)
        .min_w(0.0)
        .truncate();
    // Os testes conferem os trechos em negrito pelo que a vista pediu.
    #[cfg(test)]
    let l = l.test_id(format!("{ranges:?}"));
    l
}

/// Os trechos de `shown` que a consulta casa, em negrito.
fn bold(shown: &str, query: &str) -> Vec<Span> {
    if query.is_empty() {
        return Vec::new();
    }
    hits(shown, query)
        .into_iter()
        .filter(|r| {
            r.start < r.end && shown.is_char_boundary(r.start) && shown.is_char_boundary(r.end)
        })
        .map(|r| Span::new(r.start, r.end).weight(type_::STRONG))
        .collect()
}

/// `.popup .opt .meta`: cinza, 12, à direita.
fn meta(t: &Theme, i: usize, shown: String) -> El {
    text(shown)
        .key(format!("{}-meta", row_key(i)))
        .font(type_::TAG)
        .color(t.text_muted)
}

/// Uma linha (`.popup .opt`): a escolhida só com o fundo, sem barra e sem mudar o peso; ao
/// passar, um fundo mais fraco.
fn opt(s: &State, p: &Palette, r: &Row, i: usize, selected: bool, (t, tr): (&Theme, &T)) -> El {
    let mut o = row()
        .key(row_key(i))
        .role("option")
        .a11y_selected(selected)
        .h(size::ROW)
        .px(space::S8)
        .mb(size::NAV_GAP)
        .radius(radius::MD)
        .items_center()
        .gap(space::S8)
        .on_press(move |s: &mut State, tx: &mut Tx| palette::pick(s, tx, i));
    o = if selected {
        o.fill(t.tint_selected)
    } else {
        o.hover_fill(t.tint_hover)
    };
    let ic = |ic: &'static rune::Icon| icon(ic, size::ICON).color(t.text_muted);
    let project_icon = |id| {
        let from_host = s
            .chat
            .shell
            .projects
            .iter()
            .any(|p| p.id == id && p.from_host);
        ic(if from_host {
            &icons::BOOK
        } else {
            &icons::FOLDER
        })
    };
    let q = p.found_for.as_str();
    match r {
        Row::Go(dest, name) => {
            let (glyph, count) = match dest {
                Dest::Inbox => (&icons::INBOX, Some(s.chat.shell.inbox_open)),
                Dest::Settings => (&icons::GEAR, None),
                Dest::NewProject => (&icons::PLUS, None),
                _ => (&icons::CHAT, None),
            };
            o.label(name.clone())
                .child(ic(glyph))
                .child(label(t, i, name, "", false))
                .children(count.filter(|&n| n > 0).map(|n| meta(t, i, n.to_string())))
        }
        Row::Project(id, name) => o
            .label(name.clone())
            .child(project_icon(*id))
            .child(label(t, i, name, q, false))
            .child(meta(t, i, tr.meta_project().into())),
        Row::Person(_, name, n) => o
            .label(name.clone())
            .child(ic(&icons::PERSON))
            .child(label(t, i, name, q, false))
            .child(meta(t, i, tr.person_items(*n))),
        Row::Item(line) => item(s, o, line, i, q, (t, tr)),
        Row::Recent(Recent::Project(id, name)) => o
            .label(name.clone())
            .child(project_icon(*id))
            .child(label(t, i, name, "", false))
            .child(meta(t, i, tr.meta_project().into())),
        Row::Recent(Recent::Person(_, name)) => o
            .label(name.clone())
            .child(ic(&icons::PERSON))
            .child(label(t, i, name, "", false))
            .child(meta(t, i, tr.meta_person().into())),
        Row::Recent(Recent::Item(line)) => o
            .label(line.claim.text.clone())
            .child(kind_word(t, tr, line.claim.kind))
            .child(label(t, i, &line.claim.text, "", false))
            .child(places(t, tr, i, &line.projects)),
    }
}

/// `.kindw`: o tipo do item numa coluna de 64, cinza (cresce se a palavra não cabe).
fn kind_word(t: &Theme, tr: &T, kind: ibid_core::model::ClaimKind) -> El {
    text(kind_name(tr.0, kind))
        .font(type_::SMALL)
        .color(t.text_muted)
        .min_w(size::KIND_W)
}

/// Os projetos do item, cinza, no máximo 200, cortados com "…".
fn places(t: &Theme, tr: &T, i: usize, projects: &[String]) -> El {
    let names: Vec<&str> = projects
        .iter()
        .map(|n| {
            if n == INBOX_NAME {
                tr.inbox()
            } else {
                n.as_str()
            }
        })
        .collect();
    meta(t, i, names.join(tr.list_sep()))
        .max_w(size::PALETTE_META)
        .min_w(0.0)
        .truncate()
}

/// Uma linha de item: o tipo, o texto, a etiqueta quando ele não vale simplesmente (cinza e
/// depois dos que valem) e os projetos.
fn item(s: &State, o: El, line: &CardLine, i: usize, q: &str, (t, tr): (&Theme, &T)) -> El {
    let c = &line.claim;
    let stale = line.standing == Standing::Current
        && s.chat
            .shell
            .stale
            .iter()
            .any(|(_, notes)| notes.contains(&c.message));
    let badge = match line.standing {
        Standing::SupersededBy(_) => Some((Tag::Neutral, tr.tag_replaced())),
        Standing::ConcludedBy(_) => Some((Tag::Success, tr.tag_completed())),
        Standing::Retracted => Some((Tag::Neutral, tr.undone())),
        Standing::Pending(_) => Some((Tag::Neutral, tr.tag_pending())),
        Standing::Current if stale => Some((Tag::Warn, tr.tag_stale())),
        Standing::Current => None,
    };
    let past = !matches!(line.standing, Standing::Current);
    o.label(c.text.clone())
        .child(kind_word(t, tr, c.kind))
        .child(label(t, i, &c.text, q, past))
        .children(
            badge.map(|(kind, word)| tag(t, kind, &format!("{}-tag", row_key(i)), word.into())),
        )
        .child(places(t, tr, i, &line.projects))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    use ibid_core::palette::PALETTE_ROWS;
    use ibid_core::testing::FixedClock;
    use rune::{Key, Mods, Runtime};

    use crate::compose::OpenError;
    use crate::scenes::busca::{busca, busca_muitos, busca_nada, busca_nao_valem, busca_vazia};
    use crate::screens::palette::sample::{MARIA, notes};
    use crate::screens::palette::{FIELD, Row};
    use crate::state::{Screen, State};
    use crate::testing::SlowSearch;
    use crate::testing::{
        CTRL, chat_of, chat_state, click, el, press, rt, rt_sized, settle, state, text_of, typ,
        worker_rt,
    };
    use crate::theme::theme;

    fn scene(f: fn(&mut State), size: (f32, f32), dark: bool) -> Runtime<State> {
        let mut s = chat_state(Default::default());
        f(&mut s);
        rt_sized(s, size, dark)
    }

    /// A linha `i` da busca aberta.
    fn row(s: &State, i: usize) -> Row {
        let p = s.palette.as_ref().expect("a busca aberta");
        crate::screens::palette::rows(p, s, &crate::i18n::T(s.lang))
            .into_iter()
            .nth(i)
            .expect("a linha")
            .1
    }

    fn focused(rt: &Runtime<State>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
    }

    fn ctrl_k(rt: &mut Runtime<State>) {
        press(rt, Key::Command('k'), CTRL);
    }

    fn palette(rt: &Runtime<State>) -> &crate::screens::palette::Palette {
        rt.state.palette.as_ref().expect("a busca aberta")
    }

    /// O texto de cada linha da lista, na ordem.
    fn labels(rt: &Runtime<State>) -> Vec<String> {
        (0..)
            .map_while(|i| rt.find(&format!("palette-row-{i}-label")).map(|_| i))
            .map(|i| text_of(rt, &format!("palette-row-{i}-label")))
            .collect()
    }

    #[test]
    fn board_busca_01_typing_mar() {
        for dark in [false, true] {
            let t = theme(dark);
            let rt = scene(busca, crate::app::SIZE, dark);
            assert_eq!(text_of(&rt, "palette-sec-0"), "Projetos");
            assert_eq!(text_of(&rt, "palette-sec-1"), "Pessoas");
            assert_eq!(text_of(&rt, "palette-sec-3"), "Itens");
            assert!(rt.find("palette-sec-2").is_none(), "três seções");
            // O trecho «mar» de «março» em negrito: o que a vista pediu ao texto.
            let all = labels(&rt);
            let i = all
                .iter()
                .position(|l| l == "Lançamento passa para março de 2027")
                .expect("o item de março");
            let at = all[i].find("março").unwrap();
            let label = el(&rt, &format!("palette-row-{i}-label"));
            assert_eq!(label.test_id, Some(format!("[{:?}]", at..at + 3)));
            // Os que não valem mais: os dois últimos, cinza, com a etiqueta.
            let n = all.len();
            for (row, word) in [(n - 2, "Concluída"), (n - 1, "Substituída")] {
                let label = el(&rt, &format!("palette-row-{row}-label"));
                assert_eq!(label.text_color.map(|c| c.hex()), Some(t.text_muted.hex()));
                assert_eq!(text_of(&rt, &format!("palette-row-{row}-tag")), word);
            }
            for row in 0..n - 2 {
                assert!(rt.find(&format!("palette-row-{row}-tag")).is_none());
            }
            // A escolhida é só o fundo: sem borda, o peso do texto igual ao das outras.
            let (first, second) = (el(&rt, "palette-row-0"), el(&rt, "palette-row-1"));
            assert_eq!(first.fill.hex(), t.tint_selected.hex());
            assert_eq!(second.effective_fill, None);
            assert_eq!(first.border_color, None);
            assert_eq!(first.rect[0], second.rect[0]);
            let weight = |k: &str| el(&rt, k).text_style.unwrap().weight;
            assert_eq!(weight("palette-row-0-label"), weight("palette-row-1-label"));
            assert_eq!(text_of(&rt, "palette-count"), format!("{n} resultados"));
            assert_eq!(text_of(&rt, "palette-hints-2"), "próximo grupo");
            // 640 de largura, 96 do alto.
            let r = el(&rt, "palette").rect;
            assert_eq!((r[1], r[2]), (96.0, 640.0));
            assert!(el(&rt, "composer").inert, "a tela atrás não recebe nada");
        }
    }

    #[test]
    fn board_busca_01_the_empty_field() {
        let rt = scene(busca_vazia, crate::app::SIZE, false);
        assert_eq!(text_of(&rt, "palette-sec-0"), "Recentes");
        assert_eq!(text_of(&rt, "palette-sec-5"), "Ir para");
        assert_eq!(
            labels(&rt)[5..],
            ["Chat", "Notas sem projeto", "Ajustes", "Novo projeto"].map(String::from)
        );
        assert_eq!(text_of(&rt, "palette-row-0-meta"), "projeto");
        assert_eq!(text_of(&rt, "palette-row-2-meta"), "pessoa");
        assert_eq!(
            text_of(&rt, "palette-row-1-label"),
            "Marcar a reunião do conselho fiscal de janeiro"
        );
        assert_eq!(
            el(&rt, FIELD).label.as_deref(),
            Some("Buscar itens, ir para um projeto ou pessoa")
        );
        assert!(rt.find("palette-count").is_none(), "sem busca, sem total");
        assert!(rt.find("palette-row-5-meta").is_none(), "o chat sem número");
    }

    #[test]
    fn board_busca_01_narrow() {
        let rt = scene(busca, (720.0, 480.0), false);
        let r = el(&rt, "palette").rect;
        // 640 cabem em 720 - 32: centrada, com mais de 16 de cada lado.
        assert_eq!(r[2], 640.0);
        assert_eq!(r[0], (720.0 - 640.0) / 2.0);
        assert!(r[0] >= 16.0 && r[0] + r[2] <= 720.0 - 16.0);
        assert!(r[1] + r[3] <= 480.0 - 16.0 + 0.5, "dentro da janela: {r:?}");
        assert!(el(&rt, "palette-list").scroll_axes[1], "a lista rola");
        assert!(rt.find("find-control-top").is_some(), "na faixa de cima");
    }

    #[test]
    fn nothing_found_says_what_was_searched() {
        for (lang, said) in [
            (crate::i18n::Lang::Pt, "Nada com «orçamento hostgator»."),
            (crate::i18n::Lang::En, "Nothing with “orçamento hostgator”."),
        ] {
            let mut s = chat_state(Default::default());
            busca_nada(&mut s);
            s.lang = lang;
            let rt = rt(s);
            assert_eq!(text_of(&rt, "palette-nothing-title"), said);
            assert!(rt.find("palette-nothing-help").is_some());
            assert!(rt.find("palette-list").is_none());
            assert!(rt.find("palette-count").is_none());
        }
    }

    #[test]
    fn many_results_scroll_and_the_foot_counts_them() {
        let mut rt = scene(busca_muitos, crate::app::SIZE, false);
        let f = palette(&rt).found.clone().unwrap();
        assert!(f.capped);
        assert_eq!(f.items.len(), PALETTE_ROWS, "no máximo 50 itens na lista");
        assert_eq!(text_of(&rt, "palette-count"), "mais de 200 resultados");
        let items_title = (0..5)
            .find_map(|i| rt.find(&format!("palette-sec-{i}")).map(|_| i))
            .map(|i| text_of(&rt, &format!("palette-sec-{i}")));
        assert!(items_title.is_some());
        let list = el(&rt, "palette-list");
        assert!(list.scroll_axes[1]);
        assert!(list.rect[3] <= 416.0, "rola dentro de 416: {:?}", list.rect);
        // ↑ dá a volta até a última linha, e a lista rola até ela.
        press(&mut rt, Key::Up, Mods::default());
        rt.frame(0.5);
        let last = labels(&rt).len() - 1;
        assert_eq!(palette(&rt).selected, last);
        let row = el(&rt, &format!("palette-row-{last}"));
        assert!(row.visible[3] > 0.0, "a escolhida à mostra");
        // O tempo de montar a lista de 50 itens, a cada tecla.
        let started = Instant::now();
        for _ in 0..10 {
            press(&mut rt, Key::Down, Mods::default());
        }
        let each = started.elapsed() / 10;
        eprintln!(
            "busca: um quadro com a lista de {} linhas ({PALETTE_ROWS} itens) levou {each:?}",
            last + 1
        );
        assert!(each.as_millis() < 500, "{each:?}");
    }

    #[test]
    fn the_items_no_longer_in_effect_come_last_with_their_tags() {
        let rt = scene(busca_nao_valem, crate::app::SIZE, false);
        let tags: Vec<String> = (0..labels(&rt).len())
            .filter(|i| rt.find(&format!("palette-row-{i}-tag")).is_some())
            .map(|i| text_of(&rt, &format!("palette-row-{i}-tag")))
            .collect();
        assert_eq!(
            tags,
            [
                "possivelmente vencido",
                "Pendente",
                "Desfeita",
                "Substituída"
            ]
        );
    }

    /// As notas da busca com um trabalhador de verdade (sem modelo).
    fn live() -> Runtime<State> {
        let (n, _) = notes();
        let backend = crate::testing::TestBackend::new(
            n.shared(),
            FixedClock::at("2026-12-18T17:06:00Z"),
            None,
        );
        let mut rt = worker_rt(n.chat(), backend);
        settle(&mut rt, "o chat lido", |rt| chat_of(rt).shell.loaded);
        rt
    }

    fn landed(rt: &mut Runtime<State>) {
        settle(rt, "a busca respondeu", |rt| {
            rt.state
                .palette
                .as_ref()
                .is_some_and(|p| p.asked.is_none() && p.found.is_some())
        });
    }

    #[test]
    fn enter_on_a_person_makes_a_filter_and_backspace_removes_it() {
        let mut rt = live();
        ctrl_k(&mut rt);
        typ(&mut rt, "mar");
        landed(&mut rt);
        // Tab vai às pessoas; ↓ escolhe a Maria.
        press(&mut rt, Key::Tab, Mods::default());
        press(&mut rt, Key::Down, Mods::default());
        assert!(matches!(
            row(&rt.state, palette(&rt).selected),
            Row::Person(_, ref name, _) if name == MARIA
        ));
        press(&mut rt, Key::Enter, Mods::default());
        assert_eq!(text_of(&rt, "palette-chip"), format!("@{MARIA}"));
        assert_eq!(palette(&rt).field.text, "", "o texto sai, a pessoa fica");
        landed(&mut rt);
        let total = palette(&rt).found.as_ref().unwrap().total;
        assert_eq!(
            text_of(&rt, "palette-sec-0"),
            format!("Itens de {MARIA} · {total}")
        );
        assert_eq!(text_of(&rt, "palette-hints-1"), "tira a pessoa do filtro");
        assert_eq!(focused(&rt).as_deref(), Some(FIELD));
        // O texto estreita a lista.
        typ(&mut rt, "reuni");
        landed(&mut rt);
        assert_eq!(
            labels(&rt),
            ["Marcar a reunião do conselho fiscal de janeiro"]
        );
        for _ in 0.."reuni".len() {
            press(&mut rt, Key::Backspace, Mods::default());
        }
        assert!(rt.find("palette-chip").is_some(), "só o texto saiu");
        press(&mut rt, Key::Backspace, Mods::default());
        assert!(
            rt.find("palette-chip").is_none(),
            "⌫ no vazio tira a pessoa"
        );
        assert_eq!(
            text_of(&rt, "palette-sec-0"),
            "Recentes",
            "a pessoa nos recentes"
        );
        assert_eq!(text_of(&rt, "palette-row-0-label"), MARIA);
    }

    #[test]
    fn enter_on_an_item_opens_the_item_panel_over_the_current_screen() {
        let mut rt = live();
        ctrl_k(&mut rt);
        typ(&mut rt, "lançamento passa");
        landed(&mut rt);
        assert_eq!(labels(&rt)[0], "Lançamento passa para março de 2027");
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.state.palette.is_none(), "a busca fecha");
        assert!(matches!(rt.state.screen, Screen::Chat), "a tela fica");
        settle(&mut rt, "o painel leu o item", |rt| {
            rt.state.panel.as_ref().is_some_and(|p| p.page.is_some())
        });
        assert_eq!(
            text_of(&rt, "item-text"),
            "Lançamento passa para março de 2027"
        );
        assert_eq!(focused(&rt).as_deref(), Some("item-panel"));
        assert!(matches!(
            rt.state.recent.as_slice(),
            [crate::state::Recent::Item(l)] if l.claim.text == "Lançamento passa para março de 2027"
        ));
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.state.panel.is_none(), "Esc fecha o painel");
        assert_eq!(
            focused(&rt).as_deref(),
            Some("field"),
            "o foco volta ao campo"
        );
    }

    #[test]
    fn a_reply_for_an_older_query_is_dropped() {
        let (n, _) = notes();
        let (slow, release) = SlowSearch::new(n.shared());
        let backend = crate::testing::TestBackend::new(
            slow.clone(),
            FixedClock::at("2026-12-18T17:06:00Z"),
            None,
        );
        let mut rt = worker_rt(n.chat(), backend);
        settle(&mut rt, "o chat lido", |rt| chat_of(rt).shell.loaded);
        ctrl_k(&mut rt);
        // Três consultas enquanto a primeira espera: a janela não espera nenhuma.
        typ(&mut rt, "m");
        settle(&mut rt, "a primeira busca começou", |_| {
            slow.calls.load(Ordering::SeqCst) == 1
        });
        typ(&mut rt, "ar");
        let first = *rt.state.finds.first().unwrap();
        assert_eq!(rt.state.finds.len(), 3);
        // Solta só a primeira: a resposta dela chega e não entra.
        release.send(()).unwrap();
        settle(&mut rt, "a resposta da primeira", |rt| {
            !rt.state.finds.contains(&first)
        });
        assert!(palette(&rt).found.is_none(), "a resposta velha não entra");
        assert_eq!(rt.state.finds.len(), 2, "a do meio e a última");
        release.send(()).unwrap();
        landed(&mut rt);
        assert!(
            rt.state.finds.is_empty(),
            "a do meio, pulada, não fica esperando"
        );
        assert_eq!(palette(&rt).found_for, "mar");
        assert_eq!(
            *slow.asked.lock().unwrap(),
            ["m", "mar"],
            "a do meio nunca rodou"
        );
        let shown = labels(&rt);
        assert!(!shown.is_empty());
        // Digitando de novo, a lista fica com a resposta de «mar» até a nova chegar.
        typ(&mut rt, "c");
        rt.frame(0.1);
        assert_eq!(labels(&rt), shown, "a lista não pisca vazia");
        drop(release);
        landed(&mut rt);
        assert_eq!(palette(&rt).found_for, "marc");
        assert!(chat_of(&rt).composer.send_error.is_none());
    }

    #[test]
    fn a_failed_search_says_nothing_in_the_writing_field() {
        let (n, _) = notes();
        let (slow, release) = SlowSearch::new(n.shared());
        drop(release);
        slow.panic_next.store(true, Ordering::SeqCst);
        let backend = crate::testing::TestBackend::new(
            slow.clone(),
            FixedClock::at("2026-12-18T17:06:00Z"),
            None,
        );
        let mut rt = worker_rt(n.chat(), backend);
        settle(&mut rt, "o chat lido", |rt| chat_of(rt).shell.loaded);
        ctrl_k(&mut rt);
        typ(&mut rt, "m");
        settle(&mut rt, "a busca falhou", |rt| rt.state.finds.is_empty());
        assert!(chat_of(&rt).composer.send_error.is_none());
        assert!(palette(&rt).asked.is_none());
        // Fechada, a falha de uma busca ainda em andamento também some.
        slow.panic_next.store(true, Ordering::SeqCst);
        typ(&mut rt, "a");
        press(&mut rt, Key::Escape, Mods::default());
        settle(&mut rt, "a busca falhou", |rt| rt.state.finds.is_empty());
        assert!(chat_of(&rt).composer.send_error.is_none());
    }

    /// Uma página de projeto sem trabalhador, com o foco no campo de escrever.
    fn project_page() -> Runtime<State> {
        let (n, _) = notes();
        let mut s = chat_state(n.chat());
        let id = crate::sample::project_id(&n, crate::sample::SITE);
        let mut p = crate::screens::project::ProjectScreen::new(Some(id), String::new());
        p.page = Some(crate::sample::page(&n, id));
        p.answered = true;
        s.screen = Screen::Project(Box::new(p));
        rt(s)
    }

    #[test]
    fn ctrl_k_opens_from_the_project_page_and_escape_returns_the_focus() {
        let mut rt = project_page();
        click(&mut rt, "field");
        assert_eq!(focused(&rt).as_deref(), Some("field"));
        ctrl_k(&mut rt);
        assert!(rt.find("palette").is_some());
        assert_eq!(
            focused(&rt).as_deref(),
            Some(FIELD),
            "o foco no campo da busca"
        );
        // Tab nunca sai da busca.
        for _ in 0..6 {
            press(&mut rt, Key::Tab, Mods::default());
            assert_eq!(focused(&rt).as_deref(), Some(FIELD));
        }
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.find("palette").is_none());
        assert_eq!(focused(&rt).as_deref(), Some("field"), "o foco volta");
        // Ctrl K de novo abre; outra vez fecha.
        ctrl_k(&mut rt);
        assert!(rt.find("palette").is_some());
        ctrl_k(&mut rt);
        assert!(rt.find("palette").is_none());
        assert_eq!(focused(&rt).as_deref(), Some("field"));
        // O controle da barra lateral abre; um clique no véu fecha.
        click(&mut rt, "find-control");
        assert!(rt.find("palette").is_some());
        rt.pointer_down(100.0, 700.0);
        rt.pointer_up(100.0, 700.0);
        rt.frame(0.016);
        assert!(rt.find("palette").is_none(), "um clique fora fecha");
        assert_eq!(focused(&rt).as_deref(), Some("find-control"));
    }

    #[test]
    fn from_the_open_sidebar_the_focus_comes_back_to_the_button_that_opens_it() {
        let mut rt = rt_sized(chat_state(Default::default()), (720.0, 480.0), false);
        click(&mut rt, "drawer-open");
        click(&mut rt, "find-control");
        assert!(rt.find("palette").is_some());
        assert!(rt.find("drawer-scrim").is_none(), "a barra fecha");
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.find("palette").is_none());
        assert_eq!(focused(&rt).as_deref(), Some("drawer-open"));
    }

    /// A linha escolhida da página do projeto embaixo da busca.
    fn page_selected(rt: &Runtime<State>) -> Option<crate::screens::project::RowKey> {
        match &rt.state.screen {
            Screen::Project(p) => p.selected.clone(),
            _ => panic!("a página do projeto"),
        }
    }

    #[test]
    fn with_the_palette_open_the_project_page_underneath_gets_no_arrows_nor_enter() {
        // Com resultados: ↑ ↓ andam na busca, não nas linhas da página.
        let mut rt = scene(busca, crate::app::SIZE, false);
        press(&mut rt, Key::Down, Mods::default());
        press(&mut rt, Key::Up, Mods::default());
        press(&mut rt, Key::Down, Mods::default());
        assert_eq!(palette(&rt).selected, 1);
        assert_eq!(page_selected(&rt), None);
        // Sem nada encontrado: as teclas morrem na busca, que fica aberta.
        let mut rt = scene(busca_nada, crate::app::SIZE, false);
        for key in [Key::Down, Key::Up, Key::Enter] {
            press(&mut rt, key, Mods::default());
        }
        assert!(rt.state.palette.is_some());
        assert_eq!(page_selected(&rt), None);
    }

    #[test]
    fn enter_on_go_to_rows_goes_there() {
        let mut rt = project_page();
        ctrl_k(&mut rt);
        // Chat, Notas sem projeto, Ajustes, Novo projeto: ↑ dá a volta até Novo projeto, que
        // abre o diálogo por cima da página.
        press(&mut rt, Key::Up, Mods::default());
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.state.palette.is_none());
        assert!(rt.state.new_project.is_some());
        assert!(matches!(rt.state.screen, Screen::Project(_)), "a tela fica");
        press(&mut rt, Key::Escape, Mods::default());
        ctrl_k(&mut rt);
        press(&mut rt, Key::Up, Mods::default());
        press(&mut rt, Key::Up, Mods::default());
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.state.palette.is_none());
        assert!(matches!(rt.state.screen, Screen::Settings(_)));
        assert!(rt.state.recent.is_empty(), "ir para não entra nos recentes");
        // Dos ajustes, Ctrl K também abre.
        ctrl_k(&mut rt);
        press(&mut rt, Key::Enter, Mods::default());
        assert!(matches!(rt.state.screen, Screen::Chat));
    }

    #[test]
    fn with_the_palette_open_typing_does_not_reach_the_writing_field() {
        let mut rt = rt(chat_state(Default::default()));
        click(&mut rt, "field");
        typ(&mut rt, "rascunho da migração");
        ctrl_k(&mut rt);
        typ(&mut rt, "mar");
        assert_eq!(palette(&rt).field.text, "mar");
        assert_eq!(chat_of(&rt).composer.field.text, "rascunho da migração");
        ctrl_k(&mut rt);
        assert_eq!(chat_of(&rt).composer.field.text, "rascunho da migração");
        assert_eq!(focused(&rt).as_deref(), Some("field"));

        // A resposta de uma pergunta também fica, e o foco volta a ela.
        let (n, id) = crate::sample::asking();
        let mut rt = crate::testing::chat_rt(n.chat());
        click(&mut rt, &format!("answer-text-{}", id.0));
        let answer = format!("answer-field-{}", id.0);
        assert_eq!(focused(&rt).as_deref(), Some(answer.as_str()));
        typ(&mut rt, "só em api");
        ctrl_k(&mut rt);
        typ(&mut rt, "x");
        press(&mut rt, Key::Escape, Mods::default());
        assert_eq!(focused(&rt).as_deref(), Some(answer.as_str()));
        assert_eq!(chat_of(&rt).stream.drafts[&id].field.text, "só em api");
    }

    #[test]
    fn ctrl_k_belongs_to_the_input_method_while_it_composes_and_does_nothing_on_the_error_screen() {
        let mut rt = rt(chat_state(Default::default()));
        click(&mut rt, "field");
        rt.ime(rune::Ime::Preedit("か".into(), Some((3, 3)), Vec::new()));
        rt.frame(0.016);
        ctrl_k(&mut rt);
        assert!(rt.state.palette.is_none(), "a tecla é do método de entrada");
        rt.finish_composition();
        rt.frame(0.016);
        ctrl_k(&mut rt);
        assert!(rt.state.palette.is_some());

        let mut fatal = crate::testing::rt(state(Screen::Fatal(OpenError::Newer)));
        ctrl_k(&mut fatal);
        assert!(fatal.state.palette.is_none());
    }

    // ---- Fix round 1 ----

    /// As notas da busca com a busca lenta: cada consulta espera um sinal em `release`.
    fn slow_live() -> (
        Runtime<State>,
        std::sync::Arc<SlowSearch>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (n, _) = notes();
        let (slow, release) = SlowSearch::new(n.shared());
        let backend = crate::testing::TestBackend::new(
            slow.clone(),
            FixedClock::at("2026-12-18T17:06:00Z"),
            None,
        );
        let mut rt = worker_rt(n.chat(), backend);
        settle(&mut rt, "o chat lido", |rt| chat_of(rt).shell.loaded);
        (rt, slow, release)
    }

    fn tell(rt: &mut Runtime<State>, ev: crate::worker::Event) {
        rt.update(move |s, tx| crate::events::apply(s, tx, ev));
        rt.frame(0.016);
    }

    #[test]
    fn choosing_a_person_shows_nothing_of_the_old_query_until_its_reply() {
        let (mut rt, _slow, release) = slow_live();
        ctrl_k(&mut rt);
        typ(&mut rt, "mar");
        // «m» e depois «mar» (a do meio é pulada): dois sinais.
        release.send(()).unwrap();
        release.send(()).unwrap();
        landed(&mut rt);
        press(&mut rt, Key::Tab, Mods::default());
        press(&mut rt, Key::Down, Mods::default());
        assert!(matches!(
            row(&rt.state, palette(&rt).selected),
            Row::Person(_, ref name, _) if name == MARIA
        ));
        press(&mut rt, Key::Enter, Mods::default());
        // A resposta da pessoa ainda não veio: nada da busca «mar» sob o título dela.
        assert!(palette(&rt).found.is_none(), "a resposta de «mar» saiu");
        assert!(labels(&rt).is_empty(), "nenhuma linha: {:?}", labels(&rt));
        assert!(rt.find("palette-sec-0").is_none());
        release.send(()).unwrap();
        landed(&mut rt);
        let total = palette(&rt).found.as_ref().unwrap().total;
        assert_eq!(total, 4);
        assert_eq!(
            text_of(&rt, "palette-sec-0"),
            format!("Itens de {MARIA} · 4")
        );
        drop(release);
    }

    #[test]
    fn a_failed_search_clears_the_list_and_says_so_in_the_list() {
        let (mut rt, slow, release) = slow_live();
        drop(release);
        ctrl_k(&mut rt);
        typ(&mut rt, "mar");
        landed(&mut rt);
        slow.panic_next.store(true, Ordering::SeqCst);
        typ(&mut rt, "x");
        settle(&mut rt, "a busca falhou", |rt| rt.state.finds.is_empty());
        assert!(palette(&rt).found.is_none(), "a lista de «mar» saiu");
        assert!(labels(&rt).is_empty());
        assert!(
            rt.find("palette-count").is_none(),
            "sem o total de outra busca"
        );
        assert_eq!(
            text_of(&rt, "palette-failed-text"),
            "A busca falhou. Digite de novo para tentar."
        );
        assert!(chat_of(&rt).composer.send_error.is_none(), "nunca no campo");
        // Enter não abre nada de outra busca.
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.state.palette.is_some());
        // Digitar de novo tenta de novo.
        press(&mut rt, Key::Backspace, Mods::default());
        landed(&mut rt);
        assert!(rt.find("palette-failed").is_none());
        assert_eq!(palette(&rt).found_for, "mar");
    }

    #[test]
    fn the_failure_line_in_english() {
        let mut s = chat_state(Default::default());
        busca(&mut s);
        s.lang = crate::i18n::Lang::En;
        if let Some(p) = &mut s.palette {
            p.found = None;
            p.failed = true;
        }
        let rt = rt(s);
        assert_eq!(
            text_of(&rt, "palette-failed-text"),
            "The search failed. Type again to retry."
        );
    }

    /// As chaves dos recentes, na ordem.
    fn recent_names(s: &State) -> Vec<String> {
        s.recent
            .iter()
            .map(|r| match r {
                crate::state::Recent::Project(_, n) | crate::state::Recent::Person(_, n) => {
                    n.clone()
                }
                crate::state::Recent::Item(l) => l.claim.text.clone(),
            })
            .collect()
    }

    #[test]
    fn what_was_deleted_or_left_the_sidebar_leaves_the_recents() {
        let mut rt = scene(busca_vazia, crate::app::SIZE, false);
        let launch = rt
            .state
            .recent
            .iter()
            .find_map(|r| match r {
                crate::state::Recent::Item(l) if l.claim.text.starts_with("Lançamento") => {
                    Some(l.claim.message)
                }
                _ => None,
            })
            .unwrap();
        tell(&mut rt, crate::worker::Event::Removed(launch));
        assert_eq!(
            recent_names(&rt.state),
            [
                crate::sample::SITE,
                "Marcar a reunião do conselho fiscal de janeiro",
                MARIA,
                crate::sample::RELATORIOS,
            ]
        );
        // O projeto que sai da barra lateral sai dos recentes.
        let inbox = chat_of(&rt).shell.inbox_open;
        let rows: Vec<_> = chat_of(&rt)
            .shell
            .projects
            .iter()
            .filter(|p| p.name != crate::sample::RELATORIOS)
            .cloned()
            .collect();
        tell(&mut rt, crate::worker::Event::Sidebar(inbox, rows));
        assert_eq!(
            recent_names(&rt.state),
            [
                crate::sample::SITE,
                "Marcar a reunião do conselho fiscal de janeiro",
                MARIA,
            ]
        );
        assert_eq!(labels(&rt).len(), 3 + 4, "a lista desenha o que sobrou");
    }

    #[test]
    fn a_recent_item_whose_project_is_gone_still_opens_in_the_panel() {
        let mut s = chat_state(Default::default());
        busca_vazia(&mut s);
        // O item de RELATORIOS, e a barra lateral sem esse projeto.
        s.chat
            .shell
            .projects
            .retain(|p| p.name != crate::sample::RELATORIOS);
        let before = format!("{:?}", project_of(&s));
        let mut rt = rt(s);
        press(&mut rt, Key::Down, Mods::default());
        assert_eq!(
            text_of(&rt, "palette-row-1-label"),
            "Marcar a reunião do conselho fiscal de janeiro"
        );
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.state.palette.is_none());
        assert!(rt.state.panel.is_some(), "o painel abre sobre a tela");
        assert_eq!(
            format!("{:?}", project_of(&rt.state)),
            before,
            "a tela fica"
        );
    }

    fn project_of(s: &State) -> Option<Option<ibid_core::ids::EntityId>> {
        match &s.screen {
            Screen::Project(p) => Some(p.id),
            _ => None,
        }
    }

    #[test]
    fn a_recent_item_without_a_project_opens_in_the_panel_too() {
        let mut s = chat_state(Default::default());
        busca_vazia(&mut s);
        let id = match s.recent.get_mut(1) {
            Some(crate::state::Recent::Item(l)) => {
                l.projects = vec![ibid_core::model::INBOX_NAME.to_owned()];
                l.claim.id
            }
            _ => panic!("um item nos recentes"),
        };
        let before = format!("{:?}", project_of(&s));
        let mut rt = rt(s);
        press(&mut rt, Key::Down, Mods::default());
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.state.palette.is_none());
        assert_eq!(rt.state.panel.as_ref().map(|p| p.id), Some(id));
        assert_eq!(
            format!("{:?}", project_of(&rt.state)),
            before,
            "a tela fica"
        );
    }

    #[test]
    fn a_landed_reply_is_announced_and_the_list_is_named_results() {
        let mut rt = live();
        ctrl_k(&mut rt);
        rt.take_announcements();
        typ(&mut rt, "mar");
        landed(&mut rt);
        assert_eq!(
            rt.take_announcements(),
            [("8 resultados".to_owned(), rune::LiveRegion::Polite)]
        );
        assert_eq!(el(&rt, "palette-list").label.as_deref(), Some("Resultados"));
        // A linha escolhida é a ativa do campo, que guarda o foco.
        press(&mut rt, Key::Down, Mods::default());
        let field = field_node(&rt);
        assert!(
            field.contains(r#""activeDescendant":"palette-row-1""#),
            "o campo aponta a linha escolhida: {field}"
        );
        typ(&mut rt, "zzq");
        landed(&mut rt);
        assert_eq!(
            rt.take_announcements(),
            [("Nada com «marzzq».".to_owned(), rune::LiveRegion::Polite)]
        );
    }

    /// O nó do campo da busca na árvore de acessibilidade, como texto.
    fn field_node(rt: &Runtime<State>) -> String {
        fn find(v: &rune::rune_json::Value) -> Option<String> {
            if v.get("key").and_then(|k| k.as_str()) == Some(FIELD) {
                return Some(v.to_string());
            }
            v.get("children")?.as_array()?.iter().find_map(find)
        }
        find(&rt.accessibility_json()).expect("o campo na árvore")
    }

    #[test]
    fn a_landed_reply_resets_the_choice_to_the_first_row() {
        let mut rt = live();
        ctrl_k(&mut rt);
        typ(&mut rt, "mar");
        landed(&mut rt);
        press(&mut rt, Key::Down, Mods::default());
        press(&mut rt, Key::Down, Mods::default());
        assert_eq!(palette(&rt).selected, 2);
        typ(&mut rt, "c");
        landed(&mut rt);
        assert_eq!(palette(&rt).selected, 0);
    }

    #[test]
    fn ctrl_shift_k_does_not_toggle_the_palette() {
        let mut rt = rt(chat_state(Default::default()));
        press(
            &mut rt,
            Key::Command('k'),
            Mods {
                shift: true,
                ..CTRL
            },
        );
        assert!(rt.state.palette.is_none());
        ctrl_k(&mut rt);
        press(
            &mut rt,
            Key::Command('k'),
            Mods {
                shift: true,
                ..CTRL
            },
        );
        assert!(rt.state.palette.is_some());
    }

    #[test]
    fn narrow_the_panel_is_48_from_the_top_and_the_last_go_to_row_shows() {
        for lang in [crate::i18n::Lang::Pt, crate::i18n::Lang::En] {
            let mut s = chat_state(Default::default());
            busca_vazia(&mut s);
            s.lang = lang;
            let rt = rt_sized(s, (720.0, 480.0), false);
            assert_eq!(el(&rt, "palette").rect[1], 48.0);
            let last = el(&rt, "palette-row-7");
            assert_eq!(last.visible[3], last.rect[3], "«Ajustes» inteira à mostra");
        }
        let rt = scene(busca_vazia, crate::app::SIZE, false);
        assert_eq!(el(&rt, "palette").rect[1], 96.0, "larga: 96");
    }

    #[test]
    fn a_capped_search_titles_its_items_more_than_200() {
        let rt = scene(busca_muitos, crate::app::SIZE, false);
        let title = (0..5)
            .filter_map(|i| rt.find(&format!("palette-sec-{i}")).map(|_| i))
            .map(|i| text_of(&rt, &format!("palette-sec-{i}")))
            .last()
            .unwrap();
        assert_eq!(title, "Itens · mais de 200");
    }

    #[test]
    fn the_bold_of_a_match_is_weight_only_so_a_muted_row_keeps_its_colour() {
        assert_eq!(
            super::bold("Lançamento passa para março de 2027", "mar"),
            [rune::Span::new(23, 26).weight(crate::theme::type_::STRONG)]
        );
    }

    #[test]
    fn a_palette_left_open_when_the_screen_turns_fatal_takes_no_key() {
        let mut rt = scene(busca, crate::app::SIZE, false);
        rt.update(|s, _| s.screen = Screen::Fatal(OpenError::Newer));
        rt.frame(0.016);
        press(&mut rt, Key::Down, Mods::default());
        assert!(rt.state.palette.is_none(), "a busca sai com a tela de erro");
    }
}
