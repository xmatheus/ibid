//! Ajudas dos testes de tela: o app sem janela, a 1280×800. O ambiente é vazio: nenhum teste
//! chega ao banco real.

use rune::{ElementInfo, Env, Runtime};

use crate::app::{SIZE, app};
use crate::i18n::Lang;
use crate::state::{Screen, State};

pub fn state(screen: Screen) -> State {
    State {
        screen,
        lang: Lang::Pt,
        db: None,
        open_folder: |_| true,
        folder_failed: false,
        env: Box::new(|_| None),
        data_dir: || None,
        handle: None,
    }
}

pub fn rt(state: State) -> Runtime<State> {
    rt_in(state, false)
}

pub fn rt_in(state: State, dark: bool) -> Runtime<State> {
    rt_sized(state, SIZE, dark)
}

pub fn rt_sized(state: State, size: (f32, f32), dark: bool) -> Runtime<State> {
    let mut rt = app(move |_| state).headless_runtime(size, Env::new(dark, 1.0));
    rt.frame(0.0);
    rt
}

/// O elemento de chave `key` no último quadro.
pub fn el(rt: &Runtime<State>, key: &str) -> ElementInfo {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("sem elemento «{key}»"))
}

/// O texto de um elemento de texto, ou o do primeiro texto dentro dele (um botão), sem os
/// isolamentos bidirecionais que o Rune põe em volta das marcações.
pub fn text_of(rt: &Runtime<State>, key: &str) -> String {
    let at = el(rt, key);
    let text = at.text.clone().or_else(|| {
        rt.elements()
            .into_iter()
            .find(|e| e.path.starts_with(&at.path) && e.path != at.path && e.text.is_some())
            .and_then(|e| e.text)
    });
    text.unwrap_or_default()
        .replace(['\u{2068}', '\u{2069}'], "")
}

pub fn click(rt: &mut Runtime<State>, key: &str) {
    rt.click(key);
    rt.frame(0.016);
}

/// A chave de uma peça de uma mensagem: `msg-<uuid>`.
pub fn key(prefix: &str, id: ibid_core::ids::MessageId) -> String {
    format!("{prefix}-{}", id.0)
}

/// O chat de `chat` numa janela de 1280×800, tema claro.
pub fn chat_rt(chat: crate::state::Chat) -> Runtime<State> {
    rt(state(Screen::Chat(Box::new(chat))))
}

/// O chat dentro do estado.
pub fn chat_of(rt: &Runtime<State>) -> &crate::state::Chat {
    match &rt.state.screen {
        Screen::Chat(c) => c,
        Screen::Fatal(e) => panic!("tela de erro: {e:?}"),
    }
}

/// O chat dentro do estado, para mudar.
pub fn chat_mut(rt: &mut Runtime<State>) -> &mut crate::state::Chat {
    match &mut rt.state.screen {
        Screen::Chat(c) => c,
        Screen::Fatal(e) => panic!("tela de erro: {e:?}"),
    }
}
