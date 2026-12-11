//! Rooty's application layer: app-wide state and logic that the GPUI views render. Kept in a
//! library so it can be tested without a window.
#![deny(missing_docs)]

pub mod focus;
pub mod i18n;
pub mod logging;
pub mod notices;
pub mod os_session;
pub mod save_monitor;
pub mod single_instance;
pub mod theme;
