//! A janela do ibid em Rune. `main.rs` só liga as peças e abre a janela.

pub mod app;
pub mod attach;
#[cfg(test)]
mod boards_test;
pub mod compose;
pub mod compose_text;
pub mod events;
pub mod health;
pub mod i18n;
#[path = "../assets/icons.rs"]
pub mod icons;
pub mod load;
#[cfg(any(test, feature = "scenes"))]
pub mod sample;
pub mod state;
#[cfg(test)]
mod testing;
pub mod theme;
pub mod view;
pub mod worker;
