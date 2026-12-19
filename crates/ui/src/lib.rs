//! A janela do ibid em Rune. `main.rs` só liga as peças e abre a janela.

pub mod app;
pub mod compose;
pub mod i18n;
#[path = "../assets/icons.rs"]
pub mod icons;
pub mod state;
#[cfg(test)]
mod testing;
pub mod theme;
pub mod view;
