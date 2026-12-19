//! Casos de uso centrais: capturar, organizar com o modelo, responder perguntas, desfazer e refazer,
//! ligar repositórios e ler issues e PRs.

mod batch;
mod capture;
mod delete;
mod entities;
mod gather;
mod lines;
mod move_claim;
mod pages;
mod question;
mod repos;
mod search;
mod sidebar;
mod standing;
mod structure;
#[cfg(test)]
mod tests;
mod timeline;
mod undo;
mod upkeep;

pub use capture::{CaptureError, capture};
pub use delete::purge;
pub use entities::{MergeError, NameError, create_person, create_project, merge, valid_name};
pub use lines::item_lines;
pub use move_claim::{MoveError, move_claim};
pub use pages::{find, inbox_id, item_page, project_page};
pub use question::{answer, dismiss};
pub use repos::{ReadReport, RepoError, import_repo, link_repo, read_host, unlink_repo};
pub use search::search;
pub(crate) use sidebar::sidebar_row;
pub use sidebar::{SidebarRow, mention_source, sidebar};
pub(crate) use standing::standings;
pub use structure::{
    DETAIL_CAP, FailureDetail, StructureOutcome, retry, retryable, structure_message,
    structure_next,
};
pub use timeline::{PurgePreview, card_of, purge_preview, timeline};
pub use undo::{UndoError, redo_message, undo_message};
pub(crate) use undo::{redo_plan, undo_plan};
pub use upkeep::{gone, mark_internal, oldest_read, purge_touches, stalled};
