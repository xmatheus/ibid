//! Casos de uso centrais: capturar, organizar com o modelo, responder perguntas, desfazer e refazer.

mod batch;
mod capture;
mod gather;
mod question;
mod structure;
#[cfg(test)]
mod tests;
mod undo;

pub use capture::capture;
pub use question::{answer, dismiss};
pub use structure::{StructureOutcome, retry, structure_next};
pub use undo::{UndoError, redo_message, undo_message};
