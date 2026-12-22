//! Settings with the sections on the side (boards `ajustes/01-02`, direction B): only the chosen
//! section is drawn, the list (tabs below 960) moves with the arrows, the model toggle, the
//! command block and the program marks.

use std::sync::mpsc::Receiver;

use rune::{Key, Mods, Runtime};

use crate::app::SIZE;
use crate::nav::{Dest, go, settings_at};
use crate::scenes::SCENES;
use crate::state::State;
use crate::testing::{chat_state, click, el, press, rt_sized, tab_to, text_of, typ};
use crate::theme::size::MIN_WINDOW;
use crate::worker::{Job, Seq, Worker};

const SECTIONS: [(&str, &str); 4] = [
    ("ajustes-modelo", "settings-model"),
    ("ajustes-orientacoes", "settings-guidance"),
    ("ajustes-github", "settings-github"),
    ("ajustes-dados", "settings-data"),
];

fn scene_at(name: &str, size: (f32, f32)) -> (Runtime<State>, Receiver<(Seq, Job)>) {
    let (_, apply) = SCENES
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no scene «{name}»"));
    let mut s = chat_state(Default::default());
    apply(&mut s);
    let (worker, jobs) = Worker::idle();
    s.worker = Some(worker);
    (rt_sized(s, size, false), jobs)
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

#[test]
fn only_the_chosen_section_is_drawn() {
    for size in [SIZE, MIN_WINDOW] {
        for (scene, shown) in SECTIONS {
            let (rt, _) = scene_at(scene, size);
            for (_, other) in SECTIONS {
                assert_eq!(
                    rt.find(other).is_some(),
                    other == shown,
                    "«{other}» in {scene} at {size:?}"
                );
            }
        }
    }
}

#[test]
fn the_wide_window_has_the_list_with_its_hint_and_the_narrow_one_the_tabs() {
    let (rt, _) = scene_at("ajustes-modelo", SIZE);
    assert!(rt.find("settings-sections").is_some());
    assert!(rt.find("settings-tabs").is_none());
    assert_eq!(el(&rt, "settings-sections").rect[2], 192.0, "the 192 list");
    assert!(el(&rt, "settings-body").rect[2] <= 560.0, "the 560 body");
    assert_eq!(text_of(&rt, "settings-keys-0"), "seções");
    assert_eq!(text_of(&rt, "settings-keys-1"), "entrar");
    assert_eq!(text_of(&rt, "settings-body-title"), "Modelo");
    for size in [(959.0, 600.0), MIN_WINDOW] {
        let (rt, _) = scene_at("ajustes-modelo", size);
        assert!(rt.find("settings-tabs").is_some(), "tabs at {size:?}");
        assert!(rt.find("settings-sections").is_none());
        assert!(rt.find("settings-keys").is_none());
        for k in [
            "settings-sec-model",
            "settings-sec-guidance",
            "settings-sec-github",
            "settings-sec-data",
        ] {
            assert!(rt.find(k).is_some(), "«{k}» at {size:?}");
        }
    }
}

#[test]
fn the_selected_section_is_the_tint_and_its_weight_does_not_change() {
    let (rt, _) = scene_at("ajustes-modelo", SIZE);
    let t = crate::theme::theme(false);
    assert_eq!(el(&rt, "settings-sec-model").fill, t.tint_selected);
    assert_ne!(el(&rt, "settings-sec-guidance").fill, t.tint_selected);
}

#[test]
fn up_and_down_move_the_section_and_the_focus_with_it() {
    let (mut rt, _) = scene_at("ajustes-modelo", SIZE);
    tab_to(&mut rt, "settings-sec-model");
    press(&mut rt, Key::Down, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("settings-sec-guidance"));
    assert!(rt.find("settings-guidance").is_some());
    assert!(rt.find("settings-model").is_none());
    press(&mut rt, Key::Down, Mods::default());
    press(&mut rt, Key::Up, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("settings-sec-guidance"));
    // Tab enters the section: the first control of Instruções, not the next row.
    press(&mut rt, Key::Tab, Mods::default());
    let at = focused(&rt).unwrap_or_default();
    assert!(!at.starts_with("settings-sec-"), "Tab went to «{at}»");
}

#[test]
fn left_and_right_move_the_tabs_below_960() {
    let (mut rt, _) = scene_at("ajustes-modelo", MIN_WINDOW);
    tab_to(&mut rt, "settings-sec-model");
    press(&mut rt, Key::Right, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("settings-sec-guidance"));
    assert!(rt.find("settings-guidance").is_some());
    press(&mut rt, Key::Left, Mods::default());
    assert!(rt.find("settings-model").is_some());
}

#[test]
fn the_github_row_warns_while_a_repository_did_not_respond_or_gh_cannot_be_used() {
    let (rt, _) = scene_at("ajustes-dados", SIZE);
    let attn = el(&rt, "settings-sec-github-attn");
    assert_eq!(attn.label.as_deref(), Some("1 repositório não lido"));
    assert_eq!(
        attn.text_color,
        Some(crate::theme::theme(false).danger_text)
    );
    for (scene, warns) in [("ajustes-sem-gh", true), ("ajustes-sem-conta", true)] {
        let (rt, _) = scene_at(scene, SIZE);
        assert_eq!(
            rt.find("settings-sec-github-attn").is_some(),
            warns,
            "{scene}"
        );
    }
    let (mut rt, _) = scene_at("ajustes-dados", SIZE);
    rt.update(|s, _| {
        s.chat.shell.host = crate::health::HostHealth::Read {
            at: s.chat.shell.wall,
        }
    });
    rt.frame(0.016);
    assert!(rt.find("settings-sec-github-attn").is_none());
    // In the tabs too.
    let (rt, _) = scene_at("ajustes-modelo", MIN_WINDOW);
    assert!(rt.find("settings-sec-github-attn").is_some());
}

#[test]
fn the_model_toggle_lists_the_programs_models_and_applies_at_once() {
    let (mut rt, jobs) = scene_at("ajustes-modelo", SIZE);
    assert_eq!(
        text_of(&rt, "settings-model-label"),
        "Modelo do Claude Code"
    );
    let opts: Vec<String> = rt
        .elements()
        .into_iter()
        .filter_map(|e| e.key)
        .filter(|k| k.starts_with("model-seg-"))
        .collect();
    assert_eq!(
        opts,
        ["model-seg-haiku", "model-seg-sonnet", "model-seg-opus"]
    );
    let surface = crate::theme::theme(false).surface;
    assert_eq!(el(&rt, "model-seg-sonnet").fill, surface, "the chosen one");
    click(&mut rt, "model-seg-opus");
    for _ in 0..30 {
        rt.frame(0.016);
    }
    assert!(
        jobs.try_iter()
            .any(|(_, j)| j == Job::SaveModel("opus".into())),
        "saved through the existing job"
    );
    assert_eq!(el(&rt, "model-seg-opus").fill, surface);
    assert_eq!(rt.state.settings.data.as_ref().unwrap().model_now(), "opus");
    // The keyboard: focus and choice move together.
    tab_to(&mut rt, "model-seg-opus");
    press(&mut rt, Key::Left, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("model-seg-sonnet"));
    assert!(
        jobs.try_iter()
            .any(|(_, j)| j == Job::SaveModel("sonnet".into()))
    );
    // The writing field says the same.
    rt.update(|s, tx| go(s, tx, Dest::Chat));
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "model-button"), "Sonnet");
    assert!(rt.find("settings-model-button").is_none(), "no menu here");
}

#[test]
fn the_body_keeps_its_place_and_the_editor_its_size_between_loading_and_loaded() {
    for size in [SIZE, MIN_WINDOW] {
        let (mut rt, _) = scene_at("ajustes-carregando", size);
        rt.update(|s, _| s.settings.section = crate::screens::settings::Section::Guidance);
        rt.frame(0.016);
        let body = el(&rt, "settings-body").rect;
        let boxed = el(&rt, "guidance-box").rect;
        assert!(rt.find("guidance-loading").is_some());
        rt.update(|s, _| {
            s.settings.data = Some(crate::sample::settings_data(s.chat.shell.wall));
            crate::screens::settings::landed_guidance(s);
        });
        rt.frame(0.016);
        assert!(rt.find("guidance-field").is_some());
        let after = el(&rt, "settings-body").rect;
        assert_eq!(&after[..3], &body[..3], "the body at {size:?}");
        assert_eq!(
            el(&rt, "guidance-box").rect,
            boxed,
            "the editor at {size:?}"
        );
    }
}

#[test]
fn the_unsaved_guidance_survives_switching_section_and_back() {
    let (mut rt, jobs) = scene_at("ajustes-orientacoes", SIZE);
    click(&mut rt, "guidance-field");
    press(&mut rt, Key::End, crate::testing::CTRL);
    typ(&mut rt, " ação");
    click(&mut rt, "settings-sec-github");
    assert!(rt.find("guidance-field").is_none());
    click(&mut rt, "settings-sec-guidance");
    assert!(rt.state.settings.guidance.field.text.ends_with(" ação"));
    assert_eq!(text_of(&rt, "guidance-status"), "Alterações não salvas");
    assert!(
        !jobs
            .try_iter()
            .any(|(_, j)| matches!(j, Job::SaveGuidance(_))),
        "switching saves nothing"
    );
    // «Salvar» is the primary only while there is an unsaved change.
    let primary = crate::theme::theme(false).primary;
    assert_eq!(el(&rt, "guidance-save").fill, primary);
    let (rt, _) = scene_at("ajustes-orientacoes-guardado", SIZE);
    assert_ne!(el(&rt, "guidance-save").fill, primary);
}

#[test]
fn opening_focuses_the_remembered_section_and_esc_goes_back_to_it() {
    let (mut rt, _) = scene_at("ajustes-modelo", SIZE);
    click(&mut rt, "settings-sec-github");
    rt.update(|s, tx| go(s, tx, Dest::Chat));
    rt.frame(0.016);
    rt.update(|s, tx| go(s, tx, Dest::Settings));
    rt.frame(0.016);
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("settings-sec-github"));
    assert!(rt.find("settings-github").is_some(), "remembered");
    tab_to(&mut rt, "nav-chat");
    press(&mut rt, Key::Escape, Mods::default());
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("settings-sec-github"));
}

#[test]
fn going_to_a_control_of_another_section_opens_that_section() {
    let (mut rt, _) = scene_at("ajustes-sem-conta", SIZE);
    rt.update(|s, _| s.settings.section = crate::screens::settings::Section::Data);
    rt.frame(0.016);
    rt.update(|s, tx| {
        settings_at(
            s,
            tx,
            crate::screens::settings::Section::GitHub,
            "gh-login-copy",
        )
    });
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.find("settings-github").is_some());
    assert_eq!(focused(&rt).as_deref(), Some("gh-login-copy"));
}

#[test]
fn each_program_has_its_mark_in_the_same_slot() {
    use ibid_providers::ProviderKind;
    for (kind, mark) in [
        (ProviderKind::Claude, &crate::icons::CLAUDE),
        (ProviderKind::OpenCode, &crate::icons::OPENCODE),
        (ProviderKind::Cursor, &crate::icons::CURSOR),
        (ProviderKind::Antigravity, &crate::icons::ANTIGRAVITY),
    ] {
        assert_eq!(super::model::mark(kind).name, mark.name, "{kind:?}");
    }
    let (rt, _) = scene_at("ajustes-modelo", SIZE);
    let slots: Vec<[f32; 4]> = ["claude", "opencode", "cursor", "antigravity"]
        .iter()
        .map(|p| el(&rt, &format!("program-{p}-mark")).rect)
        .collect();
    for s in &slots {
        assert_eq!((s[0], s[2], s[3]), (slots[0][0], 16.0, 16.0), "{slots:?}");
    }
}

#[test]
fn the_command_block_shows_its_prompt_and_copies_only_the_command() {
    let (mut rt, _) = scene_at("ajustes-deslogado", SIZE);
    assert_eq!(text_of(&rt, "login-program-prompt"), "$");
    assert_eq!(text_of(&rt, "login-inside-prompt"), "›");
    assert_eq!(
        el(&rt, "login-inside-copy").label.as_deref(),
        Some("Copiar o comando /login")
    );
    let before = el(&rt, "login-inside-copy").rect;
    click(&mut rt, "login-inside-copy");
    assert_eq!(
        crate::testing::copied().last().map(String::as_str),
        Some("/login")
    );
    assert_eq!(text_of(&rt, "login-inside-copy"), "Copiado");
    assert_eq!(el(&rt, "login-inside-copy").rect, before, "no jump");
    let t = crate::theme::theme(false);
    assert_eq!(el(&rt, "login-inside").fill, t.code_bg);
}
