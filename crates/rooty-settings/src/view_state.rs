//! Saving view changes (FR-008, FR-008a): the overview edits [`ViewSettings`] through
//! [`update_view`], which keeps the in-memory settings and the store's table in step.
//! The store is written by the normal save path (research R31), not on every change.

use crate::settings::{AppSettings, ViewSettings};
use crate::versioned::Store;

/// Applies `change` to the view settings and marks the store unsaved. Unknown keys in the
/// file are kept.
pub fn update_view<T>(
    store: &mut Store,
    settings: &mut AppSettings,
    change: impl FnOnce(&mut ViewSettings) -> T,
) -> T {
    update_settings(store, settings, |s| change(&mut s.view))
}

/// Applies `change` to the preferences and writes them into `store` only if something
/// changed, so an unchanged value does not mark the file dirty.
pub fn update_settings<T>(
    store: &mut Store,
    settings: &mut AppSettings,
    change: impl FnOnce(&mut AppSettings) -> T,
) -> T {
    let before = settings.clone();
    let out = change(settings);
    if *settings != before {
        let table = settings.to_table();
        store.update(|t| *t = table);
    }
    out
}
