//! Os ajustes enquanto o banco ainda não respondeu e enquanto os programas são procurados, com
//! um trabalhador de verdade e uma procura parada.

use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};

use ibid_core::testing::{FixedClock, MemStore};
use ibid_core::usecases as saved;
use pollster::block_on;
use rune::Runtime;

use crate::nav::{Dest, go};
use crate::state::State;
use crate::testing::{TestBackend, settle, text_of, worker_rt};
use crate::worker::Job;

const AT: &str = "2026-12-18T14:02:00Z";
fn clock_now() -> chrono::DateTime<chrono::Utc> {
    ibid_core::ports::Clock::now(&FixedClock::at(AT))
}

const GUIDANCE: &str = "Responda sem pressa: ação, migração";

/// A janela com o Claude Code e o Opus guardados, as orientações guardadas e a procura dos
/// programas parada até `release`.
fn slow_detection() -> (Runtime<State>, Sender<()>) {
    slow(true)
}

/// Como `slow_detection`; sem `chosen`, nenhum programa guardado (a primeira abertura). A
/// janela começa como o app: pede o chat inteiro.
fn slow(chosen: bool) -> (Runtime<State>, Sender<()>) {
    let store = std::sync::Arc::new(MemStore::new(ibid_core::ids::DeviceId::new(clock_now())));
    let clock = FixedClock::at(AT);
    if chosen {
        block_on(saved::save_provider(&*store, &clock, "claude")).unwrap();
        block_on(saved::save_model(&*store, &clock, "opus")).unwrap();
    }
    block_on(saved::save_guidance(&*store, &clock, GUIDANCE)).unwrap();
    let (release, gate) = channel();
    let mut backend = TestBackend::new(store, FixedClock::at(AT), None);
    backend.installed = crate::sample::programs(true);
    backend.detect_gate = Some(Mutex::new(gate));
    let mut rt = worker_rt(Default::default(), backend);
    rt.update(|s, _| {
        s.chat.shell.reloading = s.worker.as_ref().and_then(|w| w.send(Job::Reload).ok());
    });
    (rt, release)
}

fn open(rt: &mut Runtime<State>) {
    rt.update(|s, tx| go(s, tx, Dest::Settings));
    rt.frame(0.016);
}

#[test]
fn the_saved_guidance_and_model_show_before_the_programs_are_found() {
    let (mut rt, release) = slow_detection();
    open(&mut rt);
    settle(&mut rt, "as orientações guardadas", |rt| {
        rt.state.settings.guidance.field.text == GUIDANCE
    });
    assert!(rt.find("programs-looking").is_some(), "ainda procurando");
    assert_eq!(text_of(&rt, "programs-saved"), "Claude Code · Opus");
    release.send(()).unwrap();
}

#[test]
fn the_guidance_shows_on_the_first_run_while_the_programs_are_looked_for() {
    let (mut rt, release) = slow(false);
    open(&mut rt);
    settle(&mut rt, "as orientações guardadas", |rt| {
        rt.state.settings.guidance.field.text == GUIDANCE
    });
    assert!(rt.find("programs-looking").is_some(), "ainda procurando");
    release.send(()).unwrap();
    release.send(()).unwrap();
}

#[test]
fn leaving_and_coming_back_while_looking_ends_with_the_programs() {
    let (mut rt, release) = slow_detection();
    open(&mut rt);
    rt.update(|s, tx| go(s, tx, Dest::Chat));
    rt.frame(0.016);
    open(&mut rt);
    open(&mut rt);
    settle(&mut rt, "as orientações guardadas", |rt| {
        rt.state.settings.guidance.field.text == GUIDANCE
    });
    release.send(()).unwrap();
    settle(&mut rt, "os programas", |rt| {
        rt.find("program-claude").is_some()
    });
    assert!(rt.find("programs-looking").is_none());
    assert_eq!(text_of(&rt, "settings-model-button"), "Opus");
}

/// O chat com um trabalhador parado (nada responde), e os ajustes abertos: o banco ainda não
/// respondeu e os programas estão sendo procurados.
fn opened_unanswered() -> (
    Runtime<State>,
    std::sync::mpsc::Receiver<(crate::worker::Seq, Job)>,
) {
    let mut s = crate::testing::chat_state(crate::sample::board_01().chat());
    let (worker, jobs) = crate::worker::Worker::idle();
    s.worker = Some(worker);
    let mut rt = crate::testing::rt_sized(s, crate::app::SIZE, false);
    open(&mut rt);
    (rt, jobs)
}

fn asked(jobs: &std::sync::mpsc::Receiver<(crate::worker::Seq, Job)>) -> crate::worker::Seq {
    jobs.try_iter()
        .filter(|(_, j)| *j == Job::Settings)
        .map(|(s, _)| s)
        .last()
        .expect("pediu os ajustes")
}

fn tell(rt: &mut Runtime<State>, ev: crate::worker::Event) {
    rt.update(move |s, tx| crate::events::apply(s, tx, ev));
    rt.frame(0.016);
}

fn saved_data() -> crate::screens::settings::SettingsData {
    crate::screens::settings::SettingsData {
        provider: Some("claude".into()),
        model: Some("opus".into()),
        guidance: Some(GUIDANCE.into()),
        ..Default::default()
    }
}

#[test]
fn before_the_store_answers_the_guidance_is_loading_not_an_empty_field() {
    let (rt, _jobs) = opened_unanswered();
    assert_eq!(
        text_of(&rt, "guidance-loading"),
        "Lendo o que está guardado"
    );
    for k in [
        "guidance-field",
        "guidance-status",
        "guidance-save",
        "guidance-restore",
    ] {
        assert!(rt.find(k).is_none(), "«{k}» antes de o texto chegar");
    }
    // Nem um botão de modelo vazio, nem «Procurar de novo» enquanto procura.
    assert!(rt.find("settings-model-button").is_none());
    assert!(rt.find("look-again").is_none());
    assert_eq!(
        text_of(&rt, "programs-looking"),
        "Procurando os programas instalados"
    );
    assert!(rt.find("programs-saved").is_none(), "ainda não se sabe");
}

#[test]
fn while_looking_the_saved_program_and_model_show_as_saved() {
    let (mut rt, jobs) = opened_unanswered();
    let seq = asked(&jobs);
    tell(
        &mut rt,
        crate::worker::Event::Settings(seq, Box::new(saved_data())),
    );
    assert_eq!(text_of(&rt, "programs-saved"), "Claude Code · Opus");
    assert!(rt.find("programs-looking").is_some());
    assert!(rt.find("settings-model-button").is_none(), "sem menu ainda");
    assert!(rt.find("look-again").is_none());
    assert!(rt.find("guidance-loading").is_none());
    assert_eq!(rt.state.settings.guidance.field.text, GUIDANCE);
    assert!(rt.find("guidance-status").is_none(), "nada a dizer");
    assert!(rt.find("guidance-save").is_some());
    // Achados os programas: a lista, o menu e «Procurar de novo».
    tell(
        &mut rt,
        crate::worker::Event::Installed(crate::sample::programs(true)),
    );
    assert!(rt.find("programs-saved").is_none());
    assert_eq!(text_of(&rt, "settings-model-button"), "Opus");
    assert!(rt.find("look-again").is_some());
}

#[test]
fn the_empty_guidance_sentence_comes_only_after_the_person_empties_the_field() {
    let (mut rt, jobs) = opened_unanswered();
    let seq = asked(&jobs);
    tell(
        &mut rt,
        crate::worker::Event::Settings(seq, Box::new(saved_data())),
    );
    crate::testing::click(&mut rt, "guidance-field");
    crate::testing::press(&mut rt, rune::Key::Text("a".into()), crate::testing::CTRL);
    crate::testing::press(&mut rt, rune::Key::Backspace, rune::Mods::default());
    assert_eq!(
        text_of(&rt, "guidance-status"),
        "As orientações não podem ficar vazias. Para voltar ao texto original, use Restaurar o padrão."
    );
}

#[test]
fn a_failed_read_shows_no_loading_and_no_empty_field() {
    let (mut rt, jobs) = opened_unanswered();
    let seq = asked(&jobs);
    let busy =
        crate::worker::JobError::Store(ibid_core::ports::StoreError::Backend("ocupado".into()));
    tell(&mut rt, crate::worker::Event::Failed(Some(seq), busy));
    assert!(rt.find("settings-error-row").is_some());
    assert!(rt.find("guidance-loading").is_none(), "não está lendo");
    assert!(rt.find("guidance-field").is_none());
    assert!(rt.find("guidance-status").is_none());
}

#[test]
fn the_loading_states_read_in_english() {
    let (mut rt, jobs) = opened_unanswered();
    rt.update(|s, _| s.lang = crate::i18n::Lang::En);
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "guidance-loading"), "Reading what is saved");
    let seq = asked(&jobs);
    tell(
        &mut rt,
        crate::worker::Event::Settings(seq, Box::new(saved_data())),
    );
    assert_eq!(text_of(&rt, "programs-saved"), "Claude Code · Opus");
}
