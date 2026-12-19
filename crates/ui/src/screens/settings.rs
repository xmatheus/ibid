//! A tela de ajustes: o que o trabalhador leu do banco (programa, modelo, orientações,
//! repositórios ligados e o tamanho do arquivo de notas), os programas instalados e o que a
//! pessoa muda. Os ajustes lidos valem em qualquer tela: o menu de modelo do campo de escrever
//! diz o mesmo «atual» que a tela.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use ibid_core::host::RepoRef;
use ibid_core::prompt::DEFAULT_GUIDANCE;
use ibid_providers::{DEFAULT_MODEL, Installed};
use rune::{KeyEvent, Tx};

use crate::state::{FirstRun, Guidance, GuidanceStatus, Screen, State};
use crate::worker::{Job, Seq, Setting};

/// O que `Job::Settings` lê.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SettingsData {
    /// O programa guardado (`claude`); `None` se nenhum foi escolhido.
    pub provider: Option<String>,
    /// O modelo guardado; `None`: o padrão (`DEFAULT_MODEL`).
    pub model: Option<String>,
    /// As orientações guardadas; `None`: as do ibid.
    pub guidance: Option<String>,
    /// Cada repositório ligado a algum projeto e a última leitura bem-sucedida dele.
    pub repos: Vec<(RepoRef, Option<DateTime<Utc>>)>,
    /// O tamanho do arquivo de notas; `None` se não deu para ler.
    pub db_bytes: Option<u64>,
}

impl SettingsData {
    /// O modelo que a próxima nota usa: o guardado, ou o padrão.
    pub fn model_now(&self) -> &str {
        self.model.as_deref().unwrap_or(DEFAULT_MODEL)
    }
}

/// A tela aberta: o pedido de `Job::Settings` ainda sem resposta, e se ele não deu.
#[derive(Debug, Default)]
pub struct SettingsScreen {
    pub asked: Option<Seq>,
    pub failed: bool,
}

/// De onde o menu de modelos abriu: o campo de escrever ou a linha «Modelo» dos ajustes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuFrom {
    Field,
    Settings,
}

/// Os ajustes da sessão (`State::settings`).
#[derive(Default)]
pub struct Settings {
    /// O último `Job::Settings` que chegou; `None` antes do primeiro.
    pub data: Option<SettingsData>,
    /// Os programas de modelo; `None` antes da primeira procura.
    pub installed: Option<Vec<Installed>>,
    /// Uma procura dos programas em andamento.
    pub looking: bool,
    pub guidance: Guidance,
    /// O menu de modelos aberto, e de onde.
    pub model_menu: Option<MenuFrom>,
    /// A primeira abertura desta sessão.
    pub first_run: Option<FirstRun>,
    /// «Procurar de novo» do cartão da primeira abertura, ainda sem resposta.
    pub first_run_looking: bool,
    /// O último `Job::Settings` pedido: a resposta de um mais antigo não vale.
    pub asked: Option<Seq>,
    /// O modelo padrão, guardado só depois que o programa do pedido `Seq` for.
    pub model_after: Option<(Seq, String)>,
    /// Os ajustes pedidos para guardar, ainda sem resposta.
    pub saving: BTreeMap<Seq, Setting>,
    /// O programa ou o modelo não foi guardado: os ajustes dizem, até a próxima escolha.
    pub failed: Option<Setting>,
    /// Já pediu os ajustes e a primeira abertura nesta sessão.
    pub started: bool,
    /// «Abrir ajustes» da faixa antes de a procura terminar: o foco vai ao primeiro programa
    /// quando ela chegar.
    pub focus_program: bool,
}

/// O texto guardado das orientações (ou o do ibid).
pub fn saved_text(g: &Guidance) -> &str {
    g.saved.as_deref().unwrap_or(DEFAULT_GUIDANCE)
}

/// «Guardar» funciona: o texto mudou, não está vazio e nenhum pedido está no caminho.
pub fn can_save(g: &Guidance) -> bool {
    !g.field.text.trim().is_empty()
        && g.field.text != saved_text(g)
        && !matches!(g.status, GuidanceStatus::Saving(..))
}

/// Abre os ajustes (`nav::go`): pede o que está guardado e, se ainda não procurou, os programas.
pub fn open(s: &mut State) {
    refresh(s);
    if s.settings.installed.is_none() {
        detect(s);
    }
}

/// Pede o que os ajustes mostram; a resposta chega por `landed`.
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

/// «Procurar de novo»: procura os programas instalados.
pub fn detect(s: &mut State) {
    if s.settings.looking {
        return;
    }
    if let Some(w) = &s.worker
        && w.send(Job::Detect).is_ok()
    {
        s.settings.looking = true;
    }
}

/// A resposta de `Job::Settings`: vale para a tela e para o menu do campo. As orientações
/// entram no campo se a pessoa não tem uma mudança por guardar.
/// Uma resposta mais antiga que o último pedido, ou lida com um ajuste ainda por guardar, não
/// vale: desfaria o que a pessoa acabou de escolher. Guardado, os ajustes são lidos de novo.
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
    let untouched = g.field.text.is_empty() || g.field.text == saved_text(g);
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

/// As orientações lidas no campo, como `landed` faz (as cenas, que não pedem).
#[cfg(any(test, feature = "scenes"))]
pub fn landed_guidance(s: &mut State) {
    let g = &mut s.settings.guidance;
    g.saved = s.settings.data.as_ref().and_then(|d| d.guidance.clone());
    g.loaded = true;
    g.field = rune::TextEdit::new(saved_text(g).to_owned());
    g.status = GuidanceStatus::Same;
}

/// O pedido `seq` de ler os ajustes não deu: a tela diz, se ainda é o dela.
pub fn not_read(s: &mut State, seq: Seq) {
    if let Screen::Settings(p) = &mut s.screen
        && p.asked == Some(seq)
    {
        p.asked = None;
        p.failed = true;
    }
}

/// Os programas instalados chegaram.
pub fn installed(s: &mut State, tx: &mut rune::Tx, list: Vec<Installed>) {
    s.settings.installed = Some(list);
    s.settings.looking = false;
    focus_program_if_shown(s, tx);
}

/// «Abrir ajustes» da faixa pediu o foco no primeiro programa: vai quando a lista aparece, com
/// os programas achados e os ajustes lidos (ou a leitura não deu).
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

/// Escolhe o programa: guarda na hora (e o modelo padrão, se nenhum foi guardado). A tela e o
/// menu já mostram a escolha; se o banco não guardar, voltam ao que está guardado.
pub fn choose_provider(s: &mut State, name: &str) {
    let data = s.settings.data.get_or_insert_with(Default::default);
    if data.provider.as_deref() == Some(name) {
        return;
    }
    data.provider = Some(name.to_owned());
    let no_model = data.model.is_none();
    if no_model {
        data.model = Some(DEFAULT_MODEL.into());
    }
    s.settings.failed = None;
    let seq = save(s, Job::SaveProvider(name.to_owned()), Setting::Provider);
    // O modelo é conferido com o programa guardado: só depois que ele for.
    s.settings.model_after = seq.filter(|_| no_model).map(|q| (q, DEFAULT_MODEL.into()));
}

/// Escolhe o modelo, no menu do campo ou dos ajustes: guarda na hora.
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

/// Abre o menu de modelos a partir de `from`, ou fecha se já estava aberto dali.
pub fn toggle_menu(s: &mut State, from: MenuFrom) {
    let m = &mut s.settings.model_menu;
    *m = if *m == Some(from) { None } else { Some(from) };
}

pub fn close_menu(s: &mut State) {
    s.settings.model_menu = None;
}

/// O foco vai ao primeiro programa quando a procura chegar (`installed`).
pub fn focus_program_later(s: &mut State) {
    s.settings.focus_program = true;
}

/// A pessoa escreveu nas orientações.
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

/// «Restaurar o padrão»: o texto do ibid no campo, sem guardar.
pub fn restore_default(s: &mut State) {
    // Como uma edição: `Ctrl Z` no campo traz o texto de antes.
    let f = &mut s.settings.guidance.field;
    f.set_selection(0, f.text.len());
    f.insert(DEFAULT_GUIDANCE);
    edited(s);
}

/// «Guardar» (ou `Ctrl S`): guarda o texto do campo.
pub fn save_guidance(s: &mut State) {
    if !can_save(&s.settings.guidance) {
        return;
    }
    let text = s.settings.guidance.field.text.clone();
    if let Some(seq) = save(s, Job::SaveGuidance(Some(text.clone())), Setting::Guidance) {
        s.settings.guidance.status = GuidanceStatus::Saving(seq, text);
    }
}

/// O ajuste do pedido `seq` foi guardado.
pub fn saved(s: &mut State, seq: Seq, what: Setting) {
    s.settings.saving.remove(&seq);
    if what == Setting::Provider {
        // A escolha nos ajustes vale mais que a da primeira abertura: o cartão sai.
        s.settings.first_run = None;
        if let Some((_, model)) = s.settings.model_after.take_if(|(q, _)| *q == seq) {
            save(s, Job::SaveModel(model), Setting::Model);
        }
    }
    if what == Setting::Guidance {
        guidance_saved(s, seq);
    }
    if s.settings.saving.is_empty() {
        refresh(s);
    }
}

/// O texto enviado pelo pedido `seq` foi guardado; o que a pessoa escreveu depois, não.
fn guidance_saved(s: &mut State, seq: Seq) {
    let g = &mut s.settings.guidance;
    let GuidanceStatus::Saving(q, sent) = &g.status else {
        return;
    };
    if *q != seq {
        return;
    }
    // Igual ao do ibid, fica guardado como o do ibid.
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

/// O pedido `seq` era de guardar um ajuste e não deu: diz onde ele foi pedido (nunca no campo
/// de escrever). O programa e o modelo voltam ao que está guardado.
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
        Setting::Provider | Setting::Model => {
            // Sem o programa, o modelo dele também não.
            s.settings.model_after.take_if(|(q, _)| *q == seq);
            s.settings.failed = Some(what);
        }
    }
    // Uma resposta dos ajustes que chegou enquanto guardava ficou de lado: lê de novo.
    if s.settings.saving.is_empty() {
        refresh(s);
    }
    true
}

/// O que a primeira abertura decidiu: o cartão acima do chat diz; com o programa escolhido, a
/// tela e o menu já o mostram.
pub fn first_run(s: &mut State, decided: FirstRun) {
    if let FirstRun::Chosen { provider, model } = &decided {
        let data = s.settings.data.get_or_insert_with(Default::default);
        data.provider = Some(provider.clone());
        data.model = Some(model.clone());
    }
    s.settings.first_run = Some(decided);
    s.settings.first_run_looking = false;
}

/// «Procurar de novo» no cartão da primeira abertura: uma procura de cada vez.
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

/// `Ctrl S` guarda as orientações, só nesta tela.
pub fn on_key(s: &mut State, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    if !matches!(s.screen, Screen::Settings(_)) || !ev.is_command('s') || ev.mods.alt {
        return false;
    }
    save_guidance(s);
    true
}
