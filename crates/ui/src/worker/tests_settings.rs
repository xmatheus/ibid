//! The settings through the worker: read what is saved, search for the programs, save the program,
//! the model and the guidelines, and the first start.

use std::sync::Arc;
use std::sync::mpsc::channel;

use ibid_core::model::Author;
use ibid_core::ports::{Clock, Repos};
use ibid_core::testing::{FixedClock, MemStore};
use ibid_core::usecases::{self as settings, create_project, link_repo};
use ibid_providers::{DEFAULT_MODEL, Installed, ProviderKind};
use pollster::block_on;

use super::tests::{AT, Rig, name, next, rig_on, rig_with, send, spawned, store, task};
use super::{Event, Job, JobError, Setting};
use crate::state::FirstRun;
use crate::testing::{Scripted, TestBackend};

/// The three programs, as `installed_in` counts them: only Claude Code found, if `claude`.
pub(crate) fn programs(claude: bool) -> Vec<Installed> {
    let row = |kind, found: bool| Installed {
        kind,
        found,
        models: vec![],
        version: found.then(|| "2.1.4 (Claude Code)".into()),
    };
    vec![
        row(ProviderKind::Claude, claude),
        row(ProviderKind::OpenCode, false),
        row(ProviderKind::Cursor, false),
    ]
}

fn saved(r: &Rig, what: Setting, seq: u64) {
    match r.next() {
        Event::Saved(s, w) => {
            assert_eq!((s, w), (seq, what));
        }
        ev => panic!("expected Saved, got {}", name(&ev)),
    }
}

fn author(card: &ibid_core::card::Card) -> Author {
    card.lines[0].claim.author.clone()
}

fn by(model: &str) -> Author {
    Author::Model {
        provider: "claude".into(),
        model: model.into(),
    }
}

#[test]
fn settings_reports_what_is_saved_and_each_repository_with_its_reading() {
    let store = store();
    let clock = FixedClock::at(AT);
    block_on(settings::save_provider(&*store, &clock, "claude")).unwrap();
    block_on(settings::save_model(&*store, &clock, "opus")).unwrap();
    block_on(settings::save_guidance(
        &*store,
        &clock,
        "Responda sem pressa: ação",
    ))
    .unwrap();
    let id = block_on(create_project(&*store, &clock, "água viva")).unwrap();
    let read: ibid_core::host::RepoRef = "cooperativa-sul/agua-viva".parse().unwrap();
    let never: ibid_core::host::RepoRef = "cooperativa-sul/migracao-do-banco".parse().unwrap();
    block_on(link_repo(&*store, &clock, id, &read)).unwrap();
    block_on(link_repo(&*store, &clock, id, &never)).unwrap();
    block_on(store.set_last_read(&read, clock.now())).unwrap();
    let r = rig_with(store, |b| b.db_bytes = Some(48 * 1024 * 1024));
    let seq = r.worker.send(Job::Settings).unwrap();
    match r.next() {
        Event::Settings(s, data) => {
            assert_eq!(s, seq);
            assert_eq!(data.provider.as_deref(), Some("claude"));
            assert_eq!(data.model.as_deref(), Some("opus"));
            assert_eq!(data.guidance.as_deref(), Some("Responda sem pressa: ação"));
            let mut repos = data.repos.clone();
            repos.sort_by_key(|(r, _)| r.to_string());
            assert_eq!(repos, [(read, Some(clock.now())), (never, None)]);
            assert_eq!(data.db_bytes, Some(48 * 1024 * 1024));
        }
        ev => panic!("expected Settings, got {}", name(&ev)),
    }
}

#[test]
fn looking_for_the_programs_does_not_delay_storing_a_note() {
    let (release, gate) = channel();
    let mut backend = TestBackend::new(store(), FixedClock::at(AT), None);
    backend.installed = programs(true);
    backend.detect_gate = Some(std::sync::Mutex::new(gate));
    let (tx, events) = channel();
    let (worker, events) = spawned(backend, tx, events);
    worker.send(Job::Detect).unwrap();
    send(&worker, "guardada enquanto procura: ação");
    assert!(
        matches!(next(&events), Event::Captured(..)),
        "saved before the search ended"
    );
    release.send(()).unwrap();
    match next(&events) {
        Event::Installed(list) => assert_eq!(list, programs(true)),
        ev => panic!("expected Installed, got {}", name(&ev)),
    }
}

#[test]
fn an_unknown_program_or_model_is_refused_and_nothing_is_written() {
    let r = rig_on(store());
    let seq = r.worker.send(Job::SaveProvider("gemini".into())).unwrap();
    match r.next() {
        Event::Failed(Some(s), e) => {
            assert_eq!(s, seq);
            assert_eq!(e, JobError::Setting(Setting::Provider));
        }
        ev => panic!("expected Failed, got {}", name(&ev)),
    }
    assert_eq!(block_on(settings::provider(&*r.store)).unwrap(), None);
    // A model the program does not have is not accepted either.
    let seq = r.worker.send(Job::SaveModel("gpt-5".into())).unwrap();
    assert!(matches!(
        r.next(),
        Event::Failed(Some(s), JobError::Setting(Setting::Model)) if s == seq
    ));
    assert_eq!(block_on(settings::model(&*r.store)).unwrap(), None);
    let seq = r.worker.send(Job::SaveProvider("claude".into())).unwrap();
    saved(&r, Setting::Provider, seq);
    assert_eq!(
        block_on(settings::provider(&*r.store)).unwrap().as_deref(),
        Some("claude")
    );
}

#[test]
fn a_model_changed_during_a_call_applies_to_the_next_note() {
    let r = rig_on(store());
    r.send("primeira: ação");
    let a = r.captured().message.id;
    assert_eq!(r.started(), a, "the model has the first one");
    let seq = r.worker.send(Job::SaveModel("opus".into())).unwrap();
    saved(&r, Setting::Model, seq);
    r.send("segunda: migração");
    let b = r.captured().message.id;
    r.answer(task("Ação"));
    let first = r.finished();
    assert_eq!(first.message.id, a);
    assert_eq!(author(&first), by("sonnet"), "the one being organized");
    assert_eq!(r.started(), b);
    r.answer(task("Migração"));
    let second = r.finished();
    assert_eq!(second.message.id, b);
    assert_eq!(
        author(&second),
        by("opus"),
        "the next one, with the new one"
    );
}

#[test]
fn guidance_the_store_did_not_keep_is_reported_and_the_setting_stays() {
    let store = store();
    let r = rig_on(store.clone());
    store.fail_settings(1);
    let seq = r
        .worker
        .send(Job::SaveGuidance(Some("Responda sem pressa: ação".into())))
        .unwrap();
    match r.next() {
        Event::Failed(Some(s), e) => {
            assert_eq!(s, seq);
            assert_eq!(e, JobError::Setting(Setting::Guidance));
        }
        ev => panic!("expected Failed, got {}", name(&ev)),
    }
    assert_eq!(block_on(settings::guidance(&*store)).unwrap(), None);
    // `None` goes back to the default.
    let seq = r
        .worker
        .send(Job::SaveGuidance(Some("Responda sem pressa: ação".into())))
        .unwrap();
    saved(&r, Setting::Guidance, seq);
    let seq = r.worker.send(Job::SaveGuidance(None)).unwrap();
    saved(&r, Setting::Guidance, seq);
    assert_eq!(block_on(settings::guidance(&*store)).unwrap(), None);
}

#[test]
fn guidance_saved_during_a_call_is_used_by_the_next_note() {
    let (model, replies, calls) = Scripted::new();
    let prompts = model.prompts.clone();
    let store = store();
    let (tx, events) = channel();
    let backend = TestBackend::new(store, FixedClock::at(AT), Some(model));
    let (worker, events) = spawned(backend, tx, events);
    send(&worker, "primeira: ação");
    assert!(matches!(next(&events), Event::Captured(..)));
    assert!(matches!(next(&events), Event::Started(_)));
    // The first one's prompt was already built: the model was called.
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while calls.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        assert!(
            std::time::Instant::now() < limit,
            "the model was not called"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let seq = worker
        .send(Job::SaveGuidance(Some(
            "Escreva tudo em latim: não é só".into(),
        )))
        .unwrap();
    assert!(matches!(next(&events), Event::Saved(s, Setting::Guidance) if s == seq));
    send(&worker, "segunda: migração");
    assert!(matches!(next(&events), Event::Captured(..)));
    replies.send(task("Ação")).unwrap();
    assert!(matches!(next(&events), Event::Finished(..)));
    assert!(matches!(next(&events), Event::Started(_)));
    replies.send(task("Migração")).unwrap();
    assert!(matches!(next(&events), Event::Finished(..)));
    let prompts = prompts.lock().unwrap();
    assert_eq!(prompts.len(), 2);
    assert!(!prompts[0].contains("Escreva tudo em latim"));
    assert!(prompts[1].contains("Escreva tudo em latim: não é só"));
}

/// The first-start worker, with these programs installed.
fn first_run(installed: Vec<Installed>, store: Arc<MemStore>) -> Rig {
    rig_with(store, |b| b.installed = installed)
}

#[test]
fn the_first_run_with_claude_code_installed_chooses_it_with_sonnet() {
    let r = first_run(programs(true), store());
    r.worker.send(Job::FirstRun).unwrap();
    match r.next() {
        Event::FirstRun(FirstRun::Chosen { provider, model }) => {
            assert_eq!(
                (provider.as_str(), model.as_str()),
                ("claude", DEFAULT_MODEL)
            );
        }
        ev => panic!("expected FirstRun, got {}", name(&ev)),
    }
    assert_eq!(
        block_on(settings::provider(&*r.store)).unwrap().as_deref(),
        Some("claude")
    );
    assert_eq!(
        block_on(settings::model(&*r.store)).unwrap().as_deref(),
        Some(DEFAULT_MODEL)
    );
}

/// The search broke on its thread: the window still hears that nothing was decided, so
/// «Verificar de novo» does not spin forever.
#[test]
fn a_broken_first_run_search_still_says_nothing_was_decided() {
    let r = rig_with(store(), |b| b.detect_panics = true);
    r.worker.send(Job::FirstRun).unwrap();
    assert!(matches!(r.next(), Event::FirstRunSkipped));
}

#[test]
fn the_first_run_with_nothing_installed_saves_nothing() {
    let r = first_run(programs(false), store());
    r.worker.send(Job::FirstRun).unwrap();
    assert!(matches!(r.next(), Event::FirstRun(FirstRun::NoneInstalled)));
    assert_eq!(block_on(settings::provider(&*r.store)).unwrap(), None);
    assert_eq!(block_on(settings::model(&*r.store)).unwrap(), None);
}

#[test]
fn the_first_run_with_a_program_already_saved_does_nothing() {
    let store = store();
    let clock = FixedClock::at(AT);
    block_on(settings::save_provider(&*store, &clock, "claude")).unwrap();
    let r = first_run(programs(false), store.clone());
    r.worker.send(Job::FirstRun).unwrap();
    // Nothing decided, and the window knows: «Verificar de novo» stops searching.
    assert!(matches!(r.next(), Event::FirstRunSkipped));
    r.quiet(300);
    assert_eq!(block_on(settings::model(&*store)).unwrap(), None);
}

/// The database did not save the program: nothing decided, and the window knows.
#[test]
fn a_first_run_the_store_does_not_save_says_nothing_was_decided() {
    let store = store();
    store.fail_settings(1);
    let r = first_run(programs(true), store.clone());
    r.worker.send(Job::FirstRun).unwrap();
    assert!(matches!(r.next(), Event::FirstRunSkipped));
    assert_eq!(block_on(settings::provider(&*store)).unwrap(), None);
}

/// The events from `r` up to `n` of them, without the ones that do not concern organizing.
fn organizing_events(r: &Rig, n: usize) -> Vec<&'static str> {
    let mut out = Vec::new();
    while out.len() < n {
        let ev = r
            .events
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap_or_else(|_| panic!("no event within 5 s; so far: {out:?}"));
        match &ev {
            Event::Saved(..)
            | Event::Model(_)
            | Event::Provider(_)
            | Event::Started(_)
            | Event::Finished(..)
            | Event::FirstRun(_) => out.push(name(&ev)),
            _ => {}
        }
    }
    out
}

/// The worker with no saved program, which finds the fake model only after one is saved.
fn unconfigured(installed: Vec<Installed>) -> Rig {
    rig_with(store(), |b| {
        b.from_store = true;
        b.installed = installed;
    })
}

/// What the owner asked for: with no program and a note waiting, choosing Claude Code in the
/// settings organizes the note right away — without reopening and without waiting for the 60 s
/// request.
#[test]
fn choosing_a_program_organizes_the_waiting_note_right_away() {
    let r = unconfigured(vec![]);
    r.send("o @João revê a migração até sexta #notas");
    r.captured();
    r.quiet(300);
    r.worker.send(Job::SaveProvider("claude".into())).unwrap();
    let first = organizing_events(&r, 4);
    assert_eq!(first, ["Saved", "Model", "Provider", "Started"]);
    r.answer(task("Rever a migração"));
    r.finished();
}

/// The first start picks Claude Code on its own: the note that was waiting is organized.
#[test]
fn the_first_run_choice_organizes_the_waiting_note() {
    let r = unconfigured(programs(true));
    r.send("o @João revê a migração até sexta #notas");
    r.captured();
    r.quiet(300);
    r.worker.send(Job::FirstRun).unwrap();
    let first = organizing_events(&r, 4);
    assert_eq!(first, ["FirstRun", "Model", "Provider", "Started"]);
    r.answer(task("Rever a migração"));
    r.finished();
}

/// «Verificar de novo» whose search breaks on its thread: the window hears it failed, and the
/// settings stop saying they are searching.
#[test]
fn a_broken_program_search_stops_searching_and_says_it_failed() {
    let notes = crate::sample::Notes::new();
    let mut backend = TestBackend::new(notes.shared(), FixedClock::at(AT), None);
    backend.detect_panics = true;
    let mut rt = crate::testing::worker_rt(notes.chat(), backend);
    rt.update(|s, _| crate::screens::settings::detect(s));
    assert!(rt.state.settings.looking);
    crate::testing::settle(&mut rt, "a busca parou", |rt| !rt.state.settings.looking);
    assert_eq!(rt.state.settings.installed, None, "no list was made up");
    assert!(
        rt.state.chat.composer.send_error.is_some(),
        "the error line says ibid failed"
    );
}

/// The person chose a program while the first run was still searching: the first run decides
/// nothing and leaves that choice as it is.
#[test]
fn a_program_chosen_during_the_first_run_search_is_kept() {
    let (release, gate) = channel();
    let store = store();
    let r = rig_with(store.clone(), |b| {
        b.installed = programs(true);
        b.detect_gate = Some(std::sync::Mutex::new(gate));
    });
    r.worker.send(Job::FirstRun).unwrap();
    // The first run is reading what is saved or already waiting on the search; either way the
    // choice lands before it saves.
    std::thread::sleep(std::time::Duration::from_millis(50));
    let clock = FixedClock::at(AT);
    block_on(settings::save_provider(&*store, &clock, "claude")).unwrap();
    block_on(settings::save_model(&*store, &clock, "opus")).unwrap();
    release.send(()).unwrap();
    assert!(matches!(r.next(), Event::FirstRunSkipped));
    assert_eq!(
        block_on(settings::model(&*store)).unwrap().as_deref(),
        Some("opus")
    );
}

/// Another program takes its own default model before the organizer hears of it; the same one
/// again keeps the model.
#[test]
fn changing_the_program_changes_the_model_with_it() {
    let r = rig_on(store());
    let clock = FixedClock::at(AT);
    block_on(settings::save_provider(&*r.store, &clock, "claude")).unwrap();
    block_on(settings::save_model(&*r.store, &clock, "opus")).unwrap();
    let model = || block_on(settings::model(&*r.store)).unwrap().unwrap();
    let seq = r.worker.send(Job::SaveProvider("claude".into())).unwrap();
    saved(&r, Setting::Provider, seq);
    assert_eq!(model(), "opus");
    let seq = r.worker.send(Job::SaveProvider("cursor".into())).unwrap();
    saved(&r, Setting::Provider, seq);
    assert_eq!(model(), "auto");
}

/// Without Claude Code, the first start takes the next program installed, with its default model.
#[test]
fn the_first_run_takes_another_program_when_claude_code_is_missing() {
    let mut list = programs(false);
    list[2].found = true;
    let r = first_run(list, store());
    r.worker.send(Job::FirstRun).unwrap();
    assert!(matches!(
        r.next(),
        Event::FirstRun(FirstRun::Chosen { provider, model }) if provider == "cursor" && model == "auto"
    ));
}
