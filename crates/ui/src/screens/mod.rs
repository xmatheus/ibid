//! The state of each screen besides the chat: what it shows, what it asked of the worker and what
//! the person opened in it. A screen reads another's state only through the functions it exports.

pub mod color;
pub mod complete;
pub mod deleted;
pub mod history;
pub mod item;
pub mod new_project;
pub mod palette;
pub mod picker;
pub mod project;
pub mod project_acts;
pub mod project_head;
pub mod settings;
pub mod todo;
pub mod viewer;
pub mod width;
