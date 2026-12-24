//! View GPUI. Mỗi file một view; `shell` ghép lại và nhận mọi action.

pub mod commands;
pub mod context_menu;
pub mod dialogs;
pub mod drag_layer;
pub mod fatal;
pub mod home;
pub mod panes;
pub mod pdf;
pub mod placeholder;
pub mod popup;
pub mod project_menu;
pub mod quick_open;
pub mod settings;
pub mod shell;
pub mod shell_actions;
pub mod sidebar;
pub mod tabs;
pub mod titlebar;
pub mod toast;
pub mod welcome;

pub use shell::Shell;
