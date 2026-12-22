//! Settings, review round 1: the focus of «Verificar de novo», true warnings, the no-account list,
//! no login strip over Modelo, stale failures, keys per section and the pieces the first tests did
//! not pin down.

use std::sync::mpsc::Receiver;

use ibid_core::ports::HostError;
use rune::{Key, Mods, Runtime};

use crate::app::SIZE;
use crate::nav::{Dest, go};
use crate::scenes::SCENES;
use crate::screens::settings::Section;
use crate::state::{Screen, State};
use crate::testing::{CTRL, chat_state, click, el, press, rt_sized, tab_to, text_of};
use crate::theme::size::MIN_WINDOW;
use crate::theme::theme;
use crate::worker::{Event, Job, JobError, Seq, Setting, Worker};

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

fn scene(name: &str) -> (Runtime<State>, Receiver<(Seq, Job)>) {
    scene_at(name, SIZE)
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn tell(rt: &mut Runtime<State>, ev: Event) {
    rt.update(move |s, tx| crate::events::apply(s, tx, ev));
    rt.frame(0.016);
}

fn on(rt: &mut Runtime<State>, section: Section) {
    rt.update(move |s, _| s.settings.section = section);
    rt.frame(0.016);
}

fn settle(rt: &mut Runtime<State>) {
    for _ in 0..30 {
        rt.frame(0.016);
    }
}

/// Finding 1: Searching again keeps the keyboard on «Verificar de novo», and it stays there when the
/// programs arrive.
#[test]
fn look_again_keeps_the_focus_while_searching_and_after() {
    let (mut rt, jobs) = scene("ajustes-modelo");
    tab_to(&mut rt, "look-again");
    press(&mut rt, Key::Enter, Mods::default());
    rt.frame(0.016);
    assert!(
        jobs.try_iter().any(|(_, j)| j == Job::DetectAgain),
        "searches"
    );
    assert!(rt.find("look-again-ring").is_some(), "the ring");
    assert_eq!(focused(&rt).as_deref(), Some("look-again"));
    press(&mut rt, Key::Enter, Mods::default());
    assert!(
        !jobs.try_iter().any(|(_, j)| j == Job::DetectAgain),
        "one search at a time"
    );
    // The second press waited: one fresh search starts when the first one ends.
    tell(&mut rt, Event::Installed(crate::sample::programs(true)));
    assert!(
        jobs.try_iter().any(|(_, j)| j == Job::DetectAgain),
        "the queued search"
    );
    assert!(rt.find("look-again-ring").is_some(), "still the ring");
    tell(&mut rt, Event::Installed(crate::sample::programs(true)));
    for _ in 0..40 {
        rt.frame(0.016);
    }
    assert_eq!(focused(&rt).as_deref(), Some("look-again"));
    assert!(rt.find("look-again-ring").is_none());
}

/// The owner pressed «Verificar de novo» and saw nothing turn: the answer came in the same frame.
/// The button's own icon turns for at least 600 ms, in the same 28 box, with its name and focus.
#[test]
fn look_again_turns_its_own_icon_for_600_ms_even_with_an_instant_answer() {
    let (mut rt, _) = scene("ajustes-modelo");
    let before = el(&rt, "look-again");
    tab_to(&mut rt, "look-again");
    press(&mut rt, Key::Enter, Mods::default());
    tell(&mut rt, Event::Installed(crate::sample::programs(true)));
    let ring_inside = |rt: &Runtime<State>| {
        let button = el(rt, "look-again").path;
        rt.elements().iter().any(|e| {
            e.key.as_deref() == Some("look-again-ring") && e.path.starts_with(&format!("{button}/"))
        })
    };
    let mut t = 0.032;
    while t < 0.55 {
        assert!(ring_inside(&rt), "the ring on the button at {t:.3} s");
        let now = el(&rt, "look-again");
        assert_eq!(now.rect, before.rect, "the same box");
        assert_eq!(now.label, before.label, "the same name");
        assert!(now.focused, "the focus stays");
        assert!(
            rt.find("look-again-icon").is_none(),
            "the ring in place of the arrow"
        );
        rt.frame(0.016);
        t += 0.016;
    }
    for _ in 0..10 {
        rt.frame(0.016);
    }
    assert!(!ring_inside(&rt), "gone after 600 ms");
    assert!(rt.find("look-again-icon").is_some(), "the arrow is back");
    assert!(el(&rt, "look-again").focused);
}

/// Finding 2: The GitHub warning counts the repositories not read, true for every reason.
#[test]
fn the_github_warning_says_not_read_whatever_the_reason() {
    let (mut rt, _) = scene("ajustes-dados");
    rt.update(|s, _| {
        if let crate::health::HostHealth::Failed { failed, .. } = &mut s.chat.shell.host {
            failed[0].1 = HostError::NotFound;
        }
    });
    rt.frame(0.016);
    assert_eq!(
        el(&rt, "settings-sec-github-attn").label.as_deref(),
        Some("1 repositório não lido")
    );
    rt.update(|s, _| {
        s.lang = crate::i18n::Lang::En;
        if let crate::health::HostHealth::Failed { failed, .. } = &mut s.chat.shell.host {
            let again = failed[0].clone();
            failed.push(again);
        }
    });
    rt.frame(0.016);
    assert_eq!(
        el(&rt, "settings-sec-github-attn").label.as_deref(),
        Some("2 repositories not read")
    );
}

/// Finding 3: Without a `gh` account the cached repositories stay listed with when each was read, under a
/// «Atualizar» that cannot be pressed.
#[test]
fn without_an_account_the_repository_list_stays() {
    let (rt, _) = scene("ajustes-sem-conta");
    assert_eq!(text_of(&rt, "repo-0-name"), crate::sample::REPO);
    assert_eq!(text_of(&rt, "repo-0-meta"), "lido há 12 min");
    assert!(
        el(&rt, "github-read").disabled,
        "the refresh button cannot read"
    );
    assert!(rt.find("gh-login").is_some(), "the command stays");
    assert!(
        rt.find("github-through").is_none(),
        "no account to read through"
    );
}

/// Finding 4: On the settings screen the login strip never offers «Abrir configurações», and over Modelo, which
/// already says it with the commands and its own «Tentar agora», it is not drawn.
#[test]
fn settings_shows_no_login_strip_over_modelo_and_never_open_settings() {
    let (mut rt, _) = scene("ajustes-deslogado");
    assert!(rt.find("banner").is_none(), "Modelo says it already");
    assert_eq!(text_of(&rt, "model-health-retry"), "Tentar agora");
    on(&mut rt, Section::Data);
    assert!(rt.find("banner").is_some(), "another section: the strip");
    assert!(rt.find("banner-settings").is_none(), "already in settings");
    rt.update(|s, tx| go(s, tx, Dest::Chat));
    rt.frame(0.016);
    assert!(
        rt.find("banner-settings").is_some(),
        "in the chat it leads there"
    );
}

/// Finding 6: A failure followed by a later successful save of the same setting is not shown any more; a
/// success followed by a failure is shown and the settings are read again.
#[test]
fn a_later_success_clears_a_model_failure_and_a_later_failure_shows() {
    let saves = |jobs: &Receiver<(Seq, Job)>| -> Vec<Seq> {
        jobs.try_iter()
            .filter(|(_, j)| matches!(j, Job::SaveModel(_)))
            .map(|(s, _)| s)
            .collect()
    };
    let (mut rt, jobs) = scene("ajustes-modelo");
    click(&mut rt, "model-seg-opus");
    click(&mut rt, "model-seg-haiku");
    let q = saves(&jobs);
    tell(
        &mut rt,
        Event::Failed(Some(q[0]), JobError::Setting(Setting::Model)),
    );
    assert!(rt.find("settings-model-failed-row").is_some());
    tell(&mut rt, Event::Saved(q[1], Setting::Model));
    assert!(
        rt.find("settings-model-failed-row").is_none(),
        "the later one was saved"
    );

    let (mut rt, jobs) = scene("ajustes-modelo");
    click(&mut rt, "model-seg-opus");
    click(&mut rt, "model-seg-haiku");
    let q = saves(&jobs);
    tell(&mut rt, Event::Saved(q[0], Setting::Model));
    tell(
        &mut rt,
        Event::Failed(Some(q[1]), JobError::Setting(Setting::Model)),
    );
    assert!(rt.find("settings-model-failed-row").is_some());
    assert!(
        jobs.try_iter().any(|(_, j)| j == Job::Settings),
        "reads the choice again"
    );
}

/// Finding 7: `Ctrl S` saves the guidance only while Instruções is in view; a failed save marks its row.
#[test]
fn ctrl_s_saves_only_on_orientacoes_and_a_failed_save_marks_its_row() {
    let (mut rt, jobs) = scene("ajustes-orientacoes");
    on(&mut rt, Section::Data);
    press(&mut rt, Key::Command('s'), CTRL);
    assert!(
        !jobs
            .try_iter()
            .any(|(_, j)| matches!(j, Job::SaveGuidance(_))),
        "not from Dados"
    );
    on(&mut rt, Section::Guidance);
    press(&mut rt, Key::Command('s'), CTRL);
    assert!(
        jobs.try_iter()
            .any(|(_, j)| matches!(j, Job::SaveGuidance(_)))
    );
    let (mut rt, _) = scene("ajustes-orientacoes-falhou");
    on(&mut rt, Section::Data);
    assert_eq!(
        el(&rt, "settings-sec-guidance-attn").label.as_deref(),
        Some("Instruções não salvas")
    );
    let (rt, _) = scene("ajustes-orientacoes");
    assert!(rt.find("settings-sec-guidance-attn").is_none());
}

/// Finding 8: Esc in the guidance editor goes back to the section's row.
#[test]
fn esc_in_the_guidance_editor_goes_back_to_its_row() {
    let (mut rt, _) = scene("ajustes-orientacoes");
    click(&mut rt, "guidance-field");
    press(&mut rt, Key::Escape, Mods::default());
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("settings-sec-guidance"));
}

/// Finding 10: The toggle follows the provider's own order, and each option is named in full.
#[test]
fn the_toggle_follows_the_providers_order_with_the_full_name_as_help() {
    let (rt, _) = scene("ajustes-modelo");
    let order: Vec<String> = rt
        .elements()
        .into_iter()
        .filter_map(|e| e.key)
        .filter(|k| k.starts_with("model-seg-"))
        .map(|k| k.trim_start_matches("model-seg-").to_owned())
        .collect();
    let want = ibid_providers::known_models(ibid_providers::ProviderKind::Claude).unwrap();
    assert_eq!(order, want);
    // The option is named in full; its help shows only while the label is cut (`help_when_truncated`).
    assert_eq!(el(&rt, "model-seg-opus").label.as_deref(), Some("Opus"));
    let label = el(&rt, "model-label-opus");
    assert!(!label.text_cut && label.help.is_none(), "uncut: no tooltip");
}

/// C11: with no program to use, one sentence says the notes wait, not two.
#[test]
fn no_program_says_the_notes_wait_once() {
    let (rt, _) = scene("ajustes-nenhum-programa");
    assert!(rt.find("programs-none-tag").is_some());
    assert!(
        rt.find("model-health-text").is_none(),
        "the same sentence twice"
    );
}

/// Finding 13: The pieces the first tests left loose.
#[test]
fn modelo_warns_when_no_program_can_be_used() {
    let (rt, _) = scene("ajustes-nenhum-programa");
    assert_eq!(
        el(&rt, "settings-sec-model-attn").label.as_deref(),
        Some("Nenhum instalado")
    );
    let (rt, _) = scene("ajustes-modelo");
    assert!(rt.find("settings-sec-model-attn").is_none());
    // Logged out: the notes are not being organized either (C12).
    let (rt, _) = scene("ajustes-deslogado");
    assert_eq!(
        el(&rt, "settings-sec-model-attn").label.as_deref(),
        Some("Sem login")
    );
}

#[test]
fn the_chosen_tab_has_the_surface_and_the_hairline_below_960() {
    let (mut rt, _) = scene_at("ajustes-github", MIN_WINDOW);
    settle(&mut rt);
    let t = theme(false);
    let on = el(&rt, "settings-sec-github");
    assert_eq!(on.fill, t.surface);
    assert_eq!(on.border_color, Some(t.border));
    assert_ne!(el(&rt, "settings-sec-model").fill, t.surface);
}

#[test]
fn tab_enters_the_list_on_the_chosen_row() {
    let (mut rt, _) = scene("ajustes-github");
    for _ in 0..60 {
        press(&mut rt, Key::Tab, Mods::default());
        if let Some(k) = focused(&rt).filter(|k| k.starts_with("settings-sec-")) {
            assert_eq!(k, "settings-sec-github", "the first row Tab reaches");
            return;
        }
    }
    panic!("Tab never reached the list");
}

#[test]
fn a_program_that_cannot_be_chosen_has_a_muted_mark() {
    let (rt, _) = scene("ajustes-modelo");
    let t = theme(false);
    assert_eq!(
        el(&rt, "program-antigravity-mark").text_color,
        Some(t.text_muted)
    );
    assert_eq!(el(&rt, "program-claude-mark").text_color, Some(t.text));
}

#[test]
fn a_repository_that_failed_has_the_warning_in_the_danger_tone() {
    let (rt, _) = scene("ajustes-github");
    let t = theme(false);
    assert_eq!(el(&rt, "repo-3-icon").text_color, Some(t.danger_text));
    assert_eq!(el(&rt, "repo-0-icon").text_color, Some(t.text_muted));
}

#[test]
fn the_empty_guidance_and_the_folder_error_speak_in_the_danger_tone() {
    let t = theme(false);
    let (mut rt, _) = scene("ajustes-orientacoes");
    rt.update(|s, _| s.settings.guidance.field = rune::TextEdit::new("  "));
    rt.frame(0.016);
    assert_eq!(el(&rt, "guidance-status").text_color, Some(t.danger_text));
    let (mut rt, _) = scene("ajustes-dados");
    rt.update(|s, _| s.folder_failed = true);
    rt.frame(0.016);
    assert_eq!(el(&rt, "data-folder-error").text_color, Some(t.danger_text));
}

#[test]
fn the_prompt_is_not_read_by_the_screen_reader() {
    let (rt, _) = scene("ajustes-deslogado");
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains("claude"), "the command is heard");
    for glyph in ["\"$\"", "\"›\""] {
        assert!(!tree.contains(glyph), "{glyph} heard");
    }
    assert!(rt.find("login-program-prompt").is_some(), "but drawn");
}

#[test]
fn the_first_run_link_opens_modelo() {
    let (mut rt, _) = scene("primeira-abertura");
    rt.update(|s, _| s.settings.section = Section::GitHub);
    click(&mut rt, "first-run-settings");
    assert!(matches!(rt.state.screen, Screen::Settings(_)));
    assert_eq!(rt.state.settings.section, Section::Model);
}

/// Finding 14: A GitHub sentence with a command shows its block in the sidebar, with the shell prompt.
#[test]
fn a_failed_repository_offers_its_command_to_copy() {
    use ibid_core::ports::HostError;
    let (mut rt, _) = scene("ajustes-github");
    rt.update(|s, _| {
        if let crate::health::HostHealth::Failed { failed, .. } = &mut s.chat.shell.host {
            failed[0].1 = HostError::CannotRun;
        }
    });
    settle(&mut rt);
    assert_eq!(text_of(&rt, "repo-3-cmd-0-text"), "gh --version");
    assert_eq!(text_of(&rt, "repo-3-cmd-0-prompt"), "$");
    // `gh`'s own backticks are its text, not a command.
    rt.update(|s, _| {
        if let crate::health::HostHealth::Failed { failed, .. } = &mut s.chat.shell.host {
            failed[0].1 = HostError::Failed("não deu para ler `config.yml`".into());
        }
    });
    settle(&mut rt);
    assert!(text_of(&rt, "repo-3-why").contains("`config.yml`"));
    assert_eq!(text_of(&rt, "repo-3-cmd-0-text"), "gh auth status");
}

/// C5b: «Salvar» becoming «Tentar de novo» and the failure line wrapping never move or resize
/// anything: the bar keeps its height, the section ends at the same y, the button its width.
#[test]
fn the_guidance_bar_keeps_its_size_through_every_status() {
    use crate::state::GuidanceStatus as G;
    for size in [crate::app::SIZE, MIN_WINDOW] {
        let mut seen: Vec<(String, [f32; 4], f32)> = Vec::new();
        for (name, status) in [
            ("same", G::Same),
            ("changed", G::Changed),
            ("saved now", G::SavedNow),
            ("not saved", G::NotSaved),
        ] {
            let (mut rt, _) = scene_at("ajustes-orientacoes-guardado", size);
            rt.update(move |s, _| s.settings.guidance.status = status.clone());
            settle(&mut rt);
            seen.push((
                name.into(),
                el(&rt, "guidance-bar").rect,
                el(&rt, "guidance-save").rect[2],
            ));
        }
        for (name, bar, w) in &seen[1..] {
            assert_eq!(bar[1..2], seen[0].1[1..2], "{size:?} {name}: bar y");
            assert_eq!(bar[3], seen[0].1[3], "{size:?} {name}: bar height");
            assert_eq!(*w, seen[0].2, "{size:?} {name}: save width");
        }
    }
}
