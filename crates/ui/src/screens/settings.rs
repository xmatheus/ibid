//! The settings screen: what the worker read from the database (program, model, guidelines,
//! linked repositories and the notes file size), the installed programs and what the person
//! changes. The settings that were read hold on every screen: the model menu of the composer
//! field says the same «atual» as the screen.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use ibid_core::host::RepoRef;
use ibid_core::prompt::DEFAULT_GUIDANCE;
use ibid_providers::{Installed, default_model, kind_named, known_models};
use rune::{KeyEvent, Tx};

use crate::state::{FirstRun, Guidance, GuidanceStatus, Screen, State};
use crate::worker::{Job, Seq, Setting};

/// What `Job::Settings` reads.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SettingsData {
    /// The stored program (`claude`); `None` if none was chosen.
    pub provider: Option<String>,
    /// The stored model; `None`: the program's default (`default_model`).
    pub model: Option<String>,
    /// The stored guidelines; `None`: ibid's own.
    pub guidance: Option<String>,
    /// Each repository linked to some project and its last successful read.
    pub repos: Vec<(RepoRef, Option<DateTime<Utc>>)>,
    /// The size of the notes file; `None` if it could not be read.
    pub db_bytes: Option<u64>,
}

impl SettingsData {
    fn default_model(&self) -> &'static str {
        let kind = self.provider.as_deref().and_then(kind_named);
        default_model(kind.unwrap_or(ibid_providers::ProviderKind::Claude))
    }

    /// The model the next note uses: the stored one, or the default.
    pub fn model_now(&self) -> &str {
        self.model
            .as_deref()
            .unwrap_or_else(|| self.default_model())
    }
}

/// The open screen: the `Job::Settings` request still without an answer, and whether it failed.
#[derive(Debug, Default)]
pub struct SettingsScreen {
    pub asked: Option<Seq>,
    pub failed: bool,
}

/// Where the model menu was opened from: the composer field or, for a program whose models do not
/// fit the toggle, the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuFrom {
    Field,
    Settings,
}

/// The section the settings show (board `ajustes/01`): one at a time, remembered while the app is
/// open, never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    Model,
    Guidance,
    GitHub,
    Appearance,
    Data,
}

impl Section {
    pub const ALL: [Section; 5] = [
        Section::Model,
        Section::Guidance,
        Section::GitHub,
        Section::Appearance,
        Section::Data,
    ];

    /// The key of its row in the list (and of its tab).
    pub fn key(self) -> &'static str {
        match self {
            Section::Model => "settings-sec-model",
            Section::Guidance => "settings-sec-guidance",
            Section::GitHub => "settings-sec-github",
            Section::Appearance => "settings-sec-appearance",
            Section::Data => "settings-sec-data",
        }
    }

    pub fn from_key(key: &str) -> Option<Section> {
        Section::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// The session's settings (`State::settings`).
#[derive(Default)]
pub struct Settings {
    /// The last `Job::Settings` that arrived; `None` before the first.
    pub data: Option<SettingsData>,
    /// The model programs; `None` before the first lookup.
    pub installed: Option<Vec<Installed>>,
    /// A lookup of the programs in progress.
    pub looking: bool,
    /// The request of that lookup: its failure ends it.
    pub looking_for: Option<Seq>,
    /// «Verificar de novo» was pressed while a search ran: one fresh search follows it.
    pub look_again_queued: bool,
    /// Until when (frame clock) «Verificar de novo» turns after a press, however fast the answer:
    /// a press always shows that it searched (`turning`, `events::poll`).
    pub turning_until: Option<f64>,
    pub guidance: Guidance,
    /// The open model menu, and where from.
    pub model_menu: Option<MenuFrom>,
    /// What filters a long list of models in that menu.
    pub model_filter: rune::TextEdit,
    /// The first opening of this session.
    pub first_run: Option<FirstRun>,
    /// «Verificar de novo» of the first-opening card, still without an answer.
    pub first_run_looking: bool,
    /// The last `Job::Settings` requested: the answer to an older one does not count.
    pub asked: Option<Seq>,
    /// The default model, stored only after the program of the `Seq` request is.
    pub model_after: Option<(Seq, String)>,
    /// The settings requested to be stored, still without an answer.
    pub saving: BTreeMap<Seq, Setting>,
    /// The program or the model was not stored: the settings say so, until the next choice.
    pub failed: Option<Setting>,
    /// Already asked for the settings and the first opening in this session.
    pub started: bool,
    /// «Abrir configurações» of the banner before the lookup finished: the focus goes to the first
    /// program when it arrives.
    pub focus_program: bool,
    /// The section in view.
    pub section: Section,
    /// Where items opened before the choice still being saved: what comes back if it fails.
    pub opening_before: Option<ibid_core::usecases::ItemOpening>,
}

/// The stored guidelines text (or ibid's own).
pub fn saved_text(g: &Guidance) -> &str {
    g.saved.as_deref().unwrap_or(DEFAULT_GUIDANCE)
}

/// «Salvar» works: the text changed, is not empty and no request is in the way.
pub fn can_save(g: &Guidance) -> bool {
    !g.field.text.trim().is_empty()
        && g.field.text != saved_text(g)
        && !matches!(g.status, GuidanceStatus::Saving(..))
}

/// Opens the settings (`nav::go`): asks for what is stored and, if not looked up yet, the programs.
pub fn open(s: &mut State) {
    refresh(s);
    if s.settings.installed.is_none() {
        detect(s);
    }
}

/// Asks for what the settings show; the answer arrives through `landed`.
pub fn refresh(s: &mut State) {
    let Some(w) = &s.worker else {
        return;
    };
    if let Ok(seq) = w.send(Job::Settings) {
        s.page_asks.insert(seq);
        s.settings.asked = Some(seq);
        if let Screen::Settings(p) = &mut s.screen {
            p.asked = Some(seq);
            p.failed = false;
        }
    }
}

/// How long «Verificar de novo» turns at least, in seconds.
pub const TURN_AT_LEAST: f64 = 0.6;

/// Looks up the installed programs (on opening the settings), reusing a recent answer.
pub fn detect(s: &mut State) {
    ask_programs(s, Job::Detect);
}

/// «Verificar de novo»: runs each program again, and the button turns for at least
/// `TURN_AT_LEAST`.
pub fn look_again(s: &mut State) {
    if s.settings.looking {
        // The running search may be reusing the shared answers: a press ends with a real
        // re-check, once, when it finishes.
        s.settings.look_again_queued = true;
        return;
    }
    s.settings.turning_until = Some(s.chat.shell.clock + TURN_AT_LEAST);
    ask_programs(s, Job::DetectAgain);
}

/// The running search ended: the one a press queued while it ran starts now.
fn run_queued(s: &mut State) {
    if std::mem::take(&mut s.settings.look_again_queued) {
        ask_programs(s, Job::DetectAgain);
    }
}

fn ask_programs(s: &mut State, job: Job) {
    if s.settings.looking {
        return;
    }
    if let Some(w) = &s.worker
        && let Ok(seq) = w.send(job)
    {
        s.settings.looking = true;
        s.settings.looking_for = Some(seq);
    }
}

/// «Verificar de novo» turns: a lookup in progress, or the least time after a press.
pub fn turning(s: &Settings) -> bool {
    s.looking || s.turning_until.is_some()
}

/// The least turning time ended at `t` (the frame clock): says whether it changed and, if not,
/// in how many seconds it does.
pub fn tick(s: &mut Settings, t: f64) -> (bool, Option<f64>) {
    match s.turning_until {
        Some(until) if t >= until => {
            s.turning_until = None;
            (true, None)
        }
        Some(until) => (false, Some(until - t)),
        None => (false, None),
    }
}

/// Request `seq` failed: if it was the lookup of the programs, it is no longer in progress (the
/// list stays as it was).
pub fn not_looked_up(s: &mut State, seq: Seq) {
    if s.settings.looking_for == Some(seq) {
        s.settings.looking = false;
        s.settings.looking_for = None;
        run_queued(s);
    }
}

/// The answer to `Job::Settings`: it holds for the screen and for the composer's menu. The
/// guidelines go into the field if the person has no change waiting to be stored.
/// An answer older than the last request, or read with a setting still to be stored, does not
/// hold: it would undo what the person just chose. Once stored, the settings are read again.
pub fn landed(s: &mut State, seq: Seq, data: SettingsData) {
    if let Screen::Settings(p) = &mut s.screen
        && p.asked == Some(seq)
    {
        p.asked = None;
        p.failed = false;
    }
    let older = s.settings.asked.is_some_and(|newest| seq < newest);
    if older || !s.settings.saving.is_empty() {
        return;
    }
    let g = &mut s.settings.guidance;
    // Rebuilt only when it would not move the cursor: empty, or unchanged and not focused.
    let untouched = g.field.text.is_empty() || (g.field.text == saved_text(g) && !g.field.focused);
    g.saved = data.guidance.clone();
    g.loaded = true;
    if untouched && !matches!(g.status, GuidanceStatus::Saving(..)) {
        let text = saved_text(g).to_owned();
        let focused = g.field.focused;
        g.field = rune::TextEdit::new(text);
        g.field.focused = focused;
        g.status = GuidanceStatus::Same;
    }
    s.settings.data = Some(data);
}

/// The guidelines read into the field, as `landed` does (the scenes, which do not ask).
#[cfg(any(test, feature = "scenes"))]
pub fn landed_guidance(s: &mut State) {
    let g = &mut s.settings.guidance;
    g.saved = s.settings.data.as_ref().and_then(|d| d.guidance.clone());
    g.loaded = true;
    g.field = rune::TextEdit::new(saved_text(g).to_owned());
    g.status = GuidanceStatus::Same;
}

/// The request `seq` to read the settings failed: the screen says so, if it is still theirs.
pub fn not_read(s: &mut State, seq: Seq) {
    if let Screen::Settings(p) = &mut s.screen
        && p.asked == Some(seq)
    {
        p.asked = None;
        p.failed = true;
    }
}

/// The installed programs arrived.
pub fn installed(s: &mut State, tx: &mut rune::Tx, list: Vec<Installed>) {
    s.settings.installed = Some(list);
    s.settings.looking = false;
    s.settings.looking_for = None;
    run_queued(s);
    focus_program_if_shown(s, tx);
}

/// «Abrir configurações» of the banner asked for the focus on the first program: it goes when the list
/// appears, with the programs found and the settings read (or the read failed).
pub fn focus_program_if_shown(s: &mut State, tx: &mut rune::Tx) {
    let Screen::Settings(p) = &s.screen else {
        return;
    };
    let shown = s.settings.installed.is_some() && (s.settings.data.is_some() || p.failed);
    if shown && std::mem::take(&mut s.settings.focus_program) {
        let to = crate::view::settings::first_program(s).unwrap_or_else(|| "look-again".into());
        tx.focus_when_shown(&to, true);
    }
}

fn save(s: &mut State, job: Job, what: Setting) -> Option<Seq> {
    let seq = s.worker.as_ref()?.send(job).ok()?;
    s.settings.saving.insert(seq, what);
    Some(seq)
}

/// Chooses the program: stores it right away (and the default model, if none was stored). The
/// screen and the menu already show the choice; if the database does not store it, they go back
/// to what is stored.
pub fn choose_provider(s: &mut State, name: &str) {
    let data = s.settings.data.get_or_insert_with(Default::default);
    if data.provider.as_deref() == Some(name) {
        return;
    }
    data.provider = Some(name.to_owned());
    let no_model = data.model.is_none();
    // Another program: the worker stores its default model along with it (`switch_provider`).
    data.model = None;
    let model = data.default_model();
    data.model = Some(model.into());
    s.settings.failed = None;
    let seq = save(s, Job::SaveProvider(name.to_owned()), Setting::Provider);
    // The model is checked against the stored program: only after it is stored.
    s.settings.model_after = seq.filter(|_| no_model).map(|q| (q, model.into()));
}

/// Chooses the model, in the composer's menu or the settings: stores it right away.
pub fn choose_model(s: &mut State, model: &str) {
    s.settings.model_menu = None;
    let data = s.settings.data.get_or_insert_with(Default::default);
    if data.model_now() == model && data.model.is_some() {
        return;
    }
    data.model = Some(model.to_owned());
    s.settings.failed = None;
    save(s, Job::SaveModel(model.to_owned()), Setting::Model);
}

/// Chooses where an item opens: it applies at once (the next item opened follows it) and is
/// stored; if the database does not store it, it goes back to what it was.
pub fn choose_item_opening(
    s: &mut State,
    tx: &mut rune::Tx,
    how: ibid_core::usecases::ItemOpening,
) {
    use ibid_core::usecases::ItemOpening;
    let now = s.chat.shell.item_opening;
    if now == how {
        return;
    }
    s.settings.opening_before.get_or_insert(now);
    s.chat.shell.item_opening = how;
    s.settings.failed.take_if(|f| *f == Setting::ItemOpening);
    let tr = crate::i18n::T(s.lang);
    tx.announce(
        match how {
            ItemOpening::Beside => tr.items_open_beside(),
            ItemOpening::Page => tr.items_open_as_page(),
        },
        rune::LiveRegion::Polite,
    );
    if let Some(seq) = save(s, Job::SaveItemOpening(how), Setting::ItemOpening) {
        s.chat.shell.item_opening_asked = Some(seq);
    }
}

/// «Sistema», «Claro» or «Escuro»: the window changes at once and the choice is stored.
pub fn choose_theme(s: &mut State, tx: &mut rune::Tx, choice: ibid_core::usecases::ThemeChoice) {
    use ibid_core::usecases::ThemeChoice;
    if s.chat.shell.theme == choice {
        return;
    }
    s.chat.shell.theme = choice;
    let tr = crate::i18n::T(s.lang);
    tx.announce(
        match choice {
            ThemeChoice::System => tr.theme_follows_system(),
            ThemeChoice::Light => tr.theme_now_light(),
            ThemeChoice::Dark => tr.theme_now_dark(),
        },
        rune::LiveRegion::Polite,
    );
    if let Some(w) = &s.worker
        && let Ok(seq) = w.send(Job::SaveTheme(choice))
    {
        s.chat.shell.layout_asked = Some(seq);
    }
}

/// Opens the model menu from `from`, or closes it if it was already open from there.
pub fn toggle_menu(s: &mut State, from: MenuFrom) {
    let m = &mut s.settings.model_menu;
    *m = if *m == Some(from) { None } else { Some(from) };
    s.settings.model_filter = rune::TextEdit::new("");
    // The list may not have been read yet: only the settings ask for it on opening.
    if s.settings.model_menu.is_some() && models_of(s).is_none() {
        detect(s);
    }
}

/// The stored program's models, in its own order; `None` while they are not known. The model in
/// use is always one of them.
pub fn models_of(s: &State) -> Option<Vec<String>> {
    let data = s.settings.data.as_ref()?;
    let kind = kind_named(data.provider.as_deref()?)?;
    let mut list = known_models(kind).or_else(|| {
        let i = s.settings.installed.as_ref()?;
        let i = i.iter().find(|i| i.kind == kind)?;
        (!i.models.is_empty()).then(|| i.models.clone())
    })?;
    if !list.iter().any(|m| m == data.model_now()) && known_models(kind).is_none() {
        list.insert(0, data.model_now().to_owned());
    }
    Some(list)
}

pub fn close_menu(s: &mut State) {
    s.settings.model_menu = None;
}

/// The focus goes to the first program when the lookup arrives (`installed`).
pub fn focus_program_later(s: &mut State) {
    s.settings.focus_program = true;
    choose_section(s, Section::Model);
}

/// Shows `section`; what was typed in the others stays.
pub fn choose_section(s: &mut State, section: Section) {
    s.settings.section = section;
}

/// The person typed in the guidelines.
pub fn edited(s: &mut State) {
    let g = &mut s.settings.guidance;
    if matches!(g.status, GuidanceStatus::Saving(..)) {
        return;
    }
    g.status = if g.field.text == saved_text(g) {
        GuidanceStatus::Same
    } else {
        GuidanceStatus::Changed
    };
}

/// «Restaurar o padrão»: ibid's text in the field, without storing.
pub fn restore_default(s: &mut State) {
    // Like an edit: `Ctrl Z` in the field brings back the earlier text.
    let f = &mut s.settings.guidance.field;
    f.set_selection(0, f.text.len());
    f.insert(DEFAULT_GUIDANCE);
    edited(s);
}

/// «Salvar» (or `Ctrl S`): stores the field's text.
pub fn save_guidance(s: &mut State) {
    if !can_save(&s.settings.guidance) {
        return;
    }
    let text = s.settings.guidance.field.text.clone();
    if let Some(seq) = save(s, Job::SaveGuidance(Some(text.clone())), Setting::Guidance) {
        s.settings.guidance.status = GuidanceStatus::Saving(seq, text);
    }
}

/// The setting of request `seq` was stored.
pub fn saved(s: &mut State, seq: Seq, what: Setting) {
    s.settings.saving.remove(&seq);
    // A later save of the same setting worked: the earlier failure no longer holds.
    s.settings.failed.take_if(|f| *f == what);
    if what == Setting::Provider {
        // The choice in the settings outweighs that of the first opening: the card goes away.
        s.settings.first_run = None;
        if let Some((_, model)) = s.settings.model_after.take_if(|(q, _)| *q == seq) {
            save(s, Job::SaveModel(model), Setting::Model);
        }
    }
    if what == Setting::Guidance {
        guidance_saved(s, seq);
    }
    if what == Setting::ItemOpening
        && !s
            .settings
            .saving
            .values()
            .any(|w| *w == Setting::ItemOpening)
    {
        s.settings.opening_before = None;
    }
    if s.settings.saving.is_empty() {
        refresh(s);
    }
}

/// The text sent by request `seq` was stored; what the person wrote afterwards was not.
fn guidance_saved(s: &mut State, seq: Seq) {
    let g = &mut s.settings.guidance;
    let GuidanceStatus::Saving(q, sent) = &g.status else {
        return;
    };
    if *q != seq {
        return;
    }
    // Equal to ibid's own, it stays stored as ibid's own.
    let sent = sent.clone();
    g.saved = (sent.trim() != DEFAULT_GUIDANCE.trim()).then(|| sent.clone());
    g.status = if g.field.text == sent {
        GuidanceStatus::SavedNow
    } else {
        GuidanceStatus::Changed
    };
    if let Some(d) = &mut s.settings.data {
        d.guidance = g.saved.clone();
    }
}

/// Request `seq` was to store a setting and failed: it says where it was requested (never in the
/// composer field). The program and the model go back to what is stored.
pub fn failed(s: &mut State, seq: Seq) -> bool {
    let Some(what) = s.settings.saving.remove(&seq) else {
        return false;
    };
    match what {
        Setting::Guidance => {
            let g = &mut s.settings.guidance;
            if matches!(&g.status, GuidanceStatus::Saving(q, _) if *q == seq) {
                g.status = GuidanceStatus::NotSaved;
            }
        }
        Setting::ItemOpening => {
            if let Some(before) = s.settings.opening_before.take() {
                s.chat.shell.item_opening = before;
            }
            s.settings.failed = Some(what);
        }
        Setting::Provider | Setting::Model => {
            // Without the program, its model goes too.
            s.settings.model_after.take_if(|(q, _)| *q == seq);
            s.settings.failed = Some(what);
        }
    }
    // An answer from the settings that arrived while storing was set aside: read again.
    if s.settings.saving.is_empty() {
        refresh(s);
    }
    true
}

/// What the first opening decided: the card above the chat says so; with the program chosen, the
/// screen and the menu already show it.
pub fn first_run(s: &mut State, decided: FirstRun) {
    if let FirstRun::Chosen { provider, model } = &decided {
        let data = s.settings.data.get_or_insert_with(Default::default);
        data.provider = Some(provider.clone());
        data.model = Some(model.clone());
    }
    s.settings.first_run = Some(decided);
    s.settings.first_run_looking = false;
}

/// «Verificar de novo» on the first-opening card: one lookup at a time.
pub fn first_run_again(s: &mut State) {
    if s.settings.first_run_looking {
        return;
    }
    if let Some(w) = &s.worker
        && w.send(Job::FirstRun).is_ok()
    {
        s.settings.first_run_looking = true;
    }
}

/// `Ctrl S` stores the guidelines, only on this screen with Instruções in view.
pub fn on_key(s: &mut State, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    if !matches!(s.screen, Screen::Settings(_))
        || s.settings.section != Section::Guidance
        || !ev.is_command('s')
        || ev.mods.alt
    {
        return false;
    }
    save_guidance(s);
    true
}

#[cfg(test)]
mod tests {
    use super::{SettingsData, landed};
    use crate::state::Screen;

    fn reply(guidance: &str) -> SettingsData {
        SettingsData {
            guidance: Some(guidance.into()),
            ..Default::default()
        }
    }

    /// A settings reply never rebuilds the guidelines field under the cursor: focused, it keeps
    /// what is there; not focused and unchanged, it shows the newly saved text; empty before the
    /// first read, it is filled even if focused.
    #[test]
    fn a_reply_does_not_rebuild_the_focused_guidance_field() {
        let mut s = crate::testing::state(Screen::Chat);
        landed(&mut s, 1, reply("Notas da migração, não é só código."));
        let g = &mut s.settings.guidance;
        assert_eq!(g.field.text, "Notas da migração, não é só código.");
        g.field.focused = true;
        landed(&mut s, 2, reply("Ação: outra orientação"));
        let g = &mut s.settings.guidance;
        assert_eq!(
            g.field.text, "Notas da migração, não é só código.",
            "focused: kept"
        );
        assert!(g.field.focused);
        g.field.focused = false;
        landed(&mut s, 3, reply("Ação: outra orientação"));
        assert_eq!(
            s.settings.guidance.field.text,
            "Notas da migração, não é só código."
        );

        // Unfocused and equal to the saved text: the newly saved text replaces it.
        let mut s = crate::testing::state(Screen::Chat);
        landed(&mut s, 1, reply("Notas da migração, não é só código."));
        landed(&mut s, 2, reply("Ação: outra orientação"));
        assert_eq!(
            s.settings.guidance.field.text, "Ação: outra orientação",
            "unfocused and unchanged: shows the new text"
        );

        let mut s = crate::testing::state(Screen::Chat);
        s.settings.guidance.field.focused = true;
        landed(&mut s, 1, reply("Água viva"));
        assert_eq!(s.settings.guidance.field.text, "Água viva", "empty: filled");
    }
}
