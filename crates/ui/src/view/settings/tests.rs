//! Settings, the model menu and the first run, checked without a window.

use std::sync::mpsc::Receiver;

use ibid_core::prompt::DEFAULT_GUIDANCE;
use rune::{Key, Mods, Runtime};

use crate::i18n::Lang;
use crate::nav::{Dest, go};
use crate::scenes::SCENES;
use crate::screens::settings::{MenuFrom, Section};
use crate::state::{GuidanceStatus, Screen, State};
use crate::testing::{CTRL, chat_state, click, el, press, rt_sized, text_of, typ};
use crate::theme::theme;
use crate::worker::{Event, Job, JobError, Seq, Setting, Worker};

/// Tall enough for the four sections to fit without scrolling (the cut at 720 and 1280 is checked
/// in `boards_test`).
const TALL: (f32, f32) = (1280.0, 2000.0);

/// Scene `name`, with a stalled worker that only records the requests.
fn scene(name: &str) -> (Runtime<State>, Receiver<(Seq, Job)>) {
    let (_, apply) = SCENES
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no scene «{name}»"));
    let mut s = chat_state(Default::default());
    apply(&mut s);
    let (worker, jobs) = Worker::idle();
    s.worker = Some(worker);
    (rt_sized(s, TALL, false), jobs)
}

/// Settings on Instruções with ibid's own text, as read.
fn guidance() -> (Runtime<State>, Receiver<(Seq, Job)>) {
    let (mut rt, jobs) = scene("ajustes-modelo");
    rt.update(|s, _| s.settings.section = Section::Guidance);
    rt.frame(0.016);
    (rt, jobs)
}

/// Frames enough for a fill to finish its transition.
fn settle_fills(rt: &mut Runtime<State>) {
    for _ in 0..30 {
        rt.frame(0.016);
    }
}

fn jobs(inbox: &Receiver<(Seq, Job)>) -> Vec<(Seq, Job)> {
    inbox.try_iter().collect()
}

fn tell(rt: &mut Runtime<State>, ev: Event) {
    rt.update(move |s, tx| crate::events::apply(s, tx, ev));
    rt.frame(0.016);
}

fn field_text(rt: &Runtime<State>) -> String {
    rt.state.settings.guidance.field.text.clone()
}

/// Puts focus on the guidance and writes `s` at the end.
fn write_guidance(rt: &mut Runtime<State>, s: &str) {
    click(rt, "guidance-field");
    press(rt, Key::End, CTRL);
    typ(rt, s);
}

#[test]
fn board_ajustes_01() {
    for (name, key) in [
        ("ajustes-modelo", "settings-model"),
        ("ajustes-orientacoes", "settings-guidance"),
        ("ajustes-github", "settings-github"),
        ("ajustes-dados", "settings-data"),
    ] {
        let (rt, _) = scene(name);
        assert!(rt.find(key).is_some(), "no «{key}» in {name}");
        assert_eq!(text_of(&rt, "settings-title"), "Configurações");
        // No primary button besides «Enviar» and «Salvar» with an unsaved change.
        let primary = theme(false).primary;
        let strong: Vec<String> = rt
            .elements()
            .into_iter()
            .filter(|e| e.role == "button" && e.fill == primary)
            .filter_map(|e| e.key)
            .filter(|k| k != "send" && k != "guidance-save")
            .collect();
        assert!(strong.is_empty(), "{strong:?}");
        // The sidebar marks «Configurações».
        assert_eq!(
            el(&rt, "nav-settings").fill,
            theme(false).tint_selected,
            "the open row"
        );
    }
    let (rt, _) = scene("ajustes-modelo");
    assert_eq!(
        text_of(&rt, "program-claude-meta"),
        "instalado · 2.1.4 (Claude Code)"
    );
    assert_eq!(crate::testing::checked(&rt), ["Claude Code", "Sonnet"]);
    let (rt, _) = scene("ajustes-github");
    assert_eq!(el(&rt, "github-through-k").rect[2], 128.0, "the 128 label");
    let (rt, _) = scene("ajustes-dados");
    assert_eq!(text_of(&rt, "data-size-value"), "48 MB");
    assert_eq!(text_of(&rt, "data-file-path"), crate::sample::DB_PATH);
}

#[test]
fn a_missing_program_cannot_be_chosen() {
    let (mut rt, inbox) = scene("ajustes-modelo");
    let missing = el(&rt, "program-antigravity");
    assert!(missing.disabled && !missing.focusable);
    click(&mut rt, "program-antigravity");
    assert!(
        !jobs(&inbox)
            .iter()
            .any(|(_, j)| matches!(j, Job::SaveProvider(_))),
        "nothing saved"
    );
}

/// A program whose models depend on the account: chosen with «Automático», and its hundreds of
/// models open in the menu, which the field filters.
#[test]
fn a_program_with_many_models_filters_them_in_the_menu() {
    let (mut rt, inbox) = scene("ajustes-modelo");
    click(&mut rt, "program-cursor");
    assert!(
        jobs(&inbox)
            .iter()
            .any(|(_, j)| *j == Job::SaveProvider("cursor".into()))
    );
    assert_eq!(text_of(&rt, "settings-model-button"), "Automático");
    click(&mut rt, "settings-model-button");
    assert_eq!(rt.state.settings.model_menu, Some(MenuFrom::Settings));
    assert!(rt.find("model-opt-auto-current").is_some());
    assert_eq!(
        text_of(&rt, "model-menu-more"),
        "Mais 61: escreva para filtrar."
    );
    assert!(el(&rt, "model-filter").focused);
    typ(&mut rt, "5.117");
    rt.frame(0.016);
    assert!(rt.find("model-menu-more").is_none());
    press(&mut rt, Key::Enter, Mods::default());
    assert_eq!(rt.state.settings.model_menu, None);
    assert!(
        jobs(&inbox)
            .iter()
            .any(|(_, j)| *j == Job::SaveModel("gpt-5.117-codex-high-fast".into()))
    );
    // Nothing matches: said, and Enter chooses nothing.
    click(&mut rt, "settings-model-button");
    typ(&mut rt, "água");
    rt.frame(0.016);
    assert!(rt.find("model-menu-none").is_some());
    press(&mut rt, Key::Enter, Mods::default());
    assert!(
        jobs(&inbox)
            .iter()
            .all(|(_, j)| !matches!(j, Job::SaveModel(_)))
    );
}

/// The menu opened before the programs were looked up: it asks for the list and says it waits.
#[test]
fn the_menu_asks_for_the_models_it_does_not_have() {
    let (mut rt, inbox) = scene("modelo-menu");
    rt.update(|s, _| {
        s.settings.model_menu = None;
        s.settings.installed = None;
        s.settings.data.as_mut().unwrap().provider = Some("opencode".into());
        s.settings.data.as_mut().unwrap().model = Some("auto".into());
    });
    rt.frame(0.016);
    click(&mut rt, "model-button");
    assert!(jobs(&inbox).iter().any(|(_, j)| *j == Job::Detect));
    assert!(rt.find("model-menu-looking").is_some());
    tell(&mut rt, Event::Installed(crate::sample::programs(true)));
    assert!(rt.find("model-opt-opencode/big-pickle").is_some());
}

#[test]
fn choosing_a_program_saves_it_and_the_default_model_when_none_is_saved() {
    let (mut rt, inbox) = scene("ajustes-nenhum-programa");
    rt.update(|s, _| s.settings.installed = Some(crate::sample::programs(true)));
    rt.frame(0.016);
    click(&mut rt, "program-claude");
    let saves = |inbox: &Receiver<(Seq, Job)>| -> Vec<(Seq, Job)> {
        jobs(inbox)
            .into_iter()
            .filter(|(_, j)| matches!(j, Job::SaveProvider(_) | Job::SaveModel(_)))
            .collect()
    };
    let got = saves(&inbox);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].1, Job::SaveProvider("claude".into()));
    assert!(
        crate::testing::checked(&rt).contains(&"Sonnet".to_owned()),
        "the toggle, on Sonnet: {:?}",
        crate::testing::checked(&rt)
    );
    // The model, after the program was saved.
    tell(&mut rt, Event::Saved(got[0].0, Setting::Provider));
    let got: Vec<Job> = saves(&inbox).into_iter().map(|(_, j)| j).collect();
    assert_eq!(got, [Job::SaveModel("sonnet".into())]);
}

#[test]
fn choosing_a_model_in_settings_and_in_the_field_shows_the_same_current() {
    let (mut rt, inbox) = scene("ajustes-modelo");
    let surface = theme(false).surface;
    assert_eq!(el(&rt, "model-seg-sonnet").fill, surface, "current: Sonnet");
    click(&mut rt, "model-seg-opus");
    settle_fills(&mut rt);
    assert!(
        jobs(&inbox)
            .iter()
            .any(|(_, j)| *j == Job::SaveModel("opus".into()))
    );
    assert_eq!(el(&rt, "model-seg-opus").fill, surface);
    assert_eq!(crate::testing::checked(&rt), ["Claude Code", "Opus"]);
    // The compose field (in the chat; settings do not have it) says the same.
    rt.update(|s, tx| go(s, tx, Dest::Chat));
    rt.frame(0.016);
    assert_eq!(
        text_of(&rt, "model-button"),
        "Opus",
        "the field says the same"
    );
    click(&mut rt, "model-button");
    assert_eq!(rt.state.settings.model_menu, Some(MenuFrom::Field));
    assert!(rt.find("model-opt-opus-current").is_some());
    assert!(rt.find("model-opt-sonnet-current").is_none());
    // Chosen in the field, settings say the same.
    click(&mut rt, "model-opt-haiku");
    rt.update(|s, tx| go(s, tx, Dest::Settings));
    settle_fills(&mut rt);
    assert_eq!(el(&rt, "model-seg-haiku").fill, surface);
    assert_eq!(crate::testing::checked(&rt), ["Claude Code", "Haiku"]);
}

#[test]
fn a_model_the_store_did_not_keep_goes_back_and_is_said_in_settings_not_in_the_field() {
    let (mut rt, inbox) = scene("ajustes-modelo");
    click(&mut rt, "model-seg-opus");
    let seq = jobs(&inbox)
        .into_iter()
        .find(|(_, j)| *j == Job::SaveModel("opus".into()))
        .map(|(s, _)| s)
        .unwrap();
    tell(
        &mut rt,
        Event::Failed(Some(seq), JobError::Setting(Setting::Model)),
    );
    assert_eq!(
        rt.state.chat.composer.send_error, None,
        "nothing in the field"
    );
    assert!(rt.find("settings-model-failed-row").is_some());
    assert!(
        jobs(&inbox).iter().any(|(_, j)| *j == Job::Settings),
        "reads again what is saved"
    );
}

#[test]
fn guidance_save_states() {
    let (mut rt, inbox) = guidance();
    assert_eq!(field_text(&rt), DEFAULT_GUIDANCE);
    assert!(rt.find("guidance-status").is_none(), "same: nothing");
    assert!(el(&rt, "guidance-save").disabled, "nothing to save");
    write_guidance(&mut rt, "\nmigração não é só trocar");
    assert_eq!(text_of(&rt, "guidance-status"), "Alterações não salvas");
    assert!(!el(&rt, "guidance-save").disabled);
    click(&mut rt, "guidance-save");
    let (seq, job) = jobs(&inbox).pop().expect("the request");
    assert_eq!(
        job,
        Job::SaveGuidance(Some(format!(
            "{DEFAULT_GUIDANCE}\nmigração não é só trocar"
        )))
    );
    assert_eq!(text_of(&rt, "guidance-status"), "Salvando…");
    // One request at a time: the button spins and takes no press.
    assert!(
        rt.find("guidance-save-spin").is_some(),
        "one request at a time"
    );
    click(&mut rt, "guidance-save");
    assert!(jobs(&inbox).is_empty(), "one request at a time");
    tell(&mut rt, Event::Saved(seq, Setting::Guidance));
    assert_eq!(
        text_of(&rt, "guidance-status"),
        "Salvo. Vale a partir da próxima nota."
    );
    assert!(el(&rt, "guidance-save").disabled, "same as the saved one");
    // Not saved: the label, the why and «Tentar de novo»; the text stays.
    write_guidance(&mut rt, " ação");
    click(&mut rt, "guidance-save");
    let (seq, _) = jobs(&inbox).pop().expect("the request");
    tell(
        &mut rt,
        Event::Failed(Some(seq), JobError::Setting(Setting::Guidance)),
    );
    assert_eq!(rt.state.settings.guidance.status, GuidanceStatus::NotSaved);
    assert_eq!(text_of(&rt, "guidance-not-saved"), "Não salvo");
    assert_eq!(text_of(&rt, "guidance-save"), "Tentar de novo");
    assert!(field_text(&rt).ends_with(" ação"), "the text stays");
    assert_eq!(
        rt.state.chat.composer.send_error, None,
        "nothing in the field"
    );
    // Empty: the sentence, and nothing to save.
    rt.update(|s, _| s.settings.guidance.field = rune::TextEdit::new("   "));
    rt.frame(0.016);
    assert_eq!(
        text_of(&rt, "guidance-status"),
        "As instruções não podem ficar vazias. Para voltar ao texto original, use Voltar ao texto padrão."
    );
    assert!(el(&rt, "guidance-save").disabled);
}

#[test]
fn restore_default_fills_the_field_and_does_not_save() {
    // The saved text is not ibid's: «não guarda» means something.
    let (mut rt, inbox) = scene("ajustes-orientacoes-guardado");
    assert_ne!(
        rt.state.settings.guidance.saved.as_deref(),
        Some(DEFAULT_GUIDANCE)
    );
    assert_eq!(el(&rt, "guidance-restore").role, "button");
    click(&mut rt, "guidance-restore");
    assert_eq!(field_text(&rt), DEFAULT_GUIDANCE);
    assert!(rt.find("guidance-restore").is_none(), "already the default");
    assert!(
        !jobs(&inbox)
            .iter()
            .any(|(_, j)| matches!(j, Job::SaveGuidance(_))),
        "does not save"
    );
    assert_eq!(rt.state.settings.guidance.status, GuidanceStatus::Changed);
    assert_eq!(text_of(&rt, "guidance-status"), "Alterações não salvas");
}

#[test]
fn ctrl_s_saves_only_on_the_settings_screen() {
    let (mut rt, inbox) = scene("ajustes-orientacoes");
    press(&mut rt, Key::Command('s'), CTRL);
    assert!(
        jobs(&inbox)
            .iter()
            .any(|(_, j)| matches!(j, Job::SaveGuidance(Some(_))))
    );
    rt.update(|s, tx| go(s, tx, Dest::Chat));
    rt.frame(0.016);
    rt.update(|s, _| s.settings.guidance.status = GuidanceStatus::Changed);
    press(&mut rt, Key::Command('s'), CTRL);
    assert!(
        !jobs(&inbox)
            .iter()
            .any(|(_, j)| matches!(j, Job::SaveGuidance(_))),
        "in the chat, nothing"
    );
}

#[test]
fn the_guidance_text_survives_leaving_the_screen() {
    let (mut rt, _inbox) = guidance();
    write_guidance(&mut rt, "\nmigração");
    rt.update(|s, tx| go(s, tx, Dest::Chat));
    rt.frame(0.016);
    assert!(rt.find("guidance-field").is_none());
    rt.update(|s, tx| go(s, tx, Dest::Settings));
    rt.frame(0.016);
    // What the database has arrives again and does not erase the change.
    let mut data = rt.state.settings.data.clone().unwrap();
    data.guidance = None;
    let asked = match &rt.state.screen {
        Screen::Settings(p) => p.asked.expect("asked"),
        _ => panic!("in settings"),
    };
    tell(&mut rt, Event::Settings(asked, Box::new(data)));
    assert!(field_text(&rt).ends_with("\nmigração"));
    assert_eq!(text_of(&rt, "guidance-status"), "Alterações não salvas");
}

#[test]
fn a_stale_failed_settings_read_says_nothing_in_the_field() {
    let (mut rt, inbox) = scene("padrao");
    rt.update(|s, tx| go(s, tx, Dest::Settings));
    rt.frame(0.016);
    let seq = jobs(&inbox)
        .into_iter()
        .find(|(_, j)| *j == Job::Settings)
        .map(|(s, _)| s)
        .expect("asked for the settings");
    rt.update(|s, tx| go(s, tx, Dest::Chat));
    rt.frame(0.016);
    let busy = JobError::Store(ibid_core::ports::StoreError::Backend("ocupado".into()));
    tell(&mut rt, Event::Failed(Some(seq), busy));
    assert_eq!(rt.state.chat.composer.send_error, None);
    // On screen, the failure of its request says «Não feito» with «Tentar de novo».
    rt.update(|s, tx| go(s, tx, Dest::Settings));
    rt.frame(0.016);
    let seq = jobs(&inbox)
        .into_iter()
        .filter(|(_, j)| *j == Job::Settings)
        .map(|(s, _)| s)
        .next_back()
        .expect("asked again");
    let busy = JobError::Store(ibid_core::ports::StoreError::Backend("ocupado".into()));
    tell(&mut rt, Event::Failed(Some(seq), busy));
    assert!(rt.find("settings-error-row").is_some());
    assert_eq!(rt.state.chat.composer.send_error, None);
}

#[test]
fn opening_settings_looks_for_the_programs_once_and_look_again_looks_again() {
    let (mut rt, inbox) = scene("padrao");
    rt.update(|s, tx| go(s, tx, Dest::Settings));
    rt.frame(0.016);
    let asked = jobs(&inbox);
    assert!(asked.iter().any(|(_, j)| *j == Job::Detect));
    assert_eq!(
        text_of(&rt, "programs-looking"),
        "Procurando os programas instalados"
    );
    let seq = asked
        .iter()
        .find(|(_, j)| *j == Job::Settings)
        .map(|(s, _)| *s)
        .expect("asked for the settings");
    tell(&mut rt, Event::Settings(seq, Box::default()));
    tell(&mut rt, Event::Installed(crate::sample::programs(true)));
    assert!(rt.find("programs-looking").is_none());
    assert!(rt.find("program-claude").is_some());
    // What acts is a bordered button, never a link (C6).
    assert_eq!(el(&rt, "look-again").role, "button");
    click(&mut rt, "look-again");
    assert!(
        jobs(&inbox).iter().any(|(_, j)| *j == Job::DetectAgain),
        "a press searches again, without the shared answers"
    );
    assert!(rt.find("look-again-ring").is_some(), "searching");
}

/// A press while a search already runs is not lost: one fresh search follows the running one, and
/// more presses in between do not pile up.
#[test]
fn a_press_while_a_search_runs_queues_one_fresh_search_for_when_it_ends() {
    let (mut rt, inbox) = scene("padrao");
    rt.update(|s, tx| go(s, tx, Dest::Settings));
    rt.frame(0.016);
    let asked = jobs(&inbox);
    assert!(asked.iter().any(|(_, j)| *j == Job::Detect));
    let seq = asked
        .iter()
        .find(|(_, j)| *j == Job::Settings)
        .map(|(s, _)| *s)
        .expect("asked for the settings");
    tell(&mut rt, Event::Settings(seq, Box::default()));
    for _ in 0..3 {
        rt.update(|s, _| crate::screens::settings::look_again(s));
    }
    assert!(
        jobs(&inbox).iter().all(|(_, j)| *j != Job::DetectAgain),
        "nothing runs on top of the running search"
    );
    tell(&mut rt, Event::Installed(crate::sample::programs(true)));
    let after: Vec<_> = jobs(&inbox)
        .into_iter()
        .filter(|(_, j)| *j == Job::DetectAgain)
        .collect();
    assert_eq!(after.len(), 1, "one real re-check follows");
    assert!(rt.find("look-again-ring").is_some(), "still searching");
    tell(&mut rt, Event::Installed(crate::sample::programs(true)));
    assert!(
        jobs(&inbox).iter().all(|(_, j)| *j != Job::DetectAgain),
        "and only one"
    );
}

#[test]
fn github_section_states() {
    // Read: each repository and when.
    let (mut rt, inbox) = scene("ajustes-github");
    assert_eq!(text_of(&rt, "repo-0-name"), crate::sample::REPO);
    assert_eq!(text_of(&rt, "repo-0-meta"), "lido há 12 min");
    assert!(
        text_of(&rt, "repo-3-meta").starts_with("não respondeu às "),
        "{}",
        text_of(&rt, "repo-3-meta")
    );
    assert!(text_of(&rt, "repo-3-meta").contains(" · lido às "));
    click(&mut rt, "github-read");
    assert!(jobs(&inbox).iter().any(|(_, j)| *j == Job::ReadHost));
    // Without gh.
    let (mut rt, inbox) = scene("ajustes-sem-gh");
    assert_eq!(text_of(&rt, "github-state-tag"), "gh não instalado");
    assert!(text_of(&rt, "github-state-text").starts_with("O programa gh não está instalado."));
    click(&mut rt, "github-look-again");
    assert!(jobs(&inbox).iter().any(|(_, j)| *j == Job::ReadHost));
    // Without an account: the login command in a block to copy.
    let (rt, _) = scene("ajustes-sem-conta");
    assert_eq!(text_of(&rt, "github-state-tag"), "gh sem login");
    assert_eq!(text_of(&rt, "gh-login-text"), "gh auth login");
    // No repository linked.
    let (mut rt, _) = scene("ajustes-github");
    rt.update(|s, _| s.settings.data.as_mut().unwrap().repos.clear());
    rt.frame(0.016);
    assert_eq!(
        text_of(&rt, "github-none"),
        "Nenhum repositório vinculado. Para vincular, abra um projeto e escolha «Vincular repositório do GitHub»."
    );
    // 8d: three repositories in three states — reading, never read and one that failed.
    let (mut rt, _) = scene("ajustes-github");
    rt.update(|s, _| {
        let d = s.settings.data.as_mut().unwrap();
        d.repos[1].1 = None;
        s.chat.shell.host = crate::health::HostHealth::Reading;
    });
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "repo-0-meta"), "lendo");
    let (mut rt, _) = scene("ajustes-github");
    rt.update(|s, _| s.settings.data.as_mut().unwrap().repos[1].1 = None);
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "repo-0-meta"), "lido há 12 min");
    assert_eq!(text_of(&rt, "repo-1-meta"), "ainda não lido");
    assert!(text_of(&rt, "repo-3-meta").starts_with("não respondeu às "));
}

/// A repository that failed carries the whole instruction in its own row: the sidebar footer
/// shows a clipped copy, so this row is where the full sentence always is.
#[test]
fn a_failed_repository_row_carries_the_whole_sentence() {
    let (rt, _) = scene("ajustes-github");
    let why = text_of(&rt, "repo-3-why");
    assert!(why.starts_with("Não foi possível ler "), "{why}");
    assert!(why.ends_with('.'), "{why}");
    assert!(rt.find("repo-0-why").is_none(), "only failed rows have it");
    let (name, meta, why) = (
        el(&rt, "repo-3-name"),
        el(&rt, "repo-3-meta"),
        el(&rt, "repo-3-why"),
    );
    assert!(
        why.rect[1] >= meta.rect[1] + meta.rect[3] - 0.5,
        "under the meta line"
    );
    assert_eq!(why.rect[0], name.rect[0], "aligned with the name");
}

/// Only the network and the delay «não responderam»: the other reasons say «não lido às …».
#[test]
fn a_failed_repository_says_not_read_unless_github_did_not_respond() {
    use ibid_core::ports::HostError;
    for (e, responded) in [
        (HostError::Timeout, false),
        (HostError::Offline, false),
        (
            HostError::Renamed {
                now: "cooperativa-sul/novo".into(),
            },
            true,
        ),
        (HostError::NotFound, true),
        (HostError::RateLimited, true),
        (HostError::BadResponse, true),
        (HostError::CannotRun, true),
    ] {
        let (mut rt, _) = scene("ajustes-github");
        let err = e.clone();
        rt.update(move |s, _| {
            if let crate::health::HostHealth::Failed { failed, .. } = &mut s.chat.shell.host {
                failed[0].1 = err;
            }
        });
        rt.frame(0.016);
        let meta = text_of(&rt, "repo-3-meta");
        let want = if responded {
            "não lido às "
        } else {
            "não respondeu às "
        };
        assert!(meta.starts_with(want), "{e:?}: {meta}");
        assert!(meta.contains(" · lido às "), "{e:?}: {meta}");
    }
}

#[test]
fn the_command_block_copies_says_copied_for_two_seconds_and_keeps_its_size() {
    let (mut rt, _) = scene("ajustes-sem-conta");
    let before = el(&rt, "gh-login").rect;
    let button = el(&rt, "gh-login-copy").rect;
    assert_eq!(
        el(&rt, "gh-login-copy").label.as_deref(),
        Some("Copiar o comando gh auth login")
    );
    assert_eq!(text_of(&rt, "gh-login-copy"), "Copiar");
    let _ = rt.take_announcements();
    click(&mut rt, "gh-login-copy");
    assert_eq!(
        crate::testing::copied().last().map(String::as_str),
        Some("gh auth login")
    );
    assert_eq!(text_of(&rt, "gh-login-copy"), "Copiado");
    assert_eq!(
        el(&rt, "gh-login").rect,
        before,
        "the block does not change size"
    );
    assert_eq!(el(&rt, "gh-login-copy").rect, button);
    assert!(
        rt.take_announcements().iter().any(|(t, _)| t == "Copiado"),
        "the screen reader hears it"
    );
    for _ in 0..150 {
        rt.frame(0.016);
    }
    assert_eq!(text_of(&rt, "gh-login-copy"), "Copiar", "after 2 s");
}

#[test]
fn the_model_menu_says_the_change_waits_for_the_next_note() {
    let (rt, _) = scene("modelo-menu-organizando");
    assert_eq!(
        text_of(&rt, "model-menu-note"),
        "A troca vale para a próxima nota. A que está sendo organizada continua com Sonnet."
    );
    assert!(
        el(&rt, "model-opt-sonnet").focused,
        "focus on the current one"
    );
    assert!(rt.find("model-menu-settings").is_some());
    // With no note being organized, without the note.
    let (rt, _) = scene("modelo-menu");
    assert!(rt.find("model-menu-note").is_none());
}

#[test]
fn the_model_menu_walks_with_the_arrows_and_esc_goes_back_to_the_button() {
    let (mut rt, inbox) = scene("modelo-menu");
    assert!(el(&rt, "model-opt-sonnet").focused);
    press(&mut rt, Key::Up, Mods::default());
    assert!(el(&rt, "model-opt-haiku").focused);
    press(&mut rt, Key::Enter, Mods::default());
    assert!(
        jobs(&inbox)
            .iter()
            .any(|(_, j)| *j == Job::SaveModel("haiku".into()))
    );
    click(&mut rt, "model-button");
    press(&mut rt, Key::Escape, Mods::default());
    assert_eq!(rt.state.settings.model_menu, None);
    assert!(
        el(&rt, "model-button").focused,
        "focus goes back to the button"
    );
}

#[test]
fn with_no_program_the_field_offers_to_choose_one() {
    let (mut rt, _) = scene("modelo-sem-programa");
    assert_eq!(text_of(&rt, "model-button"), "Escolher modelo");
    assert_eq!(
        text_of(&rt, "model-menu-note"),
        "Nenhum programa de modelo configurado. As notas são salvas, mas não organizadas."
    );
    assert!(rt.find("model-menu-program").is_none());
    click(&mut rt, "model-menu-settings");
    assert!(matches!(rt.state.screen, Screen::Settings(_)));
    assert_eq!(rt.state.settings.model_menu, None);
}

#[test]
fn board_11_first_run_chosen() {
    let (mut rt, inbox) = scene("primeira-abertura");
    assert_eq!(text_of(&rt, "first-run-tag"), "Primeiro uso");
    assert_eq!(
        text_of(&rt, "first-run-text"),
        "As notas vão ser organizadas pelo Claude Code, com o modelo Sonnet."
    );
    assert!(
        rt.find("empty").is_some() || rt.find("empty-title").is_some(),
        "the empty chat below"
    );
    // The field accepts a note.
    click(&mut rt, "field");
    typ(&mut rt, "migração não é só trocar");
    press(&mut rt, Key::Enter, Mods::default());
    assert!(
        jobs(&inbox)
            .iter()
            .any(|(_, j)| matches!(j, Job::Send { .. }))
    );
    click(&mut rt, "first-run-settings");
    assert!(matches!(rt.state.screen, Screen::Settings(_)));
}

#[test]
fn board_11_first_run_none_installed() {
    let (mut rt, inbox) = scene("primeira-abertura-nenhum");
    assert_eq!(
        text_of(&rt, "first-run-text"),
        "Nenhum programa de modelo está instalado. As notas são salvas, mas só são organizadas depois que um for instalado."
    );
    assert_eq!(el(&rt, "first-run-tag").fill, theme(false).warn_bg);
    click(&mut rt, "first-run-again");
    assert!(jobs(&inbox).iter().any(|(_, j)| *j == Job::FirstRun));
    click(&mut rt, "field");
    typ(&mut rt, "ação");
    press(&mut rt, Key::Enter, Mods::default());
    assert!(
        jobs(&inbox)
            .iter()
            .any(|(_, j)| matches!(j, Job::Send { .. }))
    );
}

#[test]
fn the_first_chat_load_asks_the_settings_and_the_first_run_once() {
    let (mut rt, inbox) = scene("padrao");
    let chat = Box::new(crate::sample::board_01().chat());
    tell(&mut rt, Event::Loaded(chat));
    let got: Vec<Job> = jobs(&inbox).into_iter().map(|(_, j)| j).collect();
    assert!(got.contains(&Job::Settings) && got.contains(&Job::FirstRun));
    let chat = Box::new(crate::sample::board_01().chat());
    tell(&mut rt, Event::Loaded(chat));
    assert!(
        !jobs(&inbox).iter().any(|(_, j)| *j == Job::FirstRun),
        "once"
    );
}

#[test]
fn every_new_state_reads_in_english_too() {
    let (mut rt, _) = scene("ajustes-modelo");
    rt.update(|s, _| s.lang = Lang::En);
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "settings-title"), "Settings");
    assert_eq!(
        text_of(&rt, "program-claude-meta"),
        "installed · 2.1.4 (Claude Code)"
    );
    assert_eq!(text_of(&rt, "settings-model-label"), "Claude Code model");
    assert_eq!(text_of(&rt, "settings-keys-0"), "sections");
    rt.update(|s, _| s.settings.section = Section::GitHub);
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "repo-0-meta"), "read 12 min ago");
    assert_eq!(
        el(&rt, "settings-sec-github-attn").label.as_deref(),
        Some("1 repository not read")
    );
}

/// The first run without a program, and the person chooses Claude Code in settings: the card
/// «não está instalado» does not stay in the chat.
#[test]
fn choosing_a_program_after_a_first_run_with_none_drops_the_none_card() {
    let (mut rt, inbox) = scene("primeira-abertura-nenhum");
    assert!(rt.find("first-run").is_some());
    rt.update(|s, tx| go(s, tx, Dest::Settings));
    rt.frame(0.016);
    tell(&mut rt, Event::Installed(crate::sample::programs(true)));
    click(&mut rt, "program-claude");
    for (seq, j) in jobs(&inbox) {
        let what = match j {
            Job::SaveProvider(_) => Setting::Provider,
            Job::SaveModel(_) => Setting::Model,
            _ => continue,
        };
        tell(&mut rt, Event::Saved(seq, what));
    }
    tell(
        &mut rt,
        Event::Provider(crate::health::ProviderHealth::Ready),
    );
    rt.update(|s, tx| go(s, tx, Dest::Chat));
    rt.frame(0.016);
    let says = rt
        .find("first-run-text")
        .map(|_| text_of(&rt, "first-run-text"));
    assert!(
        !says
            .as_deref()
            .is_some_and(|t| t.contains("não está instalado")),
        "{says:?}"
    );
}

/// Saving and writing more before the database answers: what was written afterward is not
/// saved, and «Salvar» stays.
#[test]
fn typing_while_saving_is_not_called_saved() {
    let (mut rt, inbox) = guidance();
    write_guidance(&mut rt, "\nmigração");
    click(&mut rt, "guidance-save");
    let (seq, _) = jobs(&inbox).pop().expect("the request");
    write_guidance(&mut rt, " ação");
    tell(&mut rt, Event::Saved(seq, Setting::Guidance));
    assert_eq!(
        rt.state.settings.guidance.saved.as_deref(),
        Some(format!("{DEFAULT_GUIDANCE}\nmigração").as_str()),
        "saved is what was sent"
    );
    assert_eq!(rt.state.settings.guidance.status, GuidanceStatus::Changed);
    assert!(!el(&rt, "guidance-save").disabled);
}

/// A settings answer that arrived while the guidance was being saved is set aside; if saving did
/// not work, settings are read again, and the text that was not saved stays in the field.
#[test]
fn a_settings_reply_dropped_during_a_failed_guidance_save_is_asked_again() {
    let (mut rt, inbox) = guidance();
    let _ = jobs(&inbox);
    write_guidance(&mut rt, "\nmigração");
    click(&mut rt, "guidance-save");
    let (seq, _) = jobs(&inbox).pop().expect("the request");
    rt.update(|s, _| crate::screens::settings::refresh(s));
    let asked = jobs(&inbox)
        .into_iter()
        .find(|(_, j)| *j == Job::Settings)
        .map(|(q, _)| q)
        .expect("asked for the settings");
    let data = rt.state.settings.data.clone().unwrap();
    tell(&mut rt, Event::Settings(asked, Box::new(data)));
    tell(
        &mut rt,
        Event::Failed(
            Some(seq),
            JobError::Store(ibid_core::ports::StoreError::NotFound),
        ),
    );
    assert_eq!(rt.state.settings.guidance.status, GuidanceStatus::NotSaved);
    assert!(
        jobs(&inbox).iter().any(|(_, j)| *j == Job::Settings),
        "reads the settings again"
    );
    assert!(field_text(&rt).ends_with("\nmigração"), "the text stays");
}

/// The answer to a settings request older than the person's choice does not undo the choice;
/// after saving, settings are read again.
#[test]
fn an_older_settings_reply_does_not_undo_a_newer_choice() {
    let (mut rt, inbox) = scene("ajustes-nenhum-programa");
    rt.update(|s, _| {
        s.settings.installed = Some(crate::sample::programs(true));
        crate::screens::settings::refresh(s);
    });
    rt.frame(0.016);
    let (old, _) = jobs(&inbox)
        .into_iter()
        .find(|(_, j)| *j == Job::Settings)
        .expect("asked");
    let before = rt.state.settings.data.clone().unwrap();
    click(&mut rt, "program-claude");
    tell(&mut rt, Event::Settings(old, Box::new(before)));
    assert_eq!(
        rt.state.settings.data.as_ref().unwrap().provider.as_deref(),
        Some("claude"),
        "the choice stays"
    );
    let saves: Vec<_> = jobs(&inbox)
        .into_iter()
        .filter(|(_, j)| matches!(j, Job::SaveProvider(_)))
        .collect();
    tell(&mut rt, Event::Saved(saves[0].0, Setting::Provider));
    let got = jobs(&inbox);
    assert!(
        !got.iter().any(|(_, j)| *j == Job::Settings),
        "the model not yet"
    );
    let (model, _) = got
        .into_iter()
        .find(|(_, j)| matches!(j, Job::SaveModel(_)))
        .expect("the model, after the program");
    tell(&mut rt, Event::Saved(model, Setting::Model));
    assert!(
        jobs(&inbox).iter().any(|(_, j)| *j == Job::Settings),
        "saved, reads again"
    );
}

/// If the program was not saved, neither is the model.
#[test]
fn the_model_is_saved_only_after_the_program_was() {
    let (mut rt, inbox) = scene("ajustes-nenhum-programa");
    rt.update(|s, _| s.settings.installed = Some(crate::sample::programs(true)));
    rt.frame(0.016);
    click(&mut rt, "program-claude");
    let got = jobs(&inbox);
    assert!(
        !got.iter().any(|(_, j)| matches!(j, Job::SaveModel(_))),
        "not yet"
    );
    let (seq, _) = got
        .iter()
        .find(|(_, j)| matches!(j, Job::SaveProvider(_)))
        .cloned()
        .expect("save the program");
    tell(
        &mut rt,
        Event::Failed(Some(seq), JobError::Setting(Setting::Provider)),
    );
    assert!(
        !jobs(&inbox)
            .iter()
            .any(|(_, j)| matches!(j, Job::SaveModel(_)))
    );
    // Again, and now the program is saved: the model goes right after.
    rt.update(|s, _| {
        if let Some(d) = &mut s.settings.data {
            d.provider = None;
            d.model = None;
        }
    });
    rt.frame(0.016);
    click(&mut rt, "program-claude");
    let (seq, _) = jobs(&inbox)
        .into_iter()
        .find(|(_, j)| matches!(j, Job::SaveProvider(_)))
        .expect("save the program");
    tell(&mut rt, Event::Saved(seq, Setting::Provider));
    assert!(
        jobs(&inbox)
            .iter()
            .any(|(_, j)| *j == Job::SaveModel("sonnet".into()))
    );
}

/// An unsaved edit of the guidance shows a quiet mark on its row while another section is in view.
#[test]
fn unsaved_guidance_marks_its_row_from_another_section() {
    let (mut rt, _) = scene("ajustes-modelo");
    assert!(rt.find("settings-sec-guidance-unsaved").is_none());
    rt.update(|s, _| s.settings.guidance.status = crate::state::GuidanceStatus::Changed);
    rt.frame(0.016);
    assert_eq!(
        el(&rt, "settings-sec-guidance-unsaved").label.as_deref(),
        Some("Alterações não salvas")
    );
}

/// «Tentar agora» on Modelo says what it found, like the strip does.
#[test]
fn try_now_on_the_model_section_says_what_happened() {
    let (mut rt, _) = scene("ajustes-modelo");
    rt.update(|s, _| {
        let since = s.chat.shell.wall - chrono::Duration::minutes(15);
        s.chat.shell.health = crate::health::ProviderHealth::Offline { since };
        s.chat.shell.retried_at = Some(s.chat.shell.wall);
    });
    rt.frame(0.016);
    assert!(
        text_of(&rt, "model-health-retried").ends_with("continua sem rede."),
        "{}",
        text_of(&rt, "model-health-retried")
    );
}

/// Without a gh account «Atualizar» cannot read, and its name says why.
#[test]
fn the_disabled_refresh_says_why() {
    let (rt, _) = scene("ajustes-sem-conta");
    let b = el(&rt, "github-read");
    assert!(b.disabled);
    assert_eq!(
        b.label.as_deref(),
        Some("Atualizar: precisa de login no gh")
    );
}

/// The block only says «Copiado» when the clipboard accepted; refused, «Não copiado».
#[test]
fn a_refused_copy_says_not_copied() {
    let (mut rt, _) = scene("ajustes-sem-conta");
    crate::testing::refuse_copies(true);
    click(&mut rt, "gh-login-copy");
    crate::testing::refuse_copies(false);
    assert_eq!(text_of(&rt, "gh-login-copy"), "Não copiado");
    for _ in 0..150 {
        rt.frame(0.016);
    }
    assert_eq!(text_of(&rt, "gh-login-copy"), "Copiar");
}

/// «Verificar de novo» on the card: one search at a time, with the ring while it searches.
#[test]
fn look_again_on_the_first_run_card_asks_once_and_shows_the_ring() {
    let (mut rt, inbox) = scene("primeira-abertura-nenhum");
    click(&mut rt, "first-run-again");
    click(&mut rt, "first-run-again");
    let asked = jobs(&inbox)
        .iter()
        .filter(|(_, j)| *j == Job::FirstRun)
        .count();
    assert_eq!(asked, 1);
    assert!(rt.find("first-run-again-spin").is_some(), "searching");
    tell(
        &mut rt,
        Event::FirstRun(crate::state::FirstRun::NoneInstalled),
    );
    assert!(rt.find("first-run-again-spin").is_none());
}

/// A search that decides nothing (the database did not answer, or a program was already saved) also
/// turns the ring off, and «Verificar de novo» asks again.
#[test]
fn look_again_that_decides_nothing_stops_the_ring() {
    let (mut rt, inbox) = scene("primeira-abertura-nenhum");
    click(&mut rt, "first-run-again");
    assert!(rt.find("first-run-again-spin").is_some());
    tell(&mut rt, Event::FirstRunSkipped);
    assert!(rt.find("first-run-again-spin").is_none());
    click(&mut rt, "first-run-again");
    let asked = jobs(&inbox)
        .iter()
        .filter(|(_, j)| *j == Job::FirstRun)
        .count();
    assert_eq!(asked, 2);
}

/// With the first-run card, the strip does not say the same thing: just one «Abrir configurações».
/// Without the card, the strip comes back.
#[test]
fn the_first_run_card_is_not_repeated_by_the_banner() {
    let (mut rt, _) = scene("primeira-abertura-nenhum");
    assert!(rt.find("first-run").is_some());
    assert!(
        rt.find("banner").is_none(),
        "the strip would repeat the card"
    );
    let opens = rt
        .elements()
        .iter()
        .filter(|e| e.text.as_deref() == Some("Abrir configurações"))
        .count();
    assert_eq!(opens, 1);
    rt.update(|s, _| s.settings.first_run = None);
    rt.frame(0.016);
    assert!(rt.find("banner").is_some());
}

/// One order everywhere: the field's model menu lists the models as the settings toggle does,
/// from the smallest to the largest (the provider's order).
#[test]
fn the_models_come_in_the_order_of_the_settings_toggle() {
    let (rt, _) = scene("modelo-menu");
    let order: Vec<String> = rt
        .elements()
        .into_iter()
        .filter_map(|e| e.key)
        .filter(|k| k.starts_with("model-opt-") && !k.ends_with("-current"))
        .collect();
    assert_eq!(
        order,
        ["model-opt-haiku", "model-opt-sonnet", "model-opt-opus"]
    );
}

/// In settings, the «nenhum modelo» strip does not appear: the screen itself is where it is fixed.
#[test]
fn settings_does_not_repeat_the_no_model_banner() {
    let (rt, _) = scene("ajustes-nenhum-programa");
    assert!(rt.find("banner").is_none());
}
