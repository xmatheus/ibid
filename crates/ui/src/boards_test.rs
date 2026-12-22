//! The boards of `design/telas/chat` checked without a window: each one built from the sample notes
//! (the same scenes as `--snap`), with the pieces it asks for present and inside the window, in
//! both themes; no button, link, label or banner text cut off, in both languages, at 720 and at
//! 1280; and the Tab path.
//!
//! It lives inside the crate, not in `tests/`, because the scenes and the sample notes only exist
//! with `cfg(test)` or the `scenes` feature: so `cargo test --workspace`, without a feature,
//! already runs them.

use rune::{ElementInfo, Key, Mods, Runtime};

use crate::app::SIZE;
use crate::i18n::Lang;
use crate::scenes::SCENES;
use crate::state::{Screen, State};
use crate::testing::{chat_state, el, press, rt_sized, text_of};
use crate::theme::size::{self, MIN_WINDOW};

/// The scene `name` in `lang`, in a window of `size`.
pub(crate) fn scene(name: &str, lang: Lang, size: (f32, f32), dark: bool) -> Runtime<State> {
    let (_, apply) = SCENES
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no scene «{name}»"));
    let mut s = State {
        lang,
        ..chat_state(Default::default())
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

/// Each key (or key prefix: `msg` matches `msg-<id>`) appears, and at least one of them is entirely
/// inside the window; none of `absent` appears.
fn board(rt: &Runtime<State>, size: (f32, f32), keys: &[&str], absent: &[&str]) {
    let all = rt.elements();
    for k in keys {
        let found: Vec<_> = all.iter().filter(|e| matches(e, k)).collect();
        assert!(!found.is_empty(), "no «{k}»");
        assert!(
            found.iter().any(|e| inside(e.rect, size)),
            "«{k}» outside the window: {:?}",
            found.iter().map(|e| e.rect).collect::<Vec<_>>()
        );
    }
    for k in absent {
        assert!(
            !all.iter().any(|e| matches(e, k)),
            "«{k}» should not be there"
        );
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
            "nav-questions",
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

/// The menu of an issue row, open: its three entries and the one that shows who cites it, inside
/// the window.
#[test]
fn board_projeto_issue_menu() {
    for dark in [false, true] {
        let rt = scene("projeto-issue-menu", Lang::Pt, SIZE, dark);
        let keys = [
            "issue-menu",
            "issue-menu-cite",
            "issue-menu-open",
            "issue-menu-copy",
            "issue-menu-cites",
        ];
        board(&rt, SIZE, &keys, &[]);
    }
}

/// Board `projeto/cabecalho` A and the rename and delete boards: each menu, the field with its
/// note and the dialog, inside the window, at both sizes.
#[test]
fn board_projeto_head_menus_rename_and_delete() {
    let cases: [(&str, &[&str]); 10] = [
        (
            "cor-outra",
            &[
                "colors",
                "colors-area",
                "colors-hue",
                "colors-hex",
                "colors-apply",
                "colors-preview-dark",
                "colors-preview-light",
                "colors-hint",
            ],
        ),
        (
            "projeto-por-data",
            &["page-order", "page-order-kind", "page-order-date"],
        ),
        (
            "projeto-menu",
            &[
                "page-menu",
                "page-menu-rename",
                "page-menu-color",
                "page-menu-link",
                "page-menu-delete",
                "page-menu-created",
            ],
        ),
        (
            "projeto-repo-menu",
            &[
                "repo-menu",
                "repo-menu-open",
                "repo-menu-copy",
                "repo-menu-unlink",
                "repo-menu-foot",
            ],
        ),
        (
            "projeto-repo-lista",
            &["repo-list", "repo-list-0", "repo-list-1"],
        ),
        (
            "projeto-concluida",
            &["task-strip", "task-strip-what", "task-strip-undo"],
        ),
        ("projeto-responder", &["ask", "option", "answer-text"]),
        ("projeto-vencida", &["page-repos-all"]),
        (
            "projeto-renomear",
            &["page-rename-field", "page-rename-note", "page-rename-keys"],
        ),
        (
            "projeto-excluir",
            &[
                "delete-dialog-title",
                "delete-dialog-body",
                "delete-dialog-cancel",
                "delete-dialog-confirm",
            ],
        ),
    ];
    for (name, keys) in cases {
        for size in [SIZE, MIN_WINDOW] {
            for dark in [false, true] {
                let rt = scene(name, Lang::Pt, size, dark);
                board(&rt, size, keys, &[]);
            }
        }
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

/// Another window holds the notes (`<notes file>.lock`): the error screen with one sentence and «Fechar».
#[test]
fn board_03_the_notes_already_open_in_another_window() {
    for dark in [false, true] {
        let rt = scene("ja-aberto", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["fatal-title", "fatal-body", "fatal-close"],
            &[
                "fatal-tag",
                "fatal-path",
                "fatal-detail",
                "fatal-retry",
                "fatal-folder",
                "fatal-copy",
                "sidebar",
                "composer",
            ],
        );
    }
}

/// Scenes checked here only by the clipping walk (`walk`): states whose boards were compared when
/// they were built, and that their screen's own tests (or the walk) pin. A new scene gets a board test here or joins
/// this list with that reason.
const WALK_ONLY: &[&str] = &[
    "largura-minima",
    "largura-maxima",
    "campo-lista",
    "campo-issues",
    "campo-criar",
    "campo-marcacoes",
    "organizando",
    "campo-soltar",
    "imagem-enviada",
    "projeto-imagens",
    "pergunta-texto",
    "desfeita",
    "nao-desfeita",
    "apagar",
    "descartada",
    "github-lendo",
    "github-lido",
    "github-falhou",
    "sem-modelo",
    "deslogado",
    "sem-resposta",
    "sem-programa",
    "vencida",
    "campo-github-fora",
    "barra-aberta-renomeados",
    "campo-renomeados",
    "fechando",
    "projeto-a-mao",
    "projeto-estreita",
    "projeto-estados",
    "projeto-cancelando",
    "modelo-menu",
    "ajustes-modelo-longa",
    "modelo-menu-organizando",
    "modelo-sem-programa",
    "rodape-sem-rede",
    "rodape-gh-quebrado",
    "desfeita-depois-de-mover",
    "item-movida",
    "item-copia-movida",
    "item-movimento-desfeito",
    "item-historico-ano-que-vem",
];

/// Every scene is asked for by a board test in this file (by its quoted name), or is named in
/// `WALK_ONLY`; a name in `WALK_ONLY` that is no scene, or that a board test already asks for, is an
/// error too.
#[test]
fn every_scene_has_a_board_test_or_is_in_extras() {
    let source = include_str!("boards_test.rs");
    let list_at = source.find("const WALK_ONLY").expect("the list");
    let (tests, _) = source.split_at(list_at);
    let rest = &source[list_at..];
    let after = &rest[rest.find("];").expect("end of the list")..];
    let asked = |n: &str| {
        let q = format!("\"{n}\"");
        tests.contains(&q) || after.contains(&q)
    };
    let mut bad = Vec::new();
    for (name, _) in SCENES {
        match (asked(name), WALK_ONLY.contains(name)) {
            (false, false) => bad.push(format!("{name}: no board test and not in WALK_ONLY")),
            (true, true) => bad.push(format!("{name}: has a board test, leave WALK_ONLY")),
            _ => {}
        }
    }
    for name in WALK_ONLY {
        if !SCENES.iter().any(|(n, _)| n == name) {
            bad.push(format!("{name}: in WALK_ONLY but no such scene"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Board `chat/13`: the scroll bar over the whole history, at rest, under the pointer, dragged,
/// absent when the history fits, and without marks in the narrow window.
#[test]
fn board_13_the_scroll_bar_over_the_whole_history() {
    for dark in [false, true] {
        let rt = scene("barra-datas", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["history-bar", "history-thumb", "stream"],
            &["history-marks", "history-bubble"],
        );
        let rt = scene("barra-datas-marcas", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &[
                "history-bar",
                "history-thumb",
                "history-marks",
                "history-mark",
            ],
            &["history-bubble"],
        );
        let rt = scene("barra-datas-arrastando", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["history-bar", "history-marks", "history-bubble"],
            &[],
        );
        assert_eq!(text_of(&rt, "history-day"), "8 de janeiro de 2027");
        assert_eq!(text_of(&rt, "history-count"), "144 notas neste dia");
        let rt = scene("barra-datas-cabe", Lang::Pt, SIZE, dark);
        board(&rt, SIZE, &["stream"], &["history-bar"]);
    }
    let rt = scene("barra-datas-arrastando", Lang::En, SIZE, true);
    assert_eq!(text_of(&rt, "history-day"), "January 8, 2027");
    assert_eq!(text_of(&rt, "history-count"), "144 notes on this day");
    // No margin beside the column: no marks; the bubble still shows.
    let rt = scene("barra-datas-arrastando", Lang::Pt, MIN_WINDOW, true);
    board(
        &rt,
        MIN_WINDOW,
        &["history-bar", "history-bubble"],
        &["history-marks"],
    );
}

/// The plain bar of the long pages and lists (`parts::scroll_bar`): a thin thumb over the
/// page's right edge while it overflows.
#[test]
fn the_long_pages_show_a_thin_scroll_bar_at_their_right_edge() {
    for name in ["projeto", "ajustes-modelo"] {
        let rt = scene(name, Lang::Pt, MIN_WINDOW, true);
        let page = el(&rt, "page").rect;
        let thumb = rt.presented("thumb").expect("the thumb").0;
        assert_eq!(thumb[2], size::BAR_THUMB, "{name}: thin at rest");
        assert!(
            page[0] + page[2] - (thumb[0] + thumb[2]) <= 4.0,
            "{name}: at the right edge {thumb:?} {page:?}"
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
            "host-details",
        ];
        board(&rt, SIZE, &[SIDEBAR, &offline, COMPOSER].concat(), &[]);
    }
}

#[test]
fn board_12_the_image_viewer() {
    let bar = [
        "viewer-dialog",
        "viewer-bar",
        "viewer-close",
        "viewer-image",
    ];
    for dark in [false, true] {
        for size in [SIZE, MIN_WINDOW] {
            let rt = scene("imagem-aberta", Lang::Pt, size, dark);
            board(
                &rt,
                size,
                &bar,
                &["viewer-prev", "viewer-next", "viewer-count", "viewer-error"],
            );
            let rt = scene("imagem-aberta-varias", Lang::En, size, dark);
            board(
                &rt,
                size,
                &[&bar[..], &["viewer-prev", "viewer-next", "viewer-count"]].concat(),
                &["viewer-error"],
            );
            assert_eq!(text_of(&rt, "viewer-count"), "2 of 3");
        }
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
        // The time column stays at 48, and the "more" under the time, without reaching the text.
        let newest = rt
            .elements()
            .into_iter()
            .filter(|e| matches(e, "msg"))
            .max_by(|a, b| a.rect[1].total_cmp(&b.rect[1]))
            .and_then(|e| e.key)
            .expect("one message");
        let id = &newest["msg-".len()..];
        let time = el(&rt, &format!("time-{id}")).rect;
        let more = el(&rt, &format!("more-{id}")).rect;
        let text = el(&rt, &format!("text-{id}")).rect;
        assert_eq!(time[2], crate::theme::size::TIME);
        assert!(
            more[1] >= time[1] + time[3] - 0.5,
            "{more:?} under {time:?}"
        );
        assert!(more[0] + more[2] <= text[0], "{more:?} before {text:?}");
        assert!(inside(more, MIN_WINDOW));
    }
}

/// `projeto/01`, third screen (without the GitHub section), the hand-made project and "Notas sem
/// projeto": the header, the empty state and the compose field on the page.
#[test]
fn projeto_01_the_empty_pages() {
    const PAGE: &[&str] = &["page", "page-head", "page-name", "page-empty"];
    for dark in [false, true] {
        let rt = scene("projeto-vazio", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &[
                PAGE,
                &[
                    "page-icon-book",
                    "page-actions",
                    "page-repo-0",
                    "page-refresh",
                ],
                COMPOSER,
                SIDEBAR,
            ]
            .concat(),
            &["page-icon-folder", "page-error", "msg", "stream"],
        );
        let rt = scene("projeto-a-mao-vazio", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &[
                PAGE,
                &["page-icon-folder", "page-actions", "page-link-repo"],
                COMPOSER,
                SIDEBAR,
            ]
            .concat(),
            &[
                "page-icon-book",
                "page-repo-0",
                "page-error",
                "page-refresh",
            ],
        );
        let rt = scene("sem-projeto", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            // «Notas sem projeto» keeps the inbox icon, which is not a button.
            &[PAGE, &["page-icon-inbox"], COMPOSER, SIDEBAR].concat(),
            &[
                "page-repos",
                "page-actions",
                "page-error",
                "page-icon-button",
            ],
        );
        let rt = scene("projeto-vazio", Lang::Pt, MIN_WINDOW, dark);
        board(
            &rt,
            MIN_WINDOW,
            &[PAGE, &["topbar", "drawer-open"], COMPOSER].concat(),
            &["sidebar"],
        );
    }
}

/// A project just opened (`projeto-carregando`): its head at once and skeleton rows where the
/// rows go, until the worker's read lands; no row, count or empty state that looks read.
#[test]
fn projeto_while_its_page_is_read() {
    for size in [SIZE, MIN_WINDOW] {
        for dark in [false, true] {
            let rt = scene("projeto-carregando", Lang::Pt, size, dark);
            board(
                &rt,
                size,
                &[
                    "page-head",
                    "page-name",
                    "page-skeleton-0",
                    "page-skeleton-1",
                    "page-skeleton-2",
                ],
                &["page-rows", "page-empty", "page-error", "page-items"],
            );
        }
    }
}

/// Settings while the database has not answered (`ajustes-carregando`) and while the programs are
/// being looked for (`ajustes-procurando`): nothing empty that looks saved, no toggle without a
/// choice, and no compose field.
#[test]
fn ajustes_the_loading_states() {
    const NEVER: &[&str] = &["settings-model-seg", "look-again", "guidance-status"];
    for size in [SIZE, MIN_WINDOW] {
        for dark in [false, true] {
            let mut rt = scene("ajustes-carregando", Lang::Pt, size, dark);
            board(
                &rt,
                size,
                &["settings-title", "programs-looking"],
                &[NEVER, COMPOSER, &["programs-saved"]].concat(),
            );
            rt.update(|s, _| s.settings.section = crate::screens::settings::Section::Guidance);
            rt.frame(0.016);
            board(
                &rt,
                size,
                &["guidance-loading", "guidance-box"],
                &[NEVER, COMPOSER, &["guidance-field", "guidance-save"]].concat(),
            );
            let rt = scene("ajustes-procurando", Lang::Pt, size, dark);
            board(
                &rt,
                size,
                &["settings-title", "programs-saved", "programs-looking"],
                &[NEVER, COMPOSER].concat(),
            );
            assert_eq!(text_of(&rt, "programs-saved"), "Claude Code · Sonnet");
        }
    }
}

/// Board `ajustes/01-02`: each section and state in its scene, with the list (1280) or the tabs
/// (720), and no compose field.
#[test]
fn ajustes_01_the_sections_on_the_side() {
    let scenes: &[(&str, &[&str])] = &[
        (
            "ajustes-modelo",
            &[
                "programs-head",
                "program-claude-mark",
                "look-again",
                "settings-model-label",
                "model-seg-sonnet",
                "settings-model-applies",
            ],
        ),
        (
            "ajustes-orientacoes",
            &[
                "guidance-box",
                "guidance-status",
                "guidance-save",
                "guidance-restore",
            ],
        ),
        (
            "ajustes-github",
            &[
                "github-through",
                "github-read",
                "repo-0-name",
                "repo-3-meta",
            ],
        ),
        (
            "ajustes-dados",
            &["data-file-path", "data-size-value", "data-folder"],
        ),
        (
            "ajustes-aparencia",
            &[
                "settings-opening-label",
                "settings-opening-seg",
                "opening-seg-beside",
                "opening-seg-page",
                "settings-opening-applies",
            ],
        ),
        ("ajustes-nenhum-programa", &["programs-none-tag"]),
        (
            "ajustes-deslogado",
            &["model-health", "login-program", "login-inside-copy"],
        ),
        ("ajustes-orientacoes-guardado", &["guidance-status"]),
        ("ajustes-orientacoes-falhou", &["guidance-not-saved"]),
        ("ajustes-sem-gh", &["github-state-tag", "github-look-again"]),
        ("ajustes-sem-conta", &["github-state-tag", "gh-login-copy"]),
    ];
    for (name, keys) in scenes {
        for size in [SIZE, MIN_WINDOW] {
            for dark in [false, true] {
                let rt = scene(name, Lang::Pt, size, dark);
                let layout: &[&str] = if size == SIZE {
                    &["settings-sections", "settings-keys", "settings-body-title"]
                } else {
                    &["settings-tabs"]
                };
                board(
                    &rt,
                    size,
                    &[&["settings-title"][..], layout].concat(),
                    COMPOSER,
                );
                // The pieces exist; the first of each one in view (the rest may need a scroll).
                board(&rt, (size.0, f32::MAX), keys, &[]);
            }
        }
    }
}

#[test]
fn board_06_the_window_in_english() {
    for (size, dark) in [
        (SIZE, false),
        (MIN_WINDOW, false),
        (SIZE, true),
        (MIN_WINDOW, true),
    ] {
        let rt = scene("padrao", Lang::En, size, dark);
        let keys: &[&str] = if size == SIZE {
            &["nav-inbox", "msg", "dismiss", "answer-text", "send"]
        } else {
            &["drawer-open", "msg", "send"]
        };
        board(&rt, size, keys, &[]);
        assert_eq!(text_of(&rt, "send"), "Send");
        assert_eq!(text_of(&rt, "attach"), "Attach");
        let texts: Vec<_> = rt.elements().into_iter().filter_map(|e| e.text).collect();
        assert!(texts.iter().any(|t| t == "14:03"), "the time with a colon");
        if size == SIZE {
            assert_eq!(text_of(&rt, "nav-inbox-label"), "Notes without a project");
            for (k, want) in [
                ("nav-questions", "1 question waiting"),
                ("dismiss", "Dismiss"),
            ] {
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
            &["compact", "open", "superseded", "show-more", "undo"],
            &[],
        );
        // The "Ctrl Z" of the Desfazer button: the button's key, `undo-<id>-cap`.
        assert!(
            rt.elements().iter().any(|e| e
                .key
                .as_deref()
                .is_some_and(|k| k.starts_with("undo-") && k.ends_with("-cap"))
                && inside(e.rect, SIZE)),
            "no Ctrl Z on Desfazer"
        );
        // The long text that is cut, with "Mostrar tudo", sits above, scrolling the stream.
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
            assert!(el(&rt, "nav-chat").focused, "focus already inside, on Chat");
            if name == "barra-aberta-faixa" {
                assert!(el(&rt, "banner").inert, "the banner stays behind");
            }
        }
    }
}

#[test]
fn projeto_04_a_group_closed_to_its_head() {
    for dark in [false, true] {
        for size in [SIZE, MIN_WINDOW] {
            let rt = scene("projeto-grupo-fechado", Lang::Pt, size, dark);
            board(
                &rt,
                size,
                &[
                    "section-decision-head",
                    "section-decision-head-toggle",
                    "section-decision-head-toggle-chevron",
                    "section-decision-head-count",
                    "section-decision-replaced",
                    "section-task-head",
                ],
                &["section-decision-more"],
            );
            let toggle = el(&rt, "section-decision-head-toggle");
            assert_eq!(toggle.expanded, Some(false));
            assert_eq!(el(&rt, "section-task-head-toggle").expanded, Some(true));
            let head = el(&rt, "section-decision-head").rect;
            let tasks = el(&rt, "section-task-head").rect;
            assert!(
                tasks[1] - (head[1] + head[3]) < 40.0,
                "the tasks right under it"
            );
        }
    }
}

#[test]
fn ajustes_02_look_again_turns_its_own_icon() {
    for dark in [false, true] {
        let rt = scene("ajustes-procurando-de-novo", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["look-again", "look-again-ring", "program-claude"],
            &["look-again-icon"],
        );
        let button = el(&rt, "look-again");
        assert!(button.busy, "busy for the screen reader");
        assert_eq!(button.rect[2], crate::theme::size::CONTROL_SM);
    }
}

#[test]
fn board_12_the_wide_window_with_the_sidebar_hidden() {
    for dark in [false, true] {
        let rt = scene("barra-recolhida", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &[
                &["topbar", "sidebar-show", "find-control-top", "msg"],
                COMPOSER,
            ]
            .concat(),
            &["brand", "nav-chat", "drawer-open", "drawer-scrim"],
        );
        assert_eq!(el(&rt, "topbar").rect, [0.0, 0.0, SIZE.0, 48.0]);
    }
}

#[test]
fn the_content_column_dragged_wider_with_both_edges_showing() {
    use crate::screens::width::{LEFT, RIGHT};
    for dark in [false, true] {
        let rt = scene("largura-arrastando", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &[
                &[LEFT, RIGHT, "width-left-line", "width-right-line", "msg"],
                COMPOSER,
                SIDEBAR,
            ]
            .concat(),
            &[],
        );
        let c = el(&rt, "composer").rect;
        assert_eq!(c[2], 832.0);
        assert_eq!(el(&rt, LEFT).rect[0] + el(&rt, LEFT).rect[2], c[0]);
        assert_eq!(el(&rt, RIGHT).rect[0], c[0] + c[2]);
        for line in ["width-left-line", "width-right-line"] {
            assert_eq!(el(&rt, line).opacity, 1.0, "{line} shows while dragging");
        }
    }
}

#[test]
fn board_12_the_hidden_sidebar_keeps_the_item_panel_beside_the_page() {
    for dark in [false, true] {
        let rt = scene("barra-recolhida-item", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            // The page scrolls to the open item: its head's count line, not the repositories.
            &["topbar", "sidebar-show", "page-items", "item-panel"],
            &["brand", "nav-chat", "drawer-open", "item-scrim"],
        );
        assert_eq!(el(&rt, "item-panel").role, "complementary");
    }
}

#[test]
fn busca_01_the_search_over_the_project_page() {
    let common = [
        "palette-scrim",
        "palette",
        "palette-filter",
        "palette-field",
        "palette-foot",
        "palette-hints",
    ];
    for dark in [false, true] {
        for (name, size, lang, keys) in [
            (
                "busca",
                SIZE,
                Lang::Pt,
                &[
                    "palette-list",
                    "palette-sec",
                    "palette-row",
                    "palette-count",
                    "find-control",
                ][..],
            ),
            (
                "busca-vazia",
                SIZE,
                Lang::Pt,
                &["palette-list", "palette-sec", "palette-row"],
            ),
            (
                "busca-estreita",
                MIN_WINDOW,
                Lang::Pt,
                &["palette-list", "palette-row", "find-control-top"],
            ),
            (
                "busca-estreita",
                MIN_WINDOW,
                Lang::En,
                &["palette-list", "palette-row"],
            ),
            (
                "busca-nada",
                SIZE,
                Lang::Pt,
                &["palette-nothing-title", "palette-nothing-help"],
            ),
            (
                "busca-muitos",
                SIZE,
                Lang::Pt,
                &["palette-list", "palette-count"],
            ),
            (
                "busca-pessoa",
                SIZE,
                Lang::Pt,
                &["palette-chip", "palette-list", "palette-count"],
            ),
            (
                "busca-nao-valem",
                SIZE,
                Lang::Pt,
                &["palette-list", "palette-row"],
            ),
        ] {
            let rt = scene(name, lang, size, dark);
            let keys: Vec<&str> = common.iter().chain(keys).copied().collect();
            board(&rt, size, &keys, &[]);
            assert!(
                el(&rt, "composer").inert,
                "{name}: the screen behind receives nothing"
            );
        }
    }
}

/// The texts that may end in "…" (or stay at just three lines): the project names (in the sidebar
/// and in the title of the issues in the `#` list), the text of a long message, the options of the
/// `#` and `@` list, and the deadline and the person at the end of a project page row (up to 40 %
/// of the width). No other (the name of a refused image breaks the line).
fn may_truncate(all: &[ElementInfo], e: &ElementInfo) -> bool {
    let key = e.key.as_deref().unwrap_or("");
    let parent = e.parent.and_then(|p| all[p].key.as_deref()).unwrap_or("");
    (key.starts_with("project-") && key.ends_with("-label"))
        || (key.starts_with("popup-") && key.ends_with("-place"))
        || key.starts_with("text-")
        || (key.starts_with("row-") && key.ends_with("-meta") && e.truncate)
        // In a list option, only the name (the child that cuts with an ellipsis); the number and
        // the ↵ do not.
        || (parent.starts_with("opt-") && e.truncate)
        // In the search, the name or the text of a row, the projects of an item, the filter's
        // person and the title of a section with its name.
        || (parent.starts_with("palette-") && e.truncate)
        || key.starts_with("palette-row-") && e.truncate
        || key.starts_with("palette-sec-")
        // In the repository list of «Novo projeto», the `dono/nome` (`.pick .opt .label`).
        || (key.starts_with("np-row-") && key.ends_with("-name") && e.truncate)
        // The note of where the item came from, held to three lines with «Mostrar tudo».
        || key == "item-origin-text"
        // The name of a project in the «Mover» list, next to «está aqui».
        || (parent.starts_with("picker-opt-") && e.truncate)
        // A `gh` login, up to 39 characters, in the control for the account: whole in the hint.
        || (parent.starts_with("np-account-") && e.truncate)
        // In a block of what failed, the names on one line, with ellipses.
        || (key.starts_with("np-fail-") && key.ends_with("-names") && e.truncate)
}

/// The cut text of `rt`: with ellipses, wider or taller than its own box, outside the one that
/// contains it (where the container does not scroll), hidden on the sides or outside the window.
/// Outside `may_truncate`, only a line break is accepted.
fn cut(rt: &Runtime<State>, size: (f32, f32)) -> Vec<String> {
    let all = rt.elements();
    let mut bad = Vec::new();
    for e in all
        .iter()
        .filter(|e| e.text.is_some() && !e.exiting && !in_hidden(&all, e))
    {
        let shown = format!(
            "{} «{}»",
            e.key.as_deref().unwrap_or("?"),
            e.text.clone().unwrap_or_default()
        );
        let Some([w, h]) = e.text_size else { continue };
        let [x, y, rw, rh] = e.rect;
        let [vx, _, vw, vh] = e.visible;
        if may_truncate(&all, e) {
            continue;
        }
        if e.text_cut {
            bad.push(format!("cortado: {shown}"));
        }
        if !e.wrap && w > rw + 0.5 {
            bad.push(format!("mais largo que a caixa ({w} > {rw}): {shown}"));
        }
        if h > rh + 0.5 {
            bad.push(format!("mais alto que a caixa ({h} > {rh}): {shown}"));
        }
        if let Some(p) = e.parent.map(|p| &all[p]) {
            let [px, py, pw, ph] = p.rect;
            let [sx, sy] = p.scroll_axes;
            if !sx && (x < px - 0.5 || x + rw > px + pw + 0.5) {
                bad.push(format!("outside its container, on the sides: {shown}"));
            }
            if !sy && (y < py - 0.5 || y + rh > py + ph + 0.5) {
                bad.push(format!("outside its container, above or below: {shown}"));
            }
        }
        if vh > 0.0 && (vx > x + 0.5 || vx + vw < x + rw - 0.5) {
            bad.push(format!("escondido dos lados: {shown}"));
        }
        if vh > 0.0 && (x < -0.5 || x + rw > size.0 + 0.5) {
            bad.push(format!("fora da janela: {shown}"));
        }
    }
    bad
}

/// Inside a subtree kept mounted with `.hidden(true)` (the page an item as a page covers): Rune
/// lays it out at 0×0 with no flex info.
fn in_hidden(all: &[rune::ElementInfo], e: &rune::ElementInfo) -> bool {
    let mut at = Some(e);
    while let Some(n) = at {
        if n.layout.is_none() && n.rect[2] == 0.0 && n.rect[3] == 0.0 && n.text.is_none() {
            return true;
        }
        at = n.parent.map(|p| &all[p]);
    }
    false
}

/// The widest window the walk checks: the item page is capped (`PAGE_MAX`) and centered there.
const WIDE: (f32, f32) = (2000.0, 900.0);

/// A quarter of the scenes (`part` from 0 to 3, so they run in parallel), each one in both
/// languages, at 720×480, at 1280 and at 2000×900; the ones with the GitHub line also with the sidebar open on
/// top of the chat at 720 (on the narrow window, that is what shows this line). One app per scene:
/// the language and the size change in it.
fn walk(part: usize) {
    use crate::health::HostHealth;
    let mut bad = Vec::new();
    for ((name, apply), dark) in SCENES
        .iter()
        .skip(part)
        .step_by(4)
        .flat_map(|scene| [(scene, false), (scene, true)])
    {
        let mut s = chat_state(Default::default());
        apply(&mut s);
        let host = s.screen.live() && !matches!(s.chat.shell.host, HostHealth::NotYet);
        let mut rt = rt_sized(s, MIN_WINDOW, dark);
        for lang in [Lang::Pt, Lang::En] {
            for (size, drawer) in [
                (MIN_WINDOW, false),
                (SIZE, false),
                (WIDE, false),
                (MIN_WINDOW, true),
            ] {
                if drawer && !host {
                    continue;
                }
                rt.update(move |s, _| {
                    s.lang = lang;
                    if s.screen.live() {
                        s.chat.shell.drawer = drawer;
                    }
                });
                rt.set_viewport(size, 1.0);
                rt.frame(0.016);
                let at = format!(
                    "{name} {lang:?} {size:?}{}{}",
                    if drawer { " aberta" } else { "" },
                    if dark { " escuro" } else { "" }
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

/// The states that no scene shows, each one over a scene: what it changes and the keys (or
/// prefixes) that must appear, so the walk proves it went through them.
type Extra = (
    &'static str,
    &'static str,
    fn(&mut State),
    &'static [&'static str],
);

fn chat_mut(s: &mut State) -> &mut crate::state::Chat {
    match &s.screen {
        Screen::Fatal(e) => panic!("error screen: {e:?}"),
        _ => &mut s.chat,
    }
}

/// The project page that the scene opened.
fn page_mut(s: &mut State) -> &mut crate::screens::project::ProjectScreen {
    match &mut s.screen {
        Screen::Project(p) => p,
        _ => panic!("the scene opens a project page"),
    }
}

/// The project page with no GitHub read yet: no list and no «lidos há».
fn never_read(s: &mut State) {
    let page = page_mut(s).page.as_mut().expect("page read");
    page.host_items.clear();
    page.recently_closed.clear();
    page.stale.clear();
    for (_, read) in &mut page.repos {
        *read = None;
    }
}

const EXTRAS: &[Extra] = &[
    // The content column at its narrowest and at its widest (what fits) on the pages; the chat's
    // are the scenes `largura-minima` and `largura-maxima`.
    (
        "largura-minima-projeto",
        "projeto-issues",
        |s| chat_mut(s).shell.content_width = Some(crate::theme::size::CONTENT_MIN),
        &["width-left", "page-col"],
    ),
    (
        "largura-maxima-projeto",
        "projeto-issues",
        |s| chat_mut(s).shell.content_width = Some(4000.0),
        &["width-right", "page-col"],
    ),
    (
        "largura-minima-item",
        "item-pagina",
        |s| chat_mut(s).shell.content_width = Some(crate::theme::size::CONTENT_MIN),
        // Under the item as a page the field takes the page's edges: no handles.
        &["item-bar", "composer"],
    ),
    (
        "largura-maxima-item",
        "item-pagina",
        |s| chat_mut(s).shell.content_width = Some(4000.0),
        &["item-bar", "composer"],
    ),
    // `projeto/02`, «Nunca lidos».
    (
        "projeto-nunca-lido",
        "projeto",
        |s| {
            never_read(s);
            s.chat.shell.host = crate::health::HostHealth::NotYet;
        },
        &["host-body", "host-read"],
    ),
    // «Lendo pela primeira vez: a seção guarda o lugar».
    (
        "projeto-lendo-primeira",
        "projeto",
        |s| {
            never_read(s);
            s.chat.shell.host = crate::health::HostHealth::Reading;
            s.chat.shell.host_asked = true;
        },
        &["host-body", "host-read-spin"],
    ),
    // «Lendo de novo: a lista lida antes continua na tela».
    (
        "projeto-lendo-de-novo",
        "projeto-issues",
        |s| {
            s.chat.shell.host = crate::health::HostHealth::Reading;
            s.chat.shell.host_asked = true;
        },
        &["host-read-spin", "issue"],
    ),
    // «O gh está sem conta: a lista fica, e diz o que fazer» (in settings).
    (
        "projeto-sem-conta",
        "projeto-issues",
        |s| {
            let last = s.chat.shell.wall - chrono::Duration::hours(20);
            s.chat.shell.host =
                crate::sample::failed_read(ibid_core::ports::HostError::Unavailable, Some(last));
        },
        &["host-settings", "issue"],
    ),
    // Several notes marked with the project that were not structured.
    (
        "projeto-varias-sem-organizar",
        "projeto",
        |s| {
            let page = page_mut(s).page.as_mut().expect("page read");
            let one = page.unorganized[0].clone();
            page.unorganized.extend([one.clone(), one]);
        },
        &["unorganized-says", "unorganized-see"],
    ),
    // «Nome e repositórios longos: o nome quebra em até duas linhas».
    (
        "projeto-nome-longo",
        "projeto",
        |s| {
            let name =
                "notas-fiscais-importador-legado-cooperativa-sul-filial-pelotas-e-rio-grande";
            let p = page_mut(s);
            p.name = name.into();
            if let Some(page) = &mut p.page {
                page.project.name = name.into();
            }
        },
        &["page-name"],
    ),
    // An issue chosen by keyboard: its keys in the field.
    (
        "projeto-issue-escolhida",
        "projeto-issues",
        |s| {
            let p = page_mut(s);
            let at: ibid_core::host::ItemRef = format!("{}#41", crate::sample::REPO)
                .parse()
                .expect("issue");
            p.host_open = Some(at.clone());
            p.selected = Some(crate::screens::project::RowKey::Host(at));
            s.chat.composer.field.focused = false;
        },
        &["page-hint"],
    ),
    // The images in the field with nothing refused: the hint "2 imagens · 1,4 MB" in place of the
    // keys.
    (
        "campo-imagens-sem-recusa",
        "campo-imagens",
        |s| {
            let c = chat_mut(s);
            c.composer.refused = None;
            assert!(!c.composer.attached.is_empty(), "the scene has images");
        },
        &["attach-hint"],
    ),
    (
        "apagar-falhou",
        "padrao",
        |s| {
            use crate::worker::{Job, JobError};
            let c = chat_mut(s);
            let id = c.stream.cards.last().expect("card").message.id;
            let full = ibid_core::ports::StoreError::Backend("disco cheio na migração".into());
            c.stream.purge = Some(crate::state::PurgeDialog {
                id,
                preview: None,
                error: Some((Job::Purge(id), JobError::Store(full))),
            });
        },
        &["purge-error", "purge-error-why"],
    ),
    (
        "previa-falhou",
        "padrao",
        |s| {
            use crate::worker::{Job, JobError};
            let c = chat_mut(s);
            let id = c.stream.cards.last().expect("card").message.id;
            let full = ibid_core::ports::StoreError::Backend("disco cheio".into());
            c.stream.purge = Some(crate::state::PurgeDialog {
                id,
                preview: None,
                error: Some((Job::Preview(id), JobError::Store(full))),
            });
        },
        &["purge-error-row", "purge-error-why"],
    ),
    (
        "envio-falhou",
        "padrao",
        |s| chat_mut(s).composer.send_error = Some(crate::state::SendError::Note),
        &["send-error"],
    ),
    (
        "resposta-nao-guardada",
        "pergunta",
        |s| {
            use crate::worker::{Job, JobError};
            let c = chat_mut(s);
            for card in c.stream.cards.clone() {
                let q = card
                    .question
                    .as_ref()
                    .map(|q| q.id)
                    .unwrap_or(ibid_core::ids::QuestionId(card.message.id.0));
                let full = ibid_core::ports::StoreError::Backend("disco cheio".into());
                c.stream.card_errors.insert(
                    card.message.id,
                    (Job::Answer(q, "ação".into()), JobError::Store(full)),
                );
            }
        },
        &["ask-error", "card-error", "card-retry"],
    ),
    (
        "desfazer-falhou",
        "padrao",
        |s| {
            use crate::worker::{Job, JobError};
            let c = chat_mut(s);
            for card in c.stream.cards.clone() {
                let id = card.message.id;
                let nothing = ibid_core::usecases::UndoError::NothingToUndo;
                c.stream
                    .card_errors
                    .insert(id, (Job::Undo(id), JobError::Undo(nothing)));
            }
        },
        &["blocked", "blocked-why"],
    ),
    (
        "tentado",
        "sem-rede",
        |s| {
            let c = chat_mut(s);
            c.shell.retried_at = Some(c.shell.wall);
        },
        &["banner-retried"],
    ),
    (
        "tres-renomeados",
        "padrao",
        |s| {
            let c = chat_mut(s);
            let (host, linked) = crate::sample::renamed(3);
            c.shell.host = host;
            c.composer.source.linked.extend(linked);
        },
        &["host-status", "host-details"],
    ),
    (
        "pasta-nao-abre",
        "banco-nao-abre",
        |s| s.folder_failed = true,
        &["fatal-folder-error"],
    ),
    (
        "menu",
        "padrao",
        |s| {
            let c = chat_mut(s);
            c.stream.menu = Some(c.stream.cards.last().expect("card").message.id);
        },
        &["menu-purge"],
    ),
];

/// The states of `EXTRAS` and the "Ir para a última" button (the stream scrolled up) go through the
/// same `cut`, in both languages, at 720×480 and at 1280; the ones of the GitHub line also on the
/// open sidebar. The images hint is already in the scene `campo-imagens`: the scene is checked here
/// too.
#[test]
fn no_label_is_cut_in_the_states_no_scene_shows() {
    let mut bad = Vec::new();
    for (name, base, change, keys) in EXTRAS {
        let (_, apply) = SCENES.iter().find(|(n, _)| n == base).expect("scene");
        let mut s = chat_state(Default::default());
        apply(&mut s);
        change(&mut s);
        let mut rt = rt_sized(s, MIN_WINDOW, false);
        let host = keys.contains(&"host-details");
        for lang in [Lang::Pt, Lang::En] {
            for (size, drawer) in [
                (MIN_WINDOW, false),
                (SIZE, false),
                (WIDE, false),
                (MIN_WINDOW, true),
            ] {
                if drawer && !host {
                    continue;
                }
                rt.update(move |s, _| {
                    s.lang = lang;
                    if s.screen.live() {
                        s.chat.shell.drawer = drawer;
                    }
                });
                rt.set_viewport(size, 1.0);
                rt.frame(0.016);
                let at = format!(
                    "{name} {lang:?} {size:?}{}",
                    if drawer { " aberta" } else { "" }
                );
                // On the narrow, closed window, the GitHub line is not on show.
                if !(host && size == MIN_WINDOW && !drawer) {
                    let all = rt.elements();
                    for k in *keys {
                        assert!(all.iter().any(|e| matches(e, k)), "{at}: no «{k}»");
                    }
                }
                bad.extend(cut(&rt, size).into_iter().map(|b| format!("{at}: {b}")));
            }
        }
    }
    // Scrolled up: "Ir para a última".
    let notes = crate::sample::Notes::new();
    for i in 0..60 {
        notes.note(&format!("nota {i}: migração da ação"), None);
    }
    let mut rt = rt_sized(chat_state(notes.chat()), MIN_WINDOW, false);
    for lang in [Lang::Pt, Lang::En] {
        for size in [MIN_WINDOW, SIZE] {
            rt.update(move |s, tx| {
                s.lang = lang;
                tx.scroll_to_instant("stream", 0.0, 400.0);
            });
            rt.set_viewport(size, 1.0);
            rt.frame(0.016);
            rt.frame(0.016);
            assert!(rt.find("jump").is_some(), "{lang:?} {size:?}: no «jump»");
            bad.extend(
                cut(&rt, size)
                    .into_iter()
                    .map(|b| format!("jump {lang:?} {size:?}: {b}")),
            );
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// From the field with text, Tab goes through, in this order, attach, send, the sidebar rows (chat,
/// "Notas sem projeto", the projects), the GitHub line (try and the sentence box, which scrolls by
/// keyboard), the newest message (the stream is a single stop; the ring goes around its body) and
/// its actions (more, the options, the text answer, dismiss), and back to the field; the previous
/// card's actions are left to the arrows. The focus ring only appears after a key, and a click does
/// not light it.
#[test]
fn tab_in_the_narrow_window_reaches_the_search_control_in_the_bar() {
    let mut rt = scene("padrao", Lang::Pt, MIN_WINDOW, false);
    let mut reached = Vec::new();
    for _ in 0..200 {
        press(&mut rt, Key::Tab, Mods::default());
        let k = rt
            .elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
            .unwrap_or_default();
        if k == "field" || reached.contains(&k) {
            break;
        }
        reached.push(k);
    }
    let at = reached.iter().position(|k| k == "drawer-open");
    let at = at.expect("the bar button in the Tab order");
    assert_eq!(
        reached.get(at + 1).map(String::as_str),
        Some("find-control-top"),
        "after the bar button, «Buscar ou ir para»: {reached:?}"
    );
}

#[test]
fn tab_from_the_field_reaches_every_action_of_the_newest_card_and_the_sidebar() {
    let mut rt = scene("pergunta", Lang::Pt, SIZE, false);
    rt.update(|s, _| {
        if let (Screen::Chat, c) = (&s.screen, &mut s.chat) {
            c.shell.host = crate::sample::failed_read(ibid_core::ports::HostError::Offline, None);
        }
    });
    rt.frame(0.016);
    assert!(el(&rt, "field").focused, "the field starts with focus");
    assert!(
        !rt.elements().iter().any(|e| e.focus_visible),
        "no ring before a key"
    );
    crate::testing::typ(&mut rt, "ação");
    let cards = &crate::testing::chat_of(&rt).stream.cards;
    let newest = cards[cards.len() - 1].message.id.0;
    let rows = crate::testing::chat_of(&rt)
        .shell
        .projects
        .iter()
        .map(|p| format!("project-{}", p.id.0));
    let wanted: Vec<String> = [
        "attach",
        "send",
        // The content column's width: one Tab stop, on its right edge.
        "width-right",
        "sidebar-hide",
        "find-control",
        "nav-chat",
        "nav-questions",
        "nav-todo",
        "nav-inbox",
    ]
    .map(str::to_owned)
    .into_iter()
    .chain(rows)
    .chain([
        "nav-new-project".to_owned(),
        "nav-deleted".to_owned(),
        "host-retry".to_owned(),
        "host-details".to_owned(),
        "nav-settings".to_owned(),
        format!("msg-{newest}"),
        format!("more-{newest}"),
        format!("option-{newest}-0"),
        format!("option-{newest}-1"),
        format!("answer-text-{newest}"),
        format!("dismiss-{newest}"),
    ])
    .collect();

    let mut reached = Vec::new();
    for _ in 0..200 {
        press(&mut rt, Key::Tab, Mods::default());
        let now = rt
            .elements()
            .into_iter()
            .find(|e| e.focused)
            .expect("something in focus");
        let k = now.key.clone().unwrap_or_default();
        assert!(now.focus_visible, "«{k}» without a ring after Tab");
        if k == "field" {
            break;
        }
        // The width handle shows its focus as a solid 1 line on the column's edge, not as a ring.
        if k == crate::screens::width::RIGHT {
            assert!(
                crate::testing::drawn_ring_of(
                    &rt,
                    &format!("{k}-line"),
                    crate::theme::size::STROKE,
                    0.0
                ),
                "the width handle draws its solid line"
            );
            reached.push(k);
            continue;
        }
        let ring = k.replace("msg-", "body-");
        assert!(
            crate::testing::drawn_ring(&rt, &ring),
            "«{k}»: the frame did not draw the ring on «{ring}»"
        );
        reached.push(k);
    }
    assert_eq!(reached, wanted, "the Tab order");
}

/// Two texts that are not one inside the other and cover each other on the screen of `rt`.
fn overlaps(rt: &Runtime<State>) -> Vec<String> {
    let all = rt.elements();
    let texts: Vec<usize> = (0..all.len())
        .filter(|&i| all[i].text.is_some() && !all[i].exiting && all[i].visible[3] > 0.0)
        .collect();
    let inside = |mut i: usize, of: usize| {
        while let Some(p) = all[i].parent {
            if p == of {
                return true;
            }
            i = p;
        }
        false
    };
    let mut bad = Vec::new();
    for (n, &a) in texts.iter().enumerate() {
        for &b in &texts[n + 1..] {
            let ([ax, ay, aw, ah], [bx, by, bw, bh]) = (all[a].visible, all[b].visible);
            let cross = ax < bx + bw - 0.5
                && bx < ax + aw - 0.5
                && ay < by + bh - 0.5
                && by < ay + ah - 0.5;
            if cross && !inside(a, b) && !inside(b, a) {
                bad.push(format!(
                    "{} «{}» covers {} «{}»",
                    all[a].key.as_deref().unwrap_or("?"),
                    all[a].text.clone().unwrap_or_default(),
                    all[b].key.as_deref().unwrap_or("?"),
                    all[b].text.clone().unwrap_or_default()
                ));
            }
        }
    }
    bad
}

/// The first-launch card and the empty chat's guidance do not cover each other, not even at
/// 720×480: in both languages and themes, and no text of the two scenes covers another.
#[test]
fn the_first_run_card_and_the_empty_chat_do_not_overlap() {
    let mut bad = Vec::new();
    for name in ["primeira-abertura", "primeira-abertura-nenhum"] {
        for lang in [Lang::Pt, Lang::En] {
            for dark in [false, true] {
                for size in [MIN_WINDOW, SIZE] {
                    let rt = scene(name, lang, size, dark);
                    let at = format!("{name} {lang:?} {size:?} dark={dark}");
                    let (card, empty) = (el(&rt, "first-run").visible, el(&rt, "empty").visible);
                    let cross = card[1] < empty[1] + empty[3] - 0.5
                        && empty[1] < card[1] + card[3] - 0.5
                        && card[3] > 0.0
                        && empty[3] > 0.0;
                    if cross {
                        bad.push(format!(
                            "{at}: the card {card:?} covers the guidance {empty:?}"
                        ));
                    }
                    bad.extend(overlaps(&rt).into_iter().map(|b| format!("{at}: {b}")));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn board_08_cancel_organizing() {
    for dark in [false, true] {
        let rt = scene("ainda-organizando", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["msg", "spin", "waiting", "cancel"],
            &["organize"],
        );
        let cancels: Vec<_> = rt
            .elements()
            .into_iter()
            .filter(|e| matches(e, "cancel"))
            .collect();
        assert_eq!(cancels.len(), 1, "only on the note with the model");
        assert!(!cancels[0].disabled);

        let rt = scene("cancelando", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["msg", "spin", "waiting", "cancel"],
            &["organize"],
        );
        let cancel = rt
            .elements()
            .into_iter()
            .find(|e| matches(e, "cancel"))
            .unwrap();
        assert!(cancel.disabled, "disabled while cancelling");

        let rt = scene("cancelada", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["msg", "failed", "reason", "organize"],
            &["cancel"],
        );
    }
}

/// Board 09, first half: the project list over a result, hanging from the row's link, inside the
/// window at 1280 and 720, in both themes and both languages; and the other states of the sheet
/// (filter, create, many, the two steps, moved, not moved).
#[test]
fn board_09_the_list_over_a_result() {
    let narrow = (MIN_WINDOW.0, MIN_WINDOW.1);
    for (size, lang, dark) in [
        (SIZE, Lang::Pt, false),
        (SIZE, Lang::Pt, true),
        (narrow, Lang::Pt, false),
        (narrow, Lang::En, true),
    ] {
        let rt = scene("mover", lang, size, dark);
        board(
            &rt,
            size,
            &[
                "picker",
                "picker-filter",
                "picker-list",
                "picker-opt",
                "picker-here",
                "picker-hint",
                "move",
            ],
            &["picker-question", "picker-section", "picker-note"],
        );
        let p = rt.state.picker.as_ref().expect("the open list");
        let link = el(&rt, &p.anchor).rect;
        let list = el(&rt, "picker").rect;
        assert!((list[2] - 320.0).abs() < 0.5, "320 wide");
        assert!(
            (list[0] + list[2] - (link[0] + link[2])).abs() < 1.0,
            "aligned to the end of the link: {list:?} {link:?}"
        );
        assert!(
            list[1] >= link[1] + link[3] || list[1] + list[3] <= link[1],
            "under the link, or above it with no room below"
        );
        assert!(inside(list, size), "inside the window {size:?}: {list:?}");
        // The chosen one is only the background: no bar on the side, the same weight as the others.
        let sel = el(&rt, &format!("picker-opt-{}", p.selected));
        assert!(sel.effective_fill.is_some());
        assert_eq!(sel.border_color, None);
    }
    for dark in [false, true] {
        let rt = scene("mover-filtro", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["picker", "picker-opt-0", "picker-opt-1"],
            &["picker-opt-2", "picker-note"],
        );
        assert_eq!(text_of(&rt, "picker-opt-0"), "site-antigo-wordpress");

        let rt = scene("mover-criar", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["picker", "picker-note", "picker-opt-0"],
            &["picker-opt-1"],
        );
        assert_eq!(text_of(&rt, "picker-note"), "Nenhum projeto com «relat».");

        let rt = scene("mover-muitos", Lang::Pt, SIZE, dark);
        board(&rt, SIZE, &["picker", "picker-filter", "picker-list"], &[]);
        assert!(
            el(&rt, "picker-list").rect[3] <= crate::theme::size::POPUP_LIST + 0.5,
            "the list scrolls after 272"
        );
        assert!(inside(el(&rt, "picker").rect, SIZE));

        let rt = scene("mover-dois-1", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["picker", "picker-question", "picker-opt-0", "picker-opt-1"],
            &["picker-filter", "picker-here"],
        );

        let rt = scene("mover-dois-2", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["picker", "picker-filter", "picker-section", "picker-here"],
            &["picker-question"],
        );

        let rt = scene("movido", Lang::Pt, SIZE, dark);
        board(&rt, SIZE, &["move-undo", "move"], &["picker", "move-error"]);

        let rt = scene("nao-movido", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["move-error", "move-error-why", "move-retry", "move"],
            &["picker", "move-undo"],
        );
    }
}

/// `novo-projeto/01`: the hand-made dialog and the one from repositories, each state of the list
/// and «Vincular repositórios», in both themes.
#[test]
fn novo_projeto_01_the_dialog_and_its_states() {
    type Board<'a> = (&'a str, &'a [&'a str], &'a [&'a str]);
    const BY_HAND: &[&str] = &[
        "np-scrim",
        "np-dialog",
        "np-title",
        "np-ways",
        "np-way-hand",
        "np-way-repos",
        "np-name-label",
        "np-name",
        "np-help",
        "np-foot",
        "np-cancel",
        "np-create",
    ];
    let boards: &[Board] = &[
        (
            "novo-projeto",
            BY_HAND,
            &["np-pick", "np-go-to", "np-error"],
        ),
        ("novo-projeto-nome-errado", BY_HAND, &["np-go-to"]),
        (
            "novo-projeto-existe",
            &["np-help", "np-go-to"],
            &["np-pick"],
        ),
        (
            "novo-projeto-github",
            &[
                "np-ways",
                "np-intro",
                "np-filter",
                "np-count",
                "np-list",
                "np-row-0-on",
                "np-row-1-on",
                "np-row-3-meta",
                "np-row-3-link",
                "np-hints",
                "np-chosen",
                "np-create-cap",
            ],
            &["np-state", "np-name", "np-fails"],
        ),
        (
            "novo-projeto-escolhidos",
            &["np-count", "np-row-0-on", "np-row-1-on", "np-chosen"],
            &["np-row-2", "np-state"],
        ),
        (
            "novo-projeto-contas",
            &[
                "np-account-label",
                "np-account-0",
                "np-account-2",
                "np-list",
            ],
            &["np-state"],
        ),
        (
            "novo-projeto-lendo",
            &[
                "np-state",
                "np-state-spin",
                "np-state-text",
                "np-skel-0",
                "np-skel-5",
                "np-hints",
            ],
            &["np-row-0", "np-chosen"],
        ),
        (
            "novo-projeto-sem-gh",
            &["np-state-text", "np-login", "np-login-copy", "np-again"],
            &["np-row-0", "np-state-spin", "np-filter"],
        ),
        (
            "novo-projeto-sem-conta",
            &["np-state-text", "np-login", "np-login-copy", "np-again"],
            &["np-row-0", "np-filter"],
        ),
        (
            "novo-projeto-falhou",
            &["np-state-text", "np-state-when", "np-again"],
            &["np-login", "np-row-0", "np-filter"],
        ),
        (
            "novo-projeto-falhas-6",
            &[
                "np-fails",
                "np-fail-0",
                "np-fail-1",
                "np-fail-2",
                "np-list",
                "np-foot",
            ],
            &["np-fail-3", "np-state"],
        ),
        (
            "novo-projeto-falhas-30",
            &["np-fails", "np-fail-0", "np-fail-2", "np-list", "np-foot"],
            &["np-fail-3", "np-state"],
        ),
        (
            "novo-projeto-falhas-10",
            &["np-fails", "np-fail-0-reason", "np-list", "np-foot"],
            &["np-fail-3", "np-state"],
        ),
        (
            "ligar-sumido",
            &[
                "np-intro",
                "np-row-0",
                "np-row-1-meta",
                "np-row-1-on",
                "np-create",
            ],
            &["np-ways"],
        ),
        (
            "novo-projeto-mesmo-nome",
            &[
                "np-fail-0",
                "np-fail-0-reason",
                "np-row-0-meta",
                "np-row-1-meta",
                "np-row-1-link",
            ],
            &["np-row-1-on", "np-state"],
        ),
        (
            "novo-projeto-parcial",
            &[
                "np-fail-0",
                "np-fail-0-names",
                "np-fail-0-why",
                "np-row-1-meta",
                "np-row-4-on",
            ],
            &["np-state"],
        ),
        (
            "ligar-repositorios",
            &[
                "np-title",
                "np-intro",
                "np-row-1-on",
                "np-row-4-on",
                "np-create",
            ],
            &["np-ways", "np-row-3-link"],
        ),
    ];
    for dark in [false, true] {
        for (name, keys, absent) in boards {
            let rt = scene(name, Lang::Pt, SIZE, dark);
            board(&rt, SIZE, keys, absent);
        }
    }
    let rt = scene("ligar-desmarcado", Lang::Pt, SIZE, false);
    assert_eq!(
        text_of(&rt, "np-row-1-meta"),
        "será desvinculado deste projeto"
    );
    assert_eq!(text_of(&rt, "np-create"), "Vincular 1 e desvincular 1");
    let rt = scene("ligar-repositorios", Lang::Pt, SIZE, false);
    assert_eq!(text_of(&rt, "np-title"), "Vincular repositórios");
    assert_eq!(text_of(&rt, "np-create"), "Vincular 1 repositório");
    assert!(
        rt.find("np-row-1-on").is_some(),
        "the one already linked comes marked"
    );
    let rt = scene("novo-projeto-github", Lang::En, SIZE, false);
    assert_eq!(text_of(&rt, "np-create"), "Create 3 projects");
    assert_eq!(text_of(&rt, "np-chosen"), "3 chosen");
}

/// Board `item/01`: the panel beside the page, on top at 720, over the chat and the sheet of
/// states.
#[test]
fn item_01_the_item_panel() {
    const PANEL: &[&str] = &[
        "item-panel",
        "item-bar",
        "item-kind",
        "item-state",
        "item-close",
        "item-body",
        "item-text",
    ];
    for dark in [false, true] {
        let rt = scene("item", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &[
                PANEL,
                &["item-notice", "item-facts", "item-origin", "item-actions"],
            ]
            .concat(),
            &["item-scrim", "item-error"],
        );

        let narrow = (720.0, 480.0);
        let rt = scene("item-estreita", Lang::Pt, narrow, dark);
        board(
            &rt,
            narrow,
            &[PANEL, &["item-scrim", "item-actions"]].concat(),
            &[],
        );

        let rt = scene("item-no-chat", Lang::Pt, SIZE, dark);
        board(&rt, SIZE, &[PANEL, COMPOSER].concat(), &["item-scrim"]);

        for (name, keys, absent) in [
            (
                "item-dois-projetos",
                &["item-facts"][..],
                &["item-notice"][..],
            ),
            (
                "item-substituida",
                &["item-notice-link", "item-act-unreplace"],
                &[],
            ),
            (
                "item-concluida",
                &["item-notice-link", "item-act-reopen"],
                &[],
            ),
            ("item-desfeita", &["item-notice", "item-act-redo"], &[]),
            ("item-pendente", &["item-notice-link"], &["item-actions"]),
            ("item-longo", &["item-actions", "item-act-complete"], &[]),
            ("item-historico", &["item-actions"], &[]),
            ("item-mover", &["picker", "item-act-move"], &[]),
            (
                "item-nao-concluida",
                &["item-error", "item-act-complete"],
                &["item-notice"],
            ),
            (
                "item-concluida-agora",
                &["item-strip", "item-strip-undo"],
                &["item-act-complete"],
            ),
            (
                "item-editada-agora",
                &["item-notice-text", "item-act-edit", "item-act-undo"],
                &["item-edit"],
            ),
        ] {
            let rt = scene(name, Lang::Pt, SIZE, dark);
            board(&rt, SIZE, &[PANEL, keys].concat(), absent);
        }
        // «Editar» open: the field takes the text's place and the foot's actions go.
        let rt = scene("item-editando", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &[
                &PANEL[..PANEL.len() - 1],
                &[
                    "item-edit",
                    "item-edit-field",
                    "item-edit-save",
                    "item-edit-cancel",
                ],
            ]
            .concat(),
            &["item-actions", "item-text"],
        );
        // As a page (Configurações › Aparência › «Em página»), at both sizes: «Voltar» and «Mostrar ao
        // lado» in the bar, the composer below, no close button and no scrim.
        for size in [SIZE, MIN_WINDOW] {
            let rt = scene("item-pagina", Lang::Pt, size, dark);
            board(
                &rt,
                size,
                &[
                    "item-panel",
                    "item-bar",
                    "item-back",
                    "item-kind",
                    "item-collapse",
                    "item-text",
                    "item-actions",
                    "field",
                ],
                &["item-close", "item-expand", "item-scrim"],
            );
        }
        // Beside, the panel offers the page.
        let rt = scene("item", Lang::Pt, SIZE, dark);
        board(&rt, SIZE, &["item-expand"], &["item-back", "item-collapse"]);
    }
}

/// A sidebar row's menu: the head's Renomear, Trocar a cor and Excluir projeto…, in that order and
/// with its words, under the row; at 720, over the sidebar opened on top.
#[test]
fn the_sidebar_row_menu_has_the_head_actions_under_the_row() {
    for (size, dark) in [(SIZE, false), (SIZE, true), (MIN_WINDOW, true)] {
        let rt = scene("menu-projeto-barra", Lang::Pt, size, dark);
        let entries = ["row-menu-rename", "row-menu-color", "row-menu-delete"];
        board(
            &rt,
            size,
            &[&["row-menu"][..], &entries].concat(),
            &["colors"],
        );
        let said: Vec<String> = entries.iter().map(|k| el(&rt, k).label.unwrap()).collect();
        assert_eq!(said, ["Renomear", "Trocar a cor", "Excluir projeto…"]);
        let ys: Vec<f32> = entries.iter().map(|k| el(&rt, k).rect[1]).collect();
        assert!(ys.windows(2).all(|w| w[0] < w[1]), "{ys:?}");
        let api = rt.state.projects.row_menu.unwrap();
        let (row, menu) = (
            el(&rt, &crate::screens::color::row_key(api)).rect,
            el(&rt, "row-menu").rect,
        );
        assert_eq!(menu[0], row[0], "starts where the row starts");
        assert!(
            menu[1] >= row[1] + row[3],
            "under the row: {menu:?} {row:?}"
        );
    }
}

/// `projeto/03`: each project's icon in the sidebar (repository or folder, in its colour), the
/// icon button on the page with «escolher cor» open under it, and at 720 the popover over the
/// sidebar opened on top.
#[test]
fn projeto_03_the_project_icon_and_its_colour() {
    for dark in [false, true] {
        let rt = scene("cores-barra", Lang::Pt, SIZE, dark);
        let icons: Vec<String> = match &rt.state.screen {
            Screen::Chat => rt
                .state
                .chat
                .shell
                .projects
                .iter()
                .map(|p| crate::screens::color::row_icon_key(p.id))
                .collect(),
            _ => panic!("the chat"),
        };
        assert_eq!(icons.len(), 4, "the four projects");
        let keys: Vec<&str> = icons.iter().map(String::as_str).collect();
        board(&rt, SIZE, &[SIDEBAR, &keys].concat(), &["colors"]);
        let rt = scene("cor-projeto", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &[
                "page-icon-button",
                "page-icon-book",
                "colors",
                "colors-swatches",
                "swatch-default",
                "swatch-plum",
                "swatch-check",
                "colors-name",
                "colors-hint",
            ],
            &[],
        );
        let rt = scene("cor-projeto-estreita", Lang::Pt, MIN_WINDOW, dark);
        board(
            &rt,
            MIN_WINDOW,
            &[
                "drawer-scrim",
                "sidebar",
                "colors",
                "swatch-plum",
                "colors-hint",
            ],
            &[],
        );
    }
}

/// The sample data agree with themselves: where the footer counts repositories read, the sidebar
/// draws the projects they are linked to with the repository icon, not all folders.
#[test]
fn the_github_scenes_draw_their_linked_projects_with_the_repository_icon() {
    for (name, linked) in [
        (
            "ajustes-github",
            ["api", crate::sample::SITE, "infra"].as_slice(),
        ),
        ("github-renomeado", ["api", crate::sample::SITE].as_slice()),
    ] {
        let mut rt = scene(name, Lang::Pt, (1280.0, 800.0), false);
        let mut from_host: Vec<String> = Vec::new();
        rt.update(|s, _| {
            from_host = s
                .chat
                .shell
                .projects
                .iter()
                .filter(|r| r.from_host)
                .map(|r| r.name.clone())
                .collect()
        });
        from_host.sort();
        let mut want: Vec<String> = linked.iter().map(|n| n.to_string()).collect();
        want.sort();
        assert_eq!(from_host, want, "{name}");
    }
}

/// C5a: «Novo projeto» keeps one height over both tabs and every state (and «Vincular repositórios»
/// its own), with the tabs and the foot at the same places; only the list inside gives way.
#[test]
fn the_new_project_dialog_never_changes_size_between_states() {
    for size in [SIZE, MIN_WINDOW] {
        let mut seen: Vec<(&str, [f32; 4], f32, f32)> = Vec::new();
        for (name, _) in SCENES
            .iter()
            .filter(|(n, _)| n.starts_with("novo-projeto") || n.starts_with("ligar"))
        {
            let rt = scene(name, Lang::Pt, size, false);
            let at = |k: &str| {
                rt.elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some(k))
            };
            let d = at("np-dialog")
                .unwrap_or_else(|| panic!("{name}: no dialog"))
                .rect;
            let foot = at("np-foot")
                .unwrap_or_else(|| panic!("{name}: no foot"))
                .rect[1];
            let tabs = at("np-ways").map_or(f32::NAN, |e| e.rect[1]);
            seen.push((name, d, foot, tabs));
        }
        let create: Vec<_> = seen.iter().filter(|s| s.0.starts_with("novo")).collect();
        let link: Vec<_> = seen.iter().filter(|s| s.0.starts_with("ligar")).collect();
        for group in [create, link] {
            let first = group[0];
            for s in &group {
                assert_eq!(s.1, first.1, "{size:?}: {} vs {}: dialog", s.0, first.0);
                assert_eq!(s.2, first.2, "{size:?}: {} vs {}: foot", s.0, first.0);
                assert!(
                    s.3 == first.3 || (s.3.is_nan() && first.3.is_nan()),
                    "{size:?}: {} vs {}: tabs",
                    s.0,
                    first.0
                );
            }
        }
    }
}

/// C18: every button and link has a name, and the names say which note or item they belong to:
/// no two controls of the default chat are called the same.
#[test]
fn every_control_of_the_default_chat_has_its_own_accessible_name() {
    for lang in [Lang::Pt, Lang::En] {
        let rt = scene("padrao", lang, SIZE, false);
        let mut seen: Vec<(String, String)> = Vec::new();
        for e in rt
            .elements()
            .into_iter()
            .filter(|e| matches!(e.role, "button" | "link"))
        {
            let key = e.key.clone().unwrap_or_default();
            let name = e.accessible_name.clone().unwrap_or_default();
            assert!(!name.trim().is_empty(), "{lang:?}: «{key}» has no name");
            if let Some((other, _)) = seen.iter().find(|(_, n)| *n == name) {
                panic!("{lang:?}: «{key}» and «{other}» are both called «{name}»");
            }
            seen.push((key, name));
        }
    }
}

/// «Pendências» (boards `pendencias/01` and `02`): the row in the sidebar with its number, the
/// groups by due date with the project under each text, no field; and each of its states.
#[test]
fn board_pendencias() {
    for dark in [false, true] {
        let rt = scene("pendencias", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &[
                "nav-todo",
                "nav-todo-count",
                "todo-title",
                "todo-overdue-head",
                "todo-today-head",
                "todo-week-head",
                "row",
            ],
            &["field", "todo-empty", "task-strip"],
        );
        assert_eq!(text_of(&rt, "nav-todo-count"), "3");
        assert_eq!(text_of(&rt, "todo-no-due-more"), "Mostrar mais 2 itens");
        for (name, there, gone) in [
            (
                "pendencias-vazia",
                &["todo-empty-title", "todo-write"][..],
                &["todo-rows"][..],
            ),
            ("pendencias-lendo", &["todo-skeleton-0"], &["todo-empty"]),
            (
                "pendencias-nao-lida",
                &["todo-error", "todo-retry"],
                &["todo-skeleton-0"],
            ),
            (
                "pendencias-concluida",
                &["task-strip-undo", "todo-overdue-head"],
                &["field"],
            ),
            (
                "pendencias-responder",
                &["ask", "option", "answer-text"],
                &["field"],
            ),
        ] {
            let rt = scene(name, Lang::Pt, SIZE, dark);
            board(&rt, SIZE, there, gone);
        }
    }
}

/// «Excluídos» (board `excluidos/01`): the row in the sidebar with its count, the deleted note with
/// «Restaurar» and «Apagar definitivamente…», the single item with only «Restaurar» and why; the
/// empty page.
#[test]
fn board_excluidos_01() {
    for dark in [false, true] {
        let rt = scene("excluidos", Lang::Pt, SIZE, dark);
        let rows = match &rt.state.screen {
            crate::state::Screen::Deleted(p) => p.rows.clone().unwrap_or_default(),
            _ => panic!("the page"),
        };
        assert_eq!(rows.len(), 2);
        let note = crate::screens::deleted::row_key(&rows[0]);
        let single = crate::screens::deleted::row_key(&rows[1]);
        assert!(note.starts_with("deleted-note-") && single.starts_with("deleted-item-"));
        board(
            &rt,
            SIZE,
            &[
                "nav-deleted",
                "nav-deleted-count",
                "deleted-title",
                crate::screens::deleted::LIST,
                &format!("{note}-kind"),
                &format!("{note}-restore"),
                &format!("{note}-purge"),
                &format!("{single}-restore"),
                &format!("{single}-only-note"),
                &format!("{single}-see"),
            ],
            &[&format!("{single}-purge"), "deleted-empty"],
        );
        let rt = scene("excluidos-vazio", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["nav-deleted", "deleted-empty", "deleted-empty-title"],
            &[crate::screens::deleted::LIST],
        );
    }
}

/// The item after «Excluir» and as a page (Part 2 and 3 of `lixeira-brief.md`): the actions row
/// under the text, the 8 s strip at the foot, the two columns from 880 of content on and the one
/// column below it.
#[test]
fn board_item_excluir_and_page_columns() {
    for dark in [false, true] {
        let rt = scene("item-excluida-agora", Lang::Pt, SIZE, dark);
        board(
            &rt,
            SIZE,
            &["item-state", "item-strip", "item-strip-undo", "item-text"],
            &["item-text-box", "item-actions"],
        );
        for name in [
            "item-pagina-longa",
            "item-pagina-editando",
            "item-pagina-editada-agora",
        ] {
            let rt = scene(name, Lang::Pt, SIZE, dark);
            board(
                &rt,
                SIZE,
                // The columns scroll with the page: their tops are on screen, not all of them.
                &["item-prop-state", "item-prop-kind", "item-bar"],
                &[],
            );
            let main = crate::testing::el(&rt, "item-main").rect;
            let side = crate::testing::el(&rt, "item-side").rect;
            assert!((side[2] - 264.0).abs() < 0.5, "{name}: the 264 side column");
            assert!(
                (side[1] - main[1]).abs() < 0.5,
                "{name}: both columns start at the top"
            );
            let narrow = (720.0, 480.0);
            let rt = scene(name, Lang::Pt, narrow, dark);
            assert!(rt.find("item-side").is_none(), "{name}: one column at 720");
            assert!(rt.find("item-body").is_some());
        }
        let rt = scene("item-pagina-editando", Lang::Pt, SIZE, dark);
        let field = crate::testing::el(&rt, "item-edit").rect;
        let main = crate::testing::el(&rt, "item-main").rect;
        assert!(field[0] >= main[0] && field[0] + field[2] <= main[0] + main[2] + 0.5);
        let rt = scene("item-pagina-editada-agora", Lang::Pt, SIZE, dark);
        let strip = crate::testing::el(&rt, "item-strip").rect;
        let body = crate::testing::el(&rt, "item-body").rect;
        assert!(
            strip[1] >= body[1] + body[3] - 0.5,
            "the strip under the page"
        );
    }
}

/// «Mover de projeto» (the link in a card's row) and «Aguardando resposta» (the pending row on the
/// project page) are longer than the words they replaced: at 720×480, in both languages and both
/// themes, no scene cuts them, and at least one scene shows each.
#[test]
fn the_move_link_and_the_pending_tag_fit_at_720_in_both_languages() {
    let want = [
        (Lang::Pt, "Mover de projeto", "Aguardando resposta"),
        (Lang::En, "Move to project", "Awaiting answer"),
    ];
    let (mut moves, mut pendings) = (0, 0);
    let mut bad = Vec::new();
    // The chat with items in projects, and the project page with a pending item.
    for (name, apply) in SCENES
        .iter()
        .filter(|(n, _)| ["padrao", "projeto", "mover-dois-1"].contains(n))
    {
        for dark in [false, true] {
            let mut s = chat_state(Default::default());
            apply(&mut s);
            let mut rt = rt_sized(s, MIN_WINDOW, dark);
            for (lang, mv, pend) in want {
                rt.update(move |s, _| s.lang = lang);
                rt.set_viewport(MIN_WINDOW, 1.0);
                rt.frame(0.016);
                let cuts = cut(&rt, MIN_WINDOW);
                let all = rt.elements();
                for e in &all {
                    let Some(text) = e.text.as_deref() else {
                        continue;
                    };
                    // The tag's own row carries the key; its text does not.
                    let key = e
                        .key
                        .as_deref()
                        .or_else(|| e.parent.and_then(|p| all[p].key.as_deref()))
                        .unwrap_or("");
                    let is_move = text == mv && key.starts_with("move-");
                    let is_pending = text == pend && key.contains("-pending");
                    moves += usize::from(is_move);
                    pendings += usize::from(is_pending);
                    if (is_move || is_pending)
                        && cuts.iter().any(|c| c.contains(&format!("{key} «")))
                    {
                        bad.push(format!(
                            "{name} {lang:?} dark={dark}: {key} «{text}» is cut"
                        ));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(moves > 0, "a scene shows «Mover de projeto»");
    assert!(pendings > 0, "a scene shows «Aguardando resposta»");
}

/// Every 8 s «Desfazer» strip starts where the content above it starts: in the item panel and on
/// the item page, its text at the item's text; after excluding a project (`view::project` tests),
/// at the field's column.
#[test]
fn every_undo_strip_starts_where_the_content_above_it_starts() {
    for (name, above) in [
        ("item-concluida-agora", "item-text"),
        ("item-excluida-agora", "item-text"),
        ("item-pagina-editada-agora", "item-text"),
    ] {
        for size in [SIZE, MIN_WINDOW, (2000.0, 900.0)] {
            let rt = scene(name, Lang::Pt, size, true);
            let what = crate::testing::el(&rt, "item-strip-what").rect[0];
            let text = crate::testing::el(&rt, above).rect[0];
            assert!(
                (what - text).abs() < 0.5,
                "{name} {size:?}: strip at {what}, {above} at {text}"
            );
        }
    }
}

/// On the item page the field below has the edges of the page's two columns (the text's column
/// and the side one), at 1280 and in a very wide window.
#[test]
fn the_item_page_composer_has_the_edges_of_the_two_columns() {
    for size in [SIZE, WIDE] {
        let rt = scene("item-pagina-longa", Lang::Pt, size, true);
        let main = crate::testing::el(&rt, "item-main").rect;
        let side = crate::testing::el(&rt, "item-side").rect;
        let field = crate::testing::el(&rt, "composer").rect;
        // The text starts 32 into the main column; the side column's content ends 24 before
        // its edge.
        assert!(
            (field[0] - (main[0] + 32.0)).abs() < 0.5,
            "{size:?}: left {field:?} {main:?}"
        );
        assert!(
            (field[0] + field[2] - (side[0] + side[2] - 24.0)).abs() < 0.5,
            "{size:?}: right {field:?} {side:?}"
        );
    }
}
