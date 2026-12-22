//! Search (`Ctrl K`, board `busca/01`): `.popup.is-palette` over the scrim, 640 wide at 96 from the
//! top, with the field, the list in sections and the foot with the keys and the total. And the
//! «Buscar ou ir para» control that opens it, at the top of the sidebar and in the narrow window's
//! strip.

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

/// Search open, over the scrim. A click outside or `Esc` closes it and returns focus.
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
        // The field keeps focus; the chosen row is the active one for the screen reader.
        .active_descendant(if all.is_empty() {
            String::new()
        } else {
            row_key(selected)
        });
    // With the person in the filter, the field without the hint: the chip already says what is
    // searched.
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
        // `.popup .note`: 8 inside the list's 4, like the rows.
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
        crate::view::parts::scroll_bar(t, list)
    };
    let pairs: Vec<(&str, &str)> = if nothing || p.failed {
        vec![(tr.esc(), tr.hint_closes())]
    } else if p.person.is_some() {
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
        // Clicking a row does not take focus from the field.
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
    // `.scrim.is-top`: 96 from the top; in the narrow window, 48 (`padding-top: var(--space-6)`).
    let top = if narrow { space::S48 } else { size::SCRIM_TOP };
    scrim(t, "palette-scrim", Some(top), panel)
}

/// `.popup .sec`: 11/16, uppercase, gray.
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

/// The name or the text, on one line with "…", with the spans the query matches in bold. A
/// span that does not fall on a letter boundary (does not happen with `hits`) stays without bold.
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
    // The tests check the bold spans by what the view asked for.
    #[cfg(test)]
    let l = l.test_id(format!("{ranges:?}"));
    l
}

/// The spans of `shown` that the query matches, in bold.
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

/// `.popup .opt .meta`: gray, 12, on the right.
fn meta(t: &Theme, i: usize, shown: String) -> El {
    text(shown)
        .key(format!("{}-meta", row_key(i)))
        .font(type_::TAG)
        .color(t.text_muted)
}

/// A row (`.popup .opt`): the chosen one with only the background, no bar and no weight change; on
/// hover, a weaker background.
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
    let project_icon = |id| super::color::glyph(s, t, tr, id, size::ICON);
    let q = p.found_for.as_str();
    match r {
        Row::Go(dest, name) => {
            let (glyph, count) = match dest {
                Dest::Inbox => (&icons::INBOX, Some(s.chat.shell.inbox_open)),
                Dest::Todo => (&icons::TODO, Some(s.chat.shell.todo)),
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

/// `.kindw`: the item's kind, its icon and its name, in an 80 column, gray (grows if the word does
/// not fit).
fn kind_word(t: &Theme, tr: &T, kind: ibid_core::model::ClaimKind) -> El {
    row()
        .items_center()
        .gap(space::S4)
        .min_w(size::KIND_W)
        .child(super::parts::kind_icon(t, kind))
        .child(
            text(kind_name(tr.0, kind))
                .font(type_::SMALL)
                .color(t.text_muted),
        )
}

/// The item's projects, gray, at most 200, cut with "…".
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

/// An item row: the kind, the text, the label when it is simply no longer valid (gray and
/// after the valid ones) and the projects.
fn item(s: &State, o: El, line: &CardLine, i: usize, q: &str, (t, tr): (&Theme, &T)) -> El {
    let c = &line.claim;
    let stale = line.standing == Standing::Current
        && s.chat
            .shell
            .stale
            .iter()
            .any(|(_, notes)| notes.contains(&c.message));
    let badge = match line.standing {
        Standing::SupersededBy(_) => Some((Tag::Neutral, tr.tag_replaced(c.kind))),
        Standing::ConcludedBy(_) => Some((Tag::Success, tr.tag_completed().into())),
        Standing::Retracted => Some((Tag::Neutral, tr.tag_undone(c.kind))),
        Standing::Pending(_) => Some((Tag::Neutral, tr.tag_pending().into())),
        Standing::Current if stale => Some((Tag::Warn, tr.tag_stale().into())),
        Standing::Current => None,
    };
    let past = !matches!(line.standing, Standing::Current);
    o.label(c.text.clone())
        .child(kind_word(t, tr, c.kind))
        .child(label(t, i, &c.text, q, past))
        .children(
            badge.map(|(kind, word): (Tag, String)| {
                tag(t, kind, &format!("{}-tag", row_key(i)), word)
            }),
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

    /// Row `i` of the open search.
    fn row(s: &State, i: usize) -> Row {
        let p = s.palette.as_ref().expect("the open search");
        crate::screens::palette::rows(p, s, &crate::i18n::T(s.lang))
            .into_iter()
            .nth(i)
            .expect("the row")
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
        rt.state.palette.as_ref().expect("the open search")
    }

    /// The text of each row of the list, in order.
    fn labels(rt: &Runtime<State>) -> Vec<String> {
        (0..)
            .map_while(|i| rt.find(&format!("palette-row-{i}-label")).map(|_| i))
            .map(|i| text_of(rt, &format!("palette-row-{i}-label")))
            .collect()
    }

    /// C15: with nothing to choose or open, only the key that does something is on show.
    #[test]
    fn the_footer_of_a_search_with_no_result_only_shows_esc() {
        let rt = scene(busca_nada, crate::app::SIZE, false);
        assert_eq!(text_of(&rt, "palette-hints-0"), "fechar");
        assert!(rt.find("palette-hints-1").is_none(), "no ↑↓, ↵ or Tab");
    }

    #[test]
    fn board_busca_01_typing_mar() {
        for dark in [false, true] {
            let t = theme(dark);
            let rt = scene(busca, crate::app::SIZE, dark);
            assert_eq!(text_of(&rt, "palette-sec-0"), "Projetos");
            assert_eq!(text_of(&rt, "palette-sec-1"), "Pessoas");
            assert_eq!(text_of(&rt, "palette-sec-3"), "Itens");
            assert!(rt.find("palette-sec-2").is_none(), "three sections");
            // The span «mar» of «março» in bold: what the view asked of the text.
            let all = labels(&rt);
            let i = all
                .iter()
                .position(|l| l == "Lançamento passa para março de 2027")
                .expect("the March item");
            let at = all[i].find("março").unwrap();
            let label = el(&rt, &format!("palette-row-{i}-label"));
            assert_eq!(label.test_id, Some(format!("[{:?}]", at..at + 3)));
            // The ones no longer valid: the last two, gray, with the label.
            let n = all.len();
            for (row, word) in [(n - 2, "Concluída"), (n - 1, "Substituída")] {
                let label = el(&rt, &format!("palette-row-{row}-label"));
                assert_eq!(label.text_color.map(|c| c.hex()), Some(t.text_muted.hex()));
                assert_eq!(text_of(&rt, &format!("palette-row-{row}-tag")), word);
            }
            for row in 0..n - 2 {
                assert!(rt.find(&format!("palette-row-{row}-tag")).is_none());
            }
            // The chosen one is only the background: no border, the text weight the same as the
            // others'.
            let (first, second) = (el(&rt, "palette-row-0"), el(&rt, "palette-row-1"));
            assert_eq!(first.fill.hex(), t.tint_selected.hex());
            assert_eq!(second.effective_fill, None);
            assert_eq!(first.border_color, None);
            assert_eq!(first.rect[0], second.rect[0]);
            let weight = |k: &str| el(&rt, k).text_style.unwrap().weight;
            assert_eq!(weight("palette-row-0-label"), weight("palette-row-1-label"));
            assert_eq!(text_of(&rt, "palette-count"), format!("{n} resultados"));
            assert_eq!(text_of(&rt, "palette-hints-2"), "próximo grupo");
            // 640 wide, 96 from the top.
            let r = el(&rt, "palette").rect;
            assert_eq!((r[1], r[2]), (96.0, 640.0));
            assert!(
                el(&rt, "composer").inert,
                "the screen behind receives nothing"
            );
        }
    }

    #[test]
    fn board_busca_01_the_empty_field() {
        let rt = scene(busca_vazia, crate::app::SIZE, false);
        assert_eq!(text_of(&rt, "palette-sec-0"), "Recentes");
        assert_eq!(text_of(&rt, "palette-sec-5"), "Ir para");
        assert_eq!(
            labels(&rt)[5..],
            [
                "Chat",
                "Pendências",
                "Notas sem projeto",
                "Configurações",
                "Novo projeto"
            ]
            .map(String::from)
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
        assert!(rt.find("palette-count").is_none(), "no search, no total");
        assert!(
            rt.find("palette-row-5-meta").is_none(),
            "the chat with no number"
        );
    }

    #[test]
    fn board_busca_01_narrow() {
        let rt = scene(busca, (720.0, 480.0), false);
        let r = el(&rt, "palette").rect;
        // 640 fit in 720 - 32: centered, with more than 16 on each side.
        assert_eq!(r[2], 640.0);
        assert_eq!(r[0], (720.0 - 640.0) / 2.0);
        assert!(r[0] >= 16.0 && r[0] + r[2] <= 720.0 - 16.0);
        assert!(
            r[1] + r[3] <= 480.0 - 16.0 + 0.5,
            "inside the window: {r:?}"
        );
        assert!(el(&rt, "palette-list").scroll_axes[1], "the list scrolls");
        assert!(rt.find("find-control-top").is_some(), "in the top strip");
    }

    #[test]
    fn nothing_found_says_what_was_searched() {
        for (lang, said) in [
            (
                crate::i18n::Lang::Pt,
                "Nenhum resultado para «orçamento hostgator».",
            ),
            (
                crate::i18n::Lang::En,
                "No results for “orçamento hostgator”.",
            ),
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
        assert_eq!(f.items.len(), PALETTE_ROWS, "at most 50 items in the list");
        assert_eq!(text_of(&rt, "palette-count"), "mais de 200 resultados");
        let items_title = (0..5)
            .find_map(|i| rt.find(&format!("palette-sec-{i}")).map(|_| i))
            .map(|i| text_of(&rt, &format!("palette-sec-{i}")));
        assert!(items_title.is_some());
        let list = el(&rt, "palette-list");
        assert!(list.scroll_axes[1]);
        assert!(list.rect[3] <= 416.0, "scrolls inside 416: {:?}", list.rect);
        // ↑ wraps around to the last row, and the list scrolls to it.
        press(&mut rt, Key::Up, Mods::default());
        rt.frame(0.5);
        let last = labels(&rt).len() - 1;
        assert_eq!(palette(&rt).selected, last);
        let row = el(&rt, &format!("palette-row-{last}"));
        assert!(row.visible[3] > 0.0, "the chosen one in view");
        // The time to mount the 50-item list, on every key.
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
                "pode estar desatualizado",
                "Pendente",
                "Excluída",
                "Substituída"
            ]
        );
    }

    /// The search notes with a real worker (no model).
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
        // Tab goes to the people; ↓ chooses Maria.
        press(&mut rt, Key::Tab, Mods::default());
        press(&mut rt, Key::Down, Mods::default());
        assert!(matches!(
            row(&rt.state, palette(&rt).selected),
            Row::Person(_, ref name, _) if name == MARIA
        ));
        press(&mut rt, Key::Enter, Mods::default());
        assert_eq!(text_of(&rt, "palette-chip"), format!("@{MARIA}"));
        assert_eq!(
            palette(&rt).field.text,
            "",
            "the text goes, the person stays"
        );
        landed(&mut rt);
        let total = palette(&rt).found.as_ref().unwrap().total;
        assert_eq!(
            text_of(&rt, "palette-sec-0"),
            format!("Itens de {MARIA} · {total}")
        );
        assert_eq!(text_of(&rt, "palette-hints-1"), "tirar a pessoa do filtro");
        assert_eq!(focused(&rt).as_deref(), Some(FIELD));
        // The text narrows the list.
        typ(&mut rt, "reuni");
        landed(&mut rt);
        assert_eq!(
            labels(&rt),
            ["Marcar a reunião do conselho fiscal de janeiro"]
        );
        for _ in 0.."reuni".len() {
            press(&mut rt, Key::Backspace, Mods::default());
        }
        assert!(rt.find("palette-chip").is_some(), "only the text went");
        press(&mut rt, Key::Backspace, Mods::default());
        assert!(
            rt.find("palette-chip").is_none(),
            "⌫ on empty removes the person"
        );
        assert_eq!(
            text_of(&rt, "palette-sec-0"),
            "Recentes",
            "the person in the recents"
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
        assert!(rt.state.palette.is_none(), "the search closes");
        assert!(matches!(rt.state.screen, Screen::Chat), "the screen stays");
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
        assert!(rt.state.panel.is_none(), "Esc closes the panel");
        assert_eq!(
            focused(&rt).as_deref(),
            Some("field"),
            "focus goes back to the field"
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
        // Three queries while the first waits: the window waits for none.
        typ(&mut rt, "m");
        settle(&mut rt, "a primeira busca começou", |_| {
            slow.calls.load(Ordering::SeqCst) == 1
        });
        typ(&mut rt, "ar");
        let first = *rt.state.finds.first().unwrap();
        assert_eq!(rt.state.finds.len(), 3);
        // Release only the first: its answer arrives and does not get in.
        release.send(()).unwrap();
        settle(&mut rt, "a resposta da primeira", |rt| {
            !rt.state.finds.contains(&first)
        });
        assert!(
            palette(&rt).found.is_none(),
            "the old answer does not get in"
        );
        assert_eq!(rt.state.finds.len(), 2, "the middle one and the last");
        release.send(()).unwrap();
        landed(&mut rt);
        assert!(
            rt.state.finds.is_empty(),
            "the middle one, skipped, does not stay waiting"
        );
        assert_eq!(palette(&rt).found_for, "mar");
        assert_eq!(
            *slow.asked.lock().unwrap(),
            ["m", "mar"],
            "the middle one never ran"
        );
        let shown = labels(&rt);
        assert!(!shown.is_empty());
        // Typing again, the list keeps the answer of «mar» until the new one arrives.
        typ(&mut rt, "c");
        rt.frame(0.1);
        assert_eq!(labels(&rt), shown, "the list does not flash empty");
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
        // Closed, the failure of a search still in progress also goes away.
        slow.panic_next.store(true, Ordering::SeqCst);
        typ(&mut rt, "a");
        press(&mut rt, Key::Escape, Mods::default());
        settle(&mut rt, "a busca falhou", |rt| rt.state.finds.is_empty());
        assert!(chat_of(&rt).composer.send_error.is_none());
    }

    /// A project page without a worker, with focus in the compose field.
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
            "focus in the search field"
        );
        // Tab never leaves the search.
        for _ in 0..6 {
            press(&mut rt, Key::Tab, Mods::default());
            assert_eq!(focused(&rt).as_deref(), Some(FIELD));
        }
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.find("palette").is_none());
        assert_eq!(focused(&rt).as_deref(), Some("field"), "focus comes back");
        // Ctrl K again opens; once more closes.
        ctrl_k(&mut rt);
        assert!(rt.find("palette").is_some());
        ctrl_k(&mut rt);
        assert!(rt.find("palette").is_none());
        assert_eq!(focused(&rt).as_deref(), Some("field"));
        // The sidebar control opens; a click on the scrim closes.
        click(&mut rt, "find-control");
        assert!(rt.find("palette").is_some());
        rt.pointer_down(100.0, 700.0);
        rt.pointer_up(100.0, 700.0);
        rt.frame(0.016);
        assert!(rt.find("palette").is_none(), "a click outside closes");
        assert_eq!(focused(&rt).as_deref(), Some("find-control"));
    }

    #[test]
    fn from_the_open_sidebar_the_focus_comes_back_to_the_button_that_opens_it() {
        let mut rt = rt_sized(chat_state(Default::default()), (720.0, 480.0), false);
        click(&mut rt, "drawer-open");
        click(&mut rt, "find-control");
        assert!(rt.find("palette").is_some());
        assert!(rt.find("drawer-scrim").is_none(), "the bar closes");
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.find("palette").is_none());
        assert_eq!(focused(&rt).as_deref(), Some("drawer-open"));
    }

    /// The chosen row of the project page below the search.
    fn page_selected(rt: &Runtime<State>) -> Option<crate::screens::project::RowKey> {
        match &rt.state.screen {
            Screen::Project(p) => p.selected.clone(),
            _ => panic!("the project page"),
        }
    }

    #[test]
    fn with_the_palette_open_the_project_page_underneath_gets_no_arrows_nor_enter() {
        // With results: ↑ ↓ move in the search, not in the page's rows.
        let mut rt = scene(busca, crate::app::SIZE, false);
        press(&mut rt, Key::Down, Mods::default());
        press(&mut rt, Key::Up, Mods::default());
        press(&mut rt, Key::Down, Mods::default());
        assert_eq!(palette(&rt).selected, 1);
        assert_eq!(page_selected(&rt), None);
        // Nothing found: the keys die in the search, which stays open.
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
        // Chat, Notas sem projeto, Configurações, Novo projeto: ↑ wraps around to Novo projeto, which
        // opens the dialog on top of the page.
        press(&mut rt, Key::Up, Mods::default());
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.state.palette.is_none());
        assert!(rt.state.new_project.is_some());
        assert!(
            matches!(rt.state.screen, Screen::Project(_)),
            "the screen stays"
        );
        press(&mut rt, Key::Escape, Mods::default());
        ctrl_k(&mut rt);
        press(&mut rt, Key::Up, Mods::default());
        press(&mut rt, Key::Up, Mods::default());
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.state.palette.is_none());
        assert!(matches!(rt.state.screen, Screen::Settings(_)));
        assert!(
            rt.state.recent.is_empty(),
            "going to does not enter the recents"
        );
        // From settings, Ctrl K also opens.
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

        // The answer to a question also stays, and focus goes back to it.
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
        assert!(
            rt.state.palette.is_none(),
            "the key belongs to the input method"
        );
        rt.finish_composition();
        rt.frame(0.016);
        ctrl_k(&mut rt);
        assert!(rt.state.palette.is_some());

        let mut fatal = crate::testing::rt(state(Screen::Fatal(OpenError::Newer)));
        ctrl_k(&mut fatal);
        assert!(fatal.state.palette.is_none());
    }

    // ---- Fix round 1 ----

    /// The search notes with the search slowed: each query waits for a signal in `release`.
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
        // «m» and then «mar» (the middle one is skipped): two signals.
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
        // The person's answer has not come yet: nothing from the «mar» search under its title.
        assert!(palette(&rt).found.is_none(), "the answer of «mar» left");
        assert!(labels(&rt).is_empty(), "no row: {:?}", labels(&rt));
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
        assert!(palette(&rt).found.is_none(), "the list of «mar» left");
        assert!(labels(&rt).is_empty());
        assert!(
            rt.find("palette-count").is_none(),
            "without another search's total"
        );
        assert_eq!(
            text_of(&rt, "palette-failed-text"),
            "A busca falhou. Digite de novo para tentar."
        );
        assert!(
            chat_of(&rt).composer.send_error.is_none(),
            "never in the field"
        );
        // Enter opens nothing from another search.
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.state.palette.is_some());
        // Typing again tries again.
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
            "The search failed. Type again to try again."
        );
    }

    /// The keys of the recents, in order.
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
        // The project that leaves the sidebar leaves the recents.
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
        assert_eq!(labels(&rt).len(), 3 + 5, "the list draws what is left");
    }

    #[test]
    fn a_recent_item_whose_project_is_gone_still_opens_in_the_panel() {
        let mut s = chat_state(Default::default());
        busca_vazia(&mut s);
        // The RELATORIOS item, and the sidebar without that project.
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
        assert!(rt.state.panel.is_some(), "the panel opens over the screen");
        assert_eq!(
            format!("{:?}", project_of(&rt.state)),
            before,
            "the screen stays"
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
            _ => panic!("an item in the recents"),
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
            "the screen stays"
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
        // The chosen row is the field's active one, which keeps focus.
        press(&mut rt, Key::Down, Mods::default());
        let field = field_node(&rt);
        assert!(
            field.contains(r#""activeDescendant":"palette-row-1""#),
            "the field points to the chosen row: {field}"
        );
        typ(&mut rt, "zzq");
        landed(&mut rt);
        assert_eq!(
            rt.take_announcements(),
            [(
                "Nenhum resultado para «marzzq».".to_owned(),
                rune::LiveRegion::Polite
            )]
        );
    }

    /// The field's node in the accessibility tree, as text.
    fn field_node(rt: &Runtime<State>) -> String {
        fn find(v: &rune::rune_json::Value) -> Option<String> {
            if v.get("key").and_then(|k| k.as_str()) == Some(FIELD) {
                return Some(v.to_string());
            }
            v.get("children")?.as_array()?.iter().find_map(find)
        }
        find(&rt.accessibility_json()).expect("the field in the tree")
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
            assert_eq!(
                last.visible[3], last.rect[3],
                "«Configurações» whole in view"
            );
        }
        let rt = scene(busca_vazia, crate::app::SIZE, false);
        assert_eq!(el(&rt, "palette").rect[1], 96.0, "wide: 96");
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
        assert!(
            rt.state.palette.is_none(),
            "the search leaves with the error screen"
        );
    }
}
