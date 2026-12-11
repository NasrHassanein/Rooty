//! T053: overview view-model — cards/list persistence, empty states, problems panel,
//! "Large config" label above 5,000 hosts, list headers (FR-006, FR-008, FR-008a, FR-037).
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use rooty_app::config_watch::load;
use rooty_app::overview::{EmptyState, LARGE_CONFIG, OverviewModel, display_path};
use rooty_inventory::view_state::ViewState;
use rooty_settings::settings::{ColumnId, SortKey, ViewMode, ViewSettings};
use rooty_sshconfig::Severity;

fn home_with(config: Option<&str>) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().to_owned();
    fs::create_dir(home.join(".ssh")).unwrap();
    let path = home.join(".ssh/config");
    if let Some(text) = config {
        fs::write(&path, text).unwrap();
    }
    (dir, home, path)
}

fn model(config: Option<&str>) -> (tempfile::TempDir, OverviewModel) {
    let (dir, home, path) = home_with(config);
    let mut m = OverviewModel::new(
        ViewState::from_settings(&ViewSettings::default()),
        path.clone(),
        home.clone(),
    );
    m.set_loaded(load(&path, &home));
    (dir, m)
}

fn ids(m: &OverviewModel) -> Vec<&str> {
    m.visible().iter().map(|h| h.id.as_str()).collect()
}

#[test]
fn twelve_hosts_and_a_wildcard_block() {
    let mut text = String::from("Host *\n  User def\n");
    for i in 1..=12 {
        let _ = writeln!(text, "Host h{i:02}");
    }
    let (_d, m) = model(Some(&text));
    assert_eq!(m.visible().len(), 12);
    assert!(
        m.visible()
            .iter()
            .all(|h| h.effective.user.as_deref() == Some("def"))
    );
    assert_eq!(m.empty_state(), None);
}

#[test]
fn empty_states() {
    let (dir, home, path) = home_with(None);
    let mut m = OverviewModel::new(
        ViewState::from_settings(&ViewSettings::default()),
        path.clone(),
        home.clone(),
    );
    assert_eq!(m.empty_state(), Some(EmptyState::Loading));
    m.set_loaded(load(&path, &home));
    assert_eq!(
        m.empty_state(),
        Some(EmptyState::NoConfig { path: path.clone() })
    );
    fs::write(&path, "Host *\n  User x\n").unwrap();
    m.set_loaded(load(&path, &home));
    assert_eq!(m.empty_state(), Some(EmptyState::NoHosts { path }));
    drop(dir);

    let (_d, mut m) = model(Some("Host a\n"));
    m.set_query("zzz");
    assert_eq!(m.empty_state(), Some(EmptyState::NoMatches));
    m.set_query("");
    assert_eq!(m.empty_state(), None);
}

#[test]
fn view_mode_and_sort_are_saved_but_search_is_not() {
    let (_d, mut m) = model(Some(
        "Host b\n  HostName a.example\nHost a\n  HostName b.example\n",
    ));
    assert_eq!(ids(&m), ["a", "b"]);
    assert!(
        !m.update_view(|v| v.search_query = "a".into()),
        "search text is not a saved change"
    );
    assert!(m.update_view(|v| v.view_mode = ViewMode::List));
    assert!(m.is_list());
    assert!(
        !m.update_view(|v| v.view_mode = ViewMode::List),
        "no change"
    );
    m.set_query("");
    assert!(m.update_view(|v| v.sort = SortKey::Hostname));
    assert_eq!(ids(&m), ["b", "a"]);

    let mut saved = ViewSettings::default();
    m.view().to_settings(&mut saved);
    assert_eq!(
        (saved.mode, saved.sort),
        (ViewMode::List, SortKey::Hostname)
    );
    let restored = ViewState::from_settings(&saved);
    assert_eq!(restored.view_mode, ViewMode::List);
    assert_eq!(restored.search_query, "");
}

#[test]
fn search_filters_as_the_user_types_and_uses_recency() {
    let (_d, mut m) = model(Some("Host web-prod-01\nHost web-prod-02\nHost db\n"));
    m.set_query("w");
    assert_eq!(ids(&m), ["web-prod-01", "web-prod-02"]);
    m.set_last_connected(HashMap::from([("web-prod-02".to_owned(), 5)]));
    m.set_query("prd");
    assert_eq!(ids(&m), ["web-prod-02", "web-prod-01"]);
}

#[test]
fn problems_panel_lists_file_and_line() {
    let (_d, m) = model(Some("Host a\n  Port nope\nHost b\nInclude missing.conf\n"));
    let rows = m.problems();
    let summary: Vec<(&str, usize, Severity)> = rows
        .iter()
        .map(|r| (r.message_id, r.line, r.severity))
        .collect();
    assert_eq!(
        summary,
        [
            ("problem-bad-value", 2, Severity::Warning),
            ("problem-include-missing", 4, Severity::Warning)
        ]
    );
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(rows[0].file, format!("~{sep}.ssh{sep}config"));
    assert_eq!(ids(&m), ["a", "b"], "valid hosts still shown");
}

#[cfg(unix)]
#[test]
fn unreadable_config_is_reported_first() {
    use std::os::unix::fs::PermissionsExt as _;
    let (_d, home, path) = home_with(Some("Host a\n"));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&path).is_ok() {
        return; // running as root
    }
    let mut m = OverviewModel::new(
        ViewState::from_settings(&ViewSettings::default()),
        path.clone(),
        home.clone(),
    );
    m.set_loaded(load(&path, &home));
    assert_eq!(m.problems()[0].message_id, "problem-config-unreadable");
    assert_eq!(m.problems()[0].severity, Severity::Error);
}

#[test]
fn large_config_label_above_five_thousand() {
    let make = |n: usize| {
        let mut t = String::new();
        for i in 0..n {
            let _ = writeln!(t, "Host h{i}");
        }
        t
    };
    let (_d, m) = model(Some(&make(LARGE_CONFIG)));
    assert!(!m.is_large());
    let (_d, m) = model(Some(&make(LARGE_CONFIG + 1)));
    assert!(m.is_large());
    assert_eq!(
        m.visible().len(),
        LARGE_CONFIG + 1,
        "still loads completely"
    );
}

#[test]
fn list_headers_hide_metric_columns_without_metrics() {
    let layout = ViewSettings::default().active_layout();
    let cols = ViewState::visible_columns(&layout, false);
    assert_eq!(
        cols,
        [
            ColumnId::Status,
            ColumnId::Alias,
            ColumnId::Hostname,
            ColumnId::User,
            ColumnId::Port,
            ColumnId::Tags
        ]
    );
    assert_eq!(ViewState::visible_columns(&layout, true).len(), 12);
}

#[test]
fn display_path_uses_tilde() {
    let home = Path::new("/home/u");
    assert_eq!(display_path(Path::new("/home/u"), home), "~");
    assert_eq!(
        display_path(Path::new("/etc/ssh/ssh_config"), home),
        "/etc/ssh/ssh_config"
    );
}

#[test]
fn moving_visible_columns_keeps_hidden_ones() {
    use rooty_app::overview::move_visible_column;
    let mut layout = ViewSettings::default().active_layout();
    let visible = ViewState::visible_columns(&layout, false);
    // status alias hostname user port tags | cpu … (hidden)
    move_visible_column(&mut layout, &visible, 4, 1); // port before alias
    assert_eq!(
        &layout.columns[..6],
        [
            ColumnId::Status,
            ColumnId::Port,
            ColumnId::Alias,
            ColumnId::Hostname,
            ColumnId::User,
            ColumnId::Tags
        ]
    );
    let visible = ViewState::visible_columns(&layout, false);
    move_visible_column(&mut layout, &visible, 0, 5); // status to the end of the visible ones
    assert_eq!(
        &layout.columns[..6],
        [
            ColumnId::Port,
            ColumnId::Alias,
            ColumnId::Hostname,
            ColumnId::User,
            ColumnId::Tags,
            ColumnId::Status
        ]
    );
    assert_eq!(layout.columns.len(), 12, "hidden columns kept");
    move_visible_column(&mut layout, &visible, 9, 0); // out of range: ignored
    assert_eq!(layout.columns.len(), 12);
}
