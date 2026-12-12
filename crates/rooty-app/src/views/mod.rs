//! GPUI views. They draw state held elsewhere (`AppState`, view models) and turn input into
//! actions; logic that can be tested without a window lives outside this module.

pub mod command_palette;
pub mod dialogs;
pub mod group_header;
pub mod host_card;
pub mod host_details;
pub mod host_history;
pub mod host_list;
pub mod host_switcher;
pub mod metrics_controls;
pub mod notice_area;
pub mod overview;
pub mod root;
pub mod settings;
pub mod settings_credentials;
pub mod settings_data;
pub mod settings_general;
pub mod settings_keymap;
pub mod settings_terminal;
pub mod status_area;
pub mod tabs;
pub mod tag_editor;
pub mod terminal_tab;
pub mod theme;
pub mod welcome;
