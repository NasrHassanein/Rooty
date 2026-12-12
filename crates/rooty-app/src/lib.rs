//! Rooty's application layer: app-wide state and logic that the GPUI views render. Kept in a
//! library so it can be tested without a window.
#![deny(missing_docs)]

pub mod actions;
pub mod app_state;
pub mod command_palette;
pub mod config_watch;
pub mod connect;
pub mod crash;
pub mod focus;
pub mod group_header;
pub mod history_store;
pub mod host_details;
pub mod host_history;
pub mod host_switcher;
pub mod i18n;
pub mod launch;
pub mod link_registration;
pub mod logging;
pub mod metrics_controls;
pub mod metrics_display;
pub mod metrics_hub;
pub mod notices;
pub mod os_appearance;
pub mod os_session;
pub mod overview;
pub mod power;
pub mod reset;
pub mod restore;
pub mod save_monitor;
pub mod secret_prompt;
pub mod sessions;
pub mod settings_credentials;
pub mod settings_general;
pub mod settings_keymap;
pub mod settings_terminal;
pub mod single_instance;
pub mod startup;
pub mod tabs;
pub mod tag_editor;
pub mod theme;
pub mod tray;
pub mod update_flow;
pub mod update_guard;
pub mod updater;
pub mod views;
pub mod welcome;
