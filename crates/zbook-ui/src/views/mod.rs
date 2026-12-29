//! View GPUI. Mỗi file một view; `shell` ghép lại và nhận mọi action.

pub mod ai;
pub mod clear_book;
pub mod commands;
pub mod context_menu;
pub mod dialogs;
pub mod drag_layer;
mod export;
pub mod fatal;
pub mod find;
pub mod home;
pub mod jobs;
pub mod lights;
pub mod move_to;
pub mod note;
pub mod panes;
pub mod pdf;
pub mod placeholder;
pub mod popup;
pub mod progress;
pub mod project_menu;
pub mod quick_open;
pub mod search_panel;
pub mod settings;
pub mod setup;
pub mod shell;
pub mod shell_actions;
pub mod sidebar;
pub mod start;
pub mod tabs;
pub mod titlebar;
pub mod toast;
pub mod welcome;

pub use shell::Shell;
