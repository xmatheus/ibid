//! Casos de uso centrais: capturar uma mensagem e organizá-la com o modelo.

mod capture;
mod gather;
mod structure;
#[cfg(test)]
mod tests;

pub use capture::capture;
pub use structure::{StructureOutcome, retry, structure_next};
