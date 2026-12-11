//! T051: column layouts — Default undeletable, alias required, widths 40–800, active
//! layout fallback, and saving through the store (FR-008, FR-008a).
#![allow(clippy::unwrap_used)]

use std::time::SystemTime;

use rooty_settings::columns::LayoutError;
use rooty_settings::settings::{
    ColumnId, ColumnLayout, DEFAULT_NAME, SCHEMA_VERSION, SortKey, ViewMode, ViewSettings,
};
use rooty_settings::view_state::update_view;
use rooty_settings::{AppSettings, Store, VersionedFile};

#[test]
fn default_layout_lists_every_column_and_cannot_be_deleted_or_renamed() {
    let mut v = ViewSettings::default();
    assert_eq!(v.active_layout().columns, ColumnId::ALL);
    assert_eq!(
        v.delete_layout(DEFAULT_NAME),
        Err(LayoutError::DefaultIsFixed)
    );
    assert_eq!(
        v.rename_layout(DEFAULT_NAME, "x"),
        Err(LayoutError::DefaultIsFixed)
    );
    assert_eq!(v.delete_layout("nope"), Err(LayoutError::NotFound));
}

#[test]
fn alias_cannot_be_hidden_and_others_can() {
    let mut l = ColumnLayout::default();
    assert_eq!(
        l.set_visible(ColumnId::Alias, false),
        Err(LayoutError::AliasRequired)
    );
    l.set_visible(ColumnId::Port, false).unwrap();
    assert!(!l.is_visible(ColumnId::Port));
    l.set_visible(ColumnId::Port, true).unwrap();
    assert_eq!(
        l.columns.last(),
        Some(&ColumnId::Port),
        "shown again at the end"
    );
    l.set_visible(ColumnId::Port, true).unwrap();
    assert_eq!(
        l.columns.iter().filter(|c| **c == ColumnId::Port).count(),
        1,
        "no duplicates"
    );
}

#[test]
fn reorder_and_widths_are_clamped() {
    let mut l = ColumnLayout::default();
    l.move_column(ColumnId::Hostname, 0);
    assert_eq!(&l.columns[..2], [ColumnId::Hostname, ColumnId::Status]);
    l.move_column(ColumnId::Status, 99);
    assert_eq!(l.columns.last(), Some(&ColumnId::Status));
    l.set_width(ColumnId::Alias, Some(10));
    l.set_width(ColumnId::User, Some(5000));
    l.set_width(ColumnId::Port, Some(120));
    assert_eq!(
        (
            l.widths[&ColumnId::Alias],
            l.widths[&ColumnId::User],
            l.widths[&ColumnId::Port]
        ),
        (40, 800, 120)
    );
    l.set_width(ColumnId::Port, None);
    assert!(!l.widths.contains_key(&ColumnId::Port));
}

#[test]
fn named_layouts_save_switch_rename_delete() {
    let mut v = ViewSettings::default();
    let mut compact = v.active_layout();
    compact.set_visible(ColumnId::Tags, false).unwrap();
    assert_eq!(
        v.save_layout_as("  ", compact.clone(), false),
        Err(LayoutError::BadName)
    );
    assert_eq!(
        v.save_layout_as(&"x".repeat(41), compact.clone(), false),
        Err(LayoutError::BadName)
    );
    v.save_layout_as(" Compact ", compact.clone(), false)
        .unwrap();
    assert_eq!(v.active_column_layout, "Compact");
    assert_eq!(
        v.save_layout_as("Compact", compact.clone(), false),
        Err(LayoutError::NameTaken)
    );
    v.save_layout_as("Compact", compact, true).unwrap();
    v.edit_active_layout(|l| l.set_width(ColumnId::Alias, Some(200)));
    assert_eq!(v.column_layouts["Compact"].widths[&ColumnId::Alias], 200);
    assert_eq!(
        v.column_layouts[DEFAULT_NAME],
        ColumnLayout::default(),
        "Default untouched"
    );
    v.rename_layout("Compact", "Small").unwrap();
    assert_eq!(v.active_column_layout, "Small");
    assert_eq!(v.switch_layout("Compact"), Err(LayoutError::NotFound));
    v.delete_layout("Small").unwrap();
    assert_eq!(
        v.active_column_layout, DEFAULT_NAME,
        "falls back to Default"
    );
}

#[test]
fn missing_active_layout_falls_back_to_default() {
    let mut v = ViewSettings {
        active_column_layout: "Gone".into(),
        ..ViewSettings::default()
    };
    assert_eq!(v.active_layout(), ColumnLayout::default());
    v.edit_active_layout(|l| l.set_width(ColumnId::Alias, Some(100)));
    assert_eq!(v.active_column_layout, DEFAULT_NAME);
}

#[test]
fn view_changes_survive_a_restart_and_keep_unknown_keys() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    std::fs::write(&path, "schema_version = 1\n[view]\nfuture_key = 7\n[view.column_layouts.Mine]\ncolumns = [\"alias\"]\nfuture = true\n").unwrap();
    let open = || {
        Store::open(
            VersionedFile::new(&path, SCHEMA_VERSION),
            SystemTime::now(),
            |_, _| {},
        )
        .0
    };
    let mut store = open();
    let (mut prefs, _) = AppSettings::from_table(store.table());
    update_view(&mut store, &mut prefs, |v| v.switch_layout(DEFAULT_NAME)).unwrap();
    assert!(!store.is_dirty(), "no change, nothing to save");
    update_view(&mut store, &mut prefs, |v| {
        v.mode = ViewMode::List;
        v.sort = SortKey::Column(ColumnId::Port);
        v.sort_descending = true;
        v.switch_layout("Mine").unwrap();
        v.edit_active_layout(|l| l.set_visible(ColumnId::User, true))
            .unwrap();
    });
    store.flush().unwrap();

    let store = open();
    let (again, warnings) = AppSettings::from_table(store.table());
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(again.view, prefs.view);
    assert_eq!(
        again.view.column_layouts["Mine"].columns,
        [ColumnId::Alias, ColumnId::User]
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("future_key = 7") && text.contains("future = true"),
        "{text}"
    );
}
