//! Os boards de `design/telas/chat` conferidos sem janela: cada um montado das notas de exemplo
//! (as mesmas cenas de `--snap`), com as peças que ele pede presentes e dentro da janela, nos
//! dois temas; nenhum texto de botão, link, etiqueta ou faixa cortado, nos dois idiomas, a 720 e
//! a 1280; e o caminho do Tab.
//!
//! Fica dentro do crate, e não em `tests/`, porque as cenas e as notas de exemplo só existem com
//! `cfg(test)` ou a feature `scenes`: assim `cargo test --workspace`, sem feature, já os roda.

use rune::{ElementInfo, Key, Mods, Runtime};

use crate::app::{SCENES, SIZE};
use crate::i18n::Lang;
use crate::state::{Screen, State};
use crate::testing::{el, press, rt_sized, state, text_of};
use crate::theme::size::MIN_WINDOW;

/// A cena `name` em `lang`, numa janela de `size`.
fn scene(name: &str, lang: Lang, size: (f32, f32), dark: bool) -> Runtime<State> {
    let (_, apply) = SCENES
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("sem a cena «{name}»"));
    let mut s = State {
        lang,
        ..state(Screen::Chat(Box::default()))
    };
    apply(&mut s);
    rt_sized(s, size, dark)
}

fn inside(r: [f32; 4], (w, h): (f32, f32)) -> bool {
    r[0] >= -0.5 && r[1] >= -0.5 && r[0] + r[2] <= w + 0.5 && r[1] + r[3] <= h + 0.5
}

fn matches(e: &ElementInfo, prefix: &str) -> bool {
    e.key
        .as_deref()
        .is_some_and(|k| k == prefix || k.starts_with(&format!("{prefix}-")))
}

/// Cada chave (ou prefixo de chave: `msg` vale por `msg-<id>`) aparece, e ao menos uma delas
/// inteira dentro da janela; nenhuma de `absent` aparece.
fn board(rt: &Runtime<State>, size: (f32, f32), keys: &[&str], absent: &[&str]) {
    let all = rt.elements();
    for k in keys {
        let found: Vec<_> = all.iter().filter(|e| matches(e, k)).collect();
        assert!(!found.is_empty(), "sem «{k}»");
        assert!(
            found.iter().any(|e| inside(e.rect, size)),
            "«{k}» fora da janela: {:?}",
            found.iter().map(|e| e.rect).collect::<Vec<_>>()
        );
    }
    for k in absent {
        assert!(!all.iter().any(|e| matches(e, k)), "«{k}» não devia estar");
    }
}

const COMPOSER: &[&str] = &["composer", "field", "attach", "send"];
const SIDEBAR: &[&str] = &["sidebar", "brand", "nav-chat", "nav-inbox", "projects"];

#[test]
fn board_01_the_default_chat() {
    for dark in [false, true] {
        let rt = scene("padrao", Lang::Pt, SIZE, dark);
        let stream = [
            "day",
            "msg",
            "time",
            "more",
            "compact",
            "failed",
            "retry",
            "ask",
            "option",
            "answer-text",
            "dismiss",
            "result",
            "diff",
            "undo",
            "waiting",
            "spin",
        ];
        board(
            &rt,
            SIZE,
            &[SIDEBAR, &stream, COMPOSER].concat(),
            &["topbar", "banner"],
        );
    }
}

#[test]
fn board_02_the_empty_chat() {
    for dark in [false, true] {
        let rt = scene("vazio", Lang::Pt, SIZE, dark);
        let empty = ["empty-title", "empty-body", "empty-example", "empty-hint"];
        board(&rt, SIZE, &[SIDEBAR, &empty, COMPOSER].concat(), &["msg"]);
    }
}

#[test]
fn board_03_the_database_that_does_not_open() {
    for dark in [false, true] {
        let rt = scene("banco-nao-abre", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &[
                "fatal-tag",
                "fatal-title",
                "fatal-body",
                "fatal-path",
                "fatal-detail",
                "fatal-retry",
                "fatal-folder",
                "fatal-copy",
            ],
            &["sidebar", "composer", "topbar"],
        );
    }
}

#[test]
fn board_04_without_network() {
    for dark in [false, true] {
        let rt = scene("sem-rede", Lang::Pt, SIZE, dark);
        let offline = [
            "banner",
            "banner-text",
            "banner-retry",
            "queued",
            "offline-since",
            "host-status",
            "host-retry",
            "host-detail",
        ];
        board(&rt, SIZE, &[SIDEBAR, &offline, COMPOSER].concat(), &[]);
    }
}

#[test]
fn board_05_the_narrow_window() {
    for dark in [false, true] {
        let rt = scene("padrao", Lang::Pt, MIN_WINDOW, dark);
        board(
            &rt,
            MIN_WINDOW,
            &[&["topbar", "drawer-open", "msg", "time", "more"], COMPOSER].concat(),
            &["sidebar"],
        );
        // A coluna da hora continua com 48, e o "mais" sob a hora, sem chegar ao texto.
        let newest = rt
            .elements()
            .into_iter()
            .filter(|e| matches(e, "msg"))
            .max_by(|a, b| a.rect[1].total_cmp(&b.rect[1]))
            .and_then(|e| e.key)
            .expect("uma mensagem");
        let id = &newest["msg-".len()..];
        let time = el(&rt, &format!("time-{id}")).rect;
        let more = el(&rt, &format!("more-{id}")).rect;
        let text = el(&rt, &format!("text-{id}")).rect;
        assert_eq!(time[2], crate::theme::size::TIME);
        assert!(more[1] >= time[1] + time[3] - 0.5, "{more:?} sob {time:?}");
        assert!(more[0] + more[2] <= text[0], "{more:?} antes de {text:?}");
        assert!(inside(more, MIN_WINDOW));
    }
}

#[test]
fn board_06_the_window_in_english() {
    for size in [SIZE, MIN_WINDOW] {
        let rt = scene("padrao", Lang::En, size, false);
        let keys: &[&str] = if size == SIZE {
            &["nav-inbox", "msg", "undo", "dismiss", "answer-text", "send"]
        } else {
            &["drawer-open", "msg", "send"]
        };
        board(&rt, size, keys, &[]);
        assert_eq!(text_of(&rt, "send"), "Send");
        assert_eq!(text_of(&rt, "attach"), "Attach");
        let texts: Vec<_> = rt.elements().into_iter().filter_map(|e| e.text).collect();
        assert!(texts.iter().any(|t| t == "14:03"), "a hora com dois pontos");
        if size == SIZE {
            assert_eq!(text_of(&rt, "nav-inbox-label"), "Notes without a project");
            for (k, want) in [("undo", "Undo"), ("dismiss", "Dismiss")] {
                let got = rt
                    .elements()
                    .into_iter()
                    .find(|e| matches(e, k))
                    .and_then(|e| e.key)
                    .map(|key| text_of(&rt, &key));
                assert_eq!(got.as_deref(), Some(want));
            }
        } else {
            assert_eq!(
                el(&rt, "drawer-open").label.as_deref(),
                Some("Open the sidebar")
            );
        }
    }
}

#[test]
fn board_07_the_sheet_of_states() {
    for dark in [false, true] {
        let rt = scene("estados", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &[
                "compact",
                "open",
                "superseded",
                "show-more",
                "undo",
                "undo-kbd",
            ],
            &[],
        );
        // O texto longo cortado, com "Mostrar tudo", fica acima, rolando o fluxo.
        assert!(rt.elements().iter().any(|e| matches(e, "show-all")));
    }
}

#[test]
fn board_10_the_narrow_window_with_the_sidebar_open() {
    for dark in [false, true] {
        for name in ["barra-aberta", "barra-aberta-faixa"] {
            let rt = scene(name, Lang::Pt, MIN_WINDOW, dark);
            board(
                &rt,
                MIN_WINDOW,
                &[
                    "drawer-scrim",
                    "sidebar",
                    "drawer-close",
                    "nav-chat",
                    "projects",
                    "host-status",
                    "topbar",
                ],
                &[],
            );
            assert_eq!(el(&rt, "sidebar").rect, [0.0, 0.0, 240.0, 480.0]);
            assert!(el(&rt, "nav-chat").focused, "o foco já dentro, em Chat");
            if name == "barra-aberta-faixa" {
                assert!(el(&rt, "banner").inert, "a faixa fica atrás");
            }
        }
    }
}

/// O texto cortado de `rt`: com reticências, mais largo que a própria caixa ou que o botão onde
/// está, ou escondido pelos lados de quem o contém. Só quebra de linha é aceita.
fn cut(rt: &Runtime<State>, size: (f32, f32)) -> Vec<String> {
    let all = rt.elements();
    let mut bad = Vec::new();
    for e in all.iter().filter(|e| e.text.is_some() && !e.exiting) {
        let shown = e.text.clone().unwrap_or_default();
        let Some([w, _]) = e.text_size else { continue };
        let [x, _, rw, _] = e.rect;
        let [vx, _, vw, vh] = e.visible;
        // O botão do texto: o próprio link, ou o botão de que ele é filho.
        let control = e
            .parent
            .map(|p| &all[p])
            .filter(|p| p.role == "button")
            .or((e.role == "link").then_some(e));
        // Nomes de projeto e textos longos de propósito com reticências; nunca num botão, fora as
        // opções da lista de `#` e `@`, que cortam o nome do projeto ou da issue (board 07).
        let option =
            control.is_some_and(|c| c.key.as_deref().is_some_and(|k| k.starts_with("opt-")));
        if e.text_cut && (!e.truncate || (control.is_some() && !option)) {
            bad.push(format!("cortado: {shown}"));
        }
        if !e.truncate && !e.wrap && w > rw + 0.5 {
            bad.push(format!("maior que a caixa ({w} > {rw}): {shown}"));
        }
        if vh > 0.0 && (vx > x + 0.5 || vx + vw < x + rw - 0.5) && !e.truncate {
            bad.push(format!("escondido dos lados: {shown}"));
        }
        if let Some(c) = control {
            let [cx, _, cw, _] = c.rect;
            if x < cx - 0.5 || x + rw > cx + cw + 0.5 {
                bad.push(format!("fora do botão: {shown}"));
            }
        }
        if vh > 0.0 && (x < -0.5 || x + rw > size.0 + 0.5) {
            bad.push(format!("fora da janela: {shown}"));
        }
    }
    bad
}

/// Um quarto das cenas (`part` de 0 a 3, para rodarem em paralelo), cada uma nos dois idiomas, a
/// 720×480 e a 1280; as que têm a linha do GitHub também com a barra lateral aberta por cima do
/// chat a 720 (na janela estreita, é ela que mostra essa linha). Um só app por cena: o idioma e
/// o tamanho mudam nele.
fn walk(part: usize) {
    use crate::health::HostHealth;
    let mut bad = Vec::new();
    for (name, apply) in SCENES.iter().skip(part).step_by(4) {
        let mut s = state(Screen::Chat(Box::default()));
        apply(&mut s);
        let host = matches!(&s.screen, Screen::Chat(c) if !matches!(c.host, HostHealth::NotYet));
        let mut rt = rt_sized(s, MIN_WINDOW, false);
        for lang in [Lang::Pt, Lang::En] {
            for (size, drawer) in [(MIN_WINDOW, false), (SIZE, false), (MIN_WINDOW, true)] {
                if drawer && !host {
                    continue;
                }
                rt.update(move |s, _| {
                    s.lang = lang;
                    if let Screen::Chat(c) = &mut s.screen {
                        c.drawer = drawer;
                    }
                });
                rt.set_viewport(size, 1.0);
                rt.frame(0.016);
                let at = format!(
                    "{name} {lang:?} {size:?}{}",
                    if drawer { " aberta" } else { "" }
                );
                bad.extend(cut(&rt, size).into_iter().map(|b| format!("{at}: {b}")));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn no_label_is_cut_in_either_language_at_720_or_1280_first_quarter() {
    walk(0);
}

#[test]
fn no_label_is_cut_in_either_language_at_720_or_1280_second_quarter() {
    walk(1);
}

#[test]
fn no_label_is_cut_in_either_language_at_720_or_1280_third_quarter() {
    walk(2);
}

#[test]
fn no_label_is_cut_in_either_language_at_720_or_1280_fourth_quarter() {
    walk(3);
}

/// Do campo, o Tab passa por todas as ações do cartão mais novo e da barra lateral, e volta ao
/// campo; o anel de foco só aparece depois de uma tecla.
#[test]
fn tab_from_the_field_reaches_every_action_of_the_newest_card_and_the_sidebar() {
    let mut rt = scene("pergunta", Lang::Pt, SIZE, false);
    rt.update(|s, _| {
        if let Screen::Chat(c) = &mut s.screen {
            c.host = crate::sample::failed_read(ibid_core::ports::HostError::Offline, None);
        }
    });
    rt.frame(0.016);
    assert!(el(&rt, "field").focused, "o campo começa com o foco");
    assert!(
        !rt.elements().iter().any(|e| e.focus_visible),
        "sem anel antes de uma tecla"
    );
    let newest = crate::testing::chat_of(&rt)
        .cards
        .last()
        .map(|c| c.message.id)
        .expect("uma mensagem");
    let card = el(&rt, &crate::testing::key("msg", newest)).path;
    let mut wanted: Vec<String> = rt
        .elements()
        .into_iter()
        .filter(|e| e.focusable && !e.disabled && e.path.starts_with(&format!("{card}/")))
        .filter_map(|e| e.key)
        .collect();
    wanted.push("host-retry".into());
    assert!(
        wanted.len() >= 5,
        "opções, texto, descartar, mais: {wanted:?}"
    );

    let mut reached = Vec::new();
    for _ in 0..200 {
        press(&mut rt, Key::Tab, Mods::default());
        let now = rt
            .elements()
            .into_iter()
            .find(|e| e.focused)
            .expect("algo em foco");
        let k = now.key.clone().unwrap_or_default();
        assert!(now.focus_visible, "«{k}» sem anel depois do Tab");
        if k == "field" {
            break;
        }
        reached.push(k);
    }
    for k in &wanted {
        assert!(reached.contains(k), "o Tab não chega a «{k}»: {reached:?}");
    }
}
