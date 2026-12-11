//! GPUI views. They draw state held elsewhere (`AppState`, view models) and turn input into
//! actions; logic that can be tested without a window lives outside this module.

pub mod command_palette;
pub mod notice_area;
pub mod root;
pub mod theme;
