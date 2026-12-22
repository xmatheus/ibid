//! Core use cases: capture, organize with the model, answer questions, undo and redo, link
//! repositories and read issues and PRs.

mod batch;
mod capture;
mod delete;
mod deleted;
mod edit_claim;
mod entities;
mod gather;
mod item;
mod lines;
mod move_claim;
mod outline;
mod pages;
mod project_trash;
mod question;
mod repos;
mod search;
mod settings;
mod sidebar;
mod standing;
mod structure;
#[cfg(test)]
mod tests;
mod timeline;
mod todo;
mod undo;
mod upkeep;

pub use capture::{CaptureError, capture};
pub use delete::purge;
pub use deleted::deleted;
pub use edit_claim::{EditError, edit_claim};
pub use entities::{
    ColorError, MergeError, NameError, create_person, create_project, merge, project_name_problem,
    rename_project, set_project_color, valid_name,
};
pub use item::{
    ItemError, conclude_item, delete_item, reopen_item, restore_item, retract_item, unreplace_item,
};
pub(crate) use item::{conclude_plan, reopen_plan, restore_plan, retract_plan, unreplace_plan};
pub use lines::item_lines;
pub use move_claim::{MoveError, move_claim};
pub use pages::{find, inbox_id, inbox_or_new, item_page, project_page};
pub use project_trash::{
    ProjectTrashError, delete_project, rename_and_restore_project, restore_project,
    shared_with_live_projects,
};
pub use question::{answer, dismiss};
pub use repos::{
    ImportError, ListError, ReadReport, RepoError, RepoRow, Taken, import_and_read, import_repo,
    importable, link_and_read, link_repo, read_host, read_items, unlink_repo,
};
pub use search::search;
pub use settings::{
    GuidanceError, ItemOpening, PageOrder, ThemeChoice, collapsed_groups, content_width, guidance,
    item_opening, last_custom_color, model, page_order, provider, reset_guidance, save_collapsed,
    save_content_width, save_guidance, save_item_opening, save_model, save_page_order,
    save_provider, save_sidebar_hidden, save_theme_choice, sidebar_hidden, switch_provider,
    theme_choice,
};
pub(crate) use sidebar::sidebar_row;
pub use sidebar::{SidebarRow, mention_source, sidebar, sidebar_rows};
pub(crate) use standing::{in_force, restore_conflict, standings};
pub use structure::{
    DETAIL_CAP, FailureDetail, StructureOutcome, mentions_to_read, retry, retryable,
    structure_message, structure_next,
};
pub use timeline::{PurgePreview, card_of, purge_preview, timeline, timeline_from};
pub use todo::{TodoGroup, TodoSection, TodoWant, todo, todo_due};
pub use undo::{UndoError, redo_message, undo_message};
pub use upkeep::{gone, mark_cancelled, mark_internal, oldest_read, purge_touches, stalled};
