//! T019: every key, default and range in contracts/settings-schema.md (FR-027).
#![allow(clippy::unwrap_used)]

use rooty_settings::AppSettings;
use rooty_settings::settings::{
    AppearanceMode, ClipboardWrite, CloseBehavior, ColumnId, CrashReports, CursorStyle,
    DEFAULT_NAME, Grouping, LogLevel, PasteWarning, RestoreTabs, SortKey, ViewMode, Warning,
};
use toml::Table;

fn read(text: &str) -> (AppSettings, Vec<Warning>) {
    AppSettings::from_table(&text.parse::<Table>().unwrap())
}

fn warned(w: &[Warning], key: &str) -> bool {
    w.iter().any(|w| w.key == key)
}

#[test]
fn empty_file_gives_every_documented_default() {
    let (s, w) = read("");
    assert_eq!(w.len(), 0, "{w:?}");
    assert_eq!(s.ssh_config_path, "");
    assert_eq!(s.ssh_binary, "");
    assert_eq!(s.view.mode, ViewMode::Cards);
    assert_eq!(s.view.grouping, Grouping::None);
    assert_eq!(s.view.sort, SortKey::Alias);
    assert!(!s.view.sort_descending);
    assert_eq!(s.view.active_column_layout, DEFAULT_NAME);
    assert_eq!(s.view.column_layouts[DEFAULT_NAME].columns, ColumnId::ALL);
    assert_eq!(ColumnId::ALL.len(), 12);
    assert_eq!(s.view.column_layouts[DEFAULT_NAME].widths.len(), 0);
    assert_eq!(s.view.collapsed_groups.len(), 0);
    assert!(!s.metrics.enabled);
    assert_eq!(s.metrics.interval_secs, 60);
    assert!(!s.metrics.paused);
    assert!(s.metrics.power_saving);
    assert_eq!(s.metrics.max_concurrent_probes, 8);
    assert_eq!(
        (
            s.metrics.thresholds.cpu,
            s.metrics.thresholds.memory,
            s.metrics.thresholds.disk
        ),
        (90, 90, 90)
    );
    assert_eq!(s.appearance_mode, AppearanceMode::System);
    assert_eq!(s.accent, "system");
    assert_eq!(s.close_behavior, CloseBehavior::Quit);
    assert_eq!(s.restore_tabs, RestoreTabs::Ask);
    assert_eq!(s.terminal.scrollback_lines, 10_000);
    assert_eq!(s.terminal.default_profile, DEFAULT_NAME);
    assert!(s.terminal.announce_output);
    let p = &s.terminal.profiles[DEFAULT_NAME];
    assert_eq!((p.font_family.as_str(), p.font_size), ("", 13));
    assert_eq!(p.theme, "rooty-classic");
    assert_eq!(p.cursor, CursorStyle::Block);
    assert!(p.cursor_blink);
    assert!(s.updates_enabled);
    assert_eq!(s.log_level, LogLevel::Info);
    assert_eq!(s.debug_until, "");
    assert_eq!(s.crash_reports, CrashReports::Unset);
    assert!(!s.welcome_shown);
    assert!(!s.link_handler);
    assert_eq!(s, AppSettings::default());
}

const CONTRACT_EXAMPLE: &str = r#"
[ssh]
config_path = "/etc/ssh/custom"
ssh_binary = "/opt/bin/ssh"

[view]
mode = "list"
grouping = "domain"
sort = "column:cpu"
sort_descending = true
active_column_layout = "Ops"

[view.column_layouts."Ops"]
columns = ["status", "alias", "cpu"]
widths = { alias = 200, cpu = 80 }

[view.state]
collapsed_groups = ["tag:prod", "untagged"]

[metrics]
enabled = true
interval_secs = 30
paused = true
power_saving = false
max_concurrent_probes = 4
thresholds = { cpu = 95, memory = 80, disk = 70 }

[metrics.groups."tag:prod"]
enabled = true
interval_secs = 15

[metrics.hosts."web1"]
enabled = false
thresholds = { memory = 97 }

[appearance]
mode = "dark"
accent = "purple"

[window]
close_behavior = "tray"
restore_tabs = "never"

[terminal]
scrollback_lines = 5000
default_profile = "Production"
announce_output = false

[terminal.profiles."Production"]
theme = "imported:red-alert"

[terminal.hosts."web1"]
profile = "Production"
clipboard_write = "allow"
paste_warning = "off"

[updates]
enabled = false

[diagnostics]
log_level = "debug"
debug_until = "2026-12-12T10:15:00Z"
crash_reports = "on"

[ui]
welcome_shown = true

[integration]
link_handler = true
"#;

#[test]
fn contract_example_reads_every_key() {
    let (s, w) = read(CONTRACT_EXAMPLE);
    assert_eq!(w.len(), 0, "{w:?}");
    assert_eq!(s.ssh_config_path, "/etc/ssh/custom");
    assert_eq!(s.ssh_binary, "/opt/bin/ssh");
    assert_eq!(s.view.mode, ViewMode::List);
    assert_eq!(s.view.grouping, Grouping::Domain);
    assert_eq!(s.view.sort, SortKey::Column(ColumnId::Cpu));
    assert!(s.view.sort_descending);
    assert_eq!(s.view.active_column_layout, "Ops");
    let ops = &s.view.column_layouts["Ops"];
    assert_eq!(
        ops.columns,
        [ColumnId::Status, ColumnId::Alias, ColumnId::Cpu]
    );
    assert_eq!(ops.widths[&ColumnId::Alias], 200);
    assert!(
        s.view.column_layouts.contains_key(DEFAULT_NAME),
        "Default always exists"
    );
    assert_eq!(s.view.collapsed_groups, ["tag:prod", "untagged"]);
    assert!(s.metrics.enabled && s.metrics.paused && !s.metrics.power_saving);
    assert_eq!(
        (s.metrics.interval_secs, s.metrics.max_concurrent_probes),
        (30, 4)
    );
    assert_eq!(s.metrics.thresholds.disk, 70);
    assert_eq!(s.metrics.groups["tag:prod"].interval_secs, Some(15));
    let web1 = &s.metrics.hosts["web1"];
    assert_eq!(web1.enabled, Some(false));
    assert_eq!(
        (web1.thresholds.memory, web1.thresholds.cpu),
        (Some(97), None)
    );
    assert_eq!(s.appearance_mode, AppearanceMode::Dark);
    assert_eq!(s.accent, "purple");
    assert_eq!(s.close_behavior, CloseBehavior::Tray);
    assert_eq!(s.restore_tabs, RestoreTabs::Never);
    assert_eq!(s.terminal.scrollback_lines, 5000);
    assert_eq!(s.terminal.default_profile, "Production");
    assert!(!s.terminal.announce_output);
    assert_eq!(
        s.terminal.profiles["Production"].theme,
        "imported:red-alert"
    );
    assert_eq!(
        s.terminal.profiles["Production"].font_size, 13,
        "missing keys take defaults"
    );
    let h = &s.terminal.hosts["web1"];
    assert_eq!(h.profile.as_deref(), Some("Production"));
    assert_eq!(h.clipboard_write, ClipboardWrite::Allow);
    assert_eq!(h.paste_warning, PasteWarning::Off);
    assert!(!s.updates_enabled);
    assert_eq!(s.log_level, LogLevel::Debug);
    assert_eq!(s.debug_until, "2026-12-12T10:15:00Z");
    assert_eq!(s.crash_reports, CrashReports::On);
    assert!(s.welcome_shown && s.link_handler);
}

#[test]
fn write_then_read_gives_the_same_settings() {
    let (s, _) = read(CONTRACT_EXAMPLE);
    let text = toml::to_string(&s.to_table()).unwrap();
    let (again, w) = read(&text);
    assert_eq!(w.len(), 0, "{w:?}\n{text}");
    assert_eq!(again, s);
}

#[test]
fn out_of_range_values_fall_back_to_defaults_with_warnings() {
    let cases: &[(&str, &str)] = &[
        ("[metrics]\ninterval_secs = 9", "metrics.interval_secs"),
        (
            "[metrics]\nmax_concurrent_probes = 0",
            "metrics.max_concurrent_probes",
        ),
        (
            "[metrics]\nmax_concurrent_probes = 33",
            "metrics.max_concurrent_probes",
        ),
        (
            "[metrics]\nthresholds = { cpu = 49 }",
            "metrics.thresholds.cpu",
        ),
        (
            "[metrics]\nthresholds = { disk = 101 }",
            "metrics.thresholds.disk",
        ),
        (
            "[metrics.hosts.web1]\nthresholds = { memory = 20 }",
            "metrics.hosts.web1.thresholds.memory",
        ),
        (
            "[metrics.groups.g]\ninterval_secs = 5",
            "metrics.groups.g.interval_secs",
        ),
        (
            "[terminal]\nscrollback_lines = 999",
            "terminal.scrollback_lines",
        ),
        (
            "[terminal]\nscrollback_lines = 100001",
            "terminal.scrollback_lines",
        ),
        (
            "[terminal.profiles.Default]\nfont_size = 5",
            "terminal.profiles.Default.font_size",
        ),
        (
            "[terminal.profiles.Default]\nfont_size = 73",
            "terminal.profiles.Default.font_size",
        ),
        (
            "[view.column_layouts.Default]\nwidths = { alias = 39 }",
            "view.column_layouts.Default.widths.alias",
        ),
        (
            "[view.column_layouts.Default]\nwidths = { alias = 801 }",
            "view.column_layouts.Default.widths.alias",
        ),
    ];
    for (text, key) in cases {
        let (s, w) = read(text);
        assert!(warned(&w, key), "{text}: {w:?}");
        let (d, _) = read("");
        assert_eq!(s.metrics.interval_secs, d.metrics.interval_secs);
        assert_eq!(
            s.metrics.max_concurrent_probes,
            d.metrics.max_concurrent_probes
        );
        assert_eq!(s.metrics.thresholds, d.metrics.thresholds);
        assert_eq!(s.terminal.scrollback_lines, d.terminal.scrollback_lines);
        assert_eq!(s.terminal.profiles[DEFAULT_NAME].font_size, 13);
        assert_eq!(s.view.column_layouts[DEFAULT_NAME].widths.len(), 0);
    }
    // Range edges are accepted.
    let (s, w) = read(
        "[metrics]\ninterval_secs = 10\nmax_concurrent_probes = 32\nthresholds = { cpu = 50, disk = 100 }\n\
         [terminal]\nscrollback_lines = 100000\n",
    );
    assert_eq!(w.len(), 0, "{w:?}");
    assert_eq!(
        (s.metrics.interval_secs, s.metrics.thresholds.cpu),
        (10, 50)
    );
}

#[test]
fn wrong_types_and_unknown_choices_fall_back_with_warnings() {
    let cases: &[(&str, &str)] = &[
        ("[view]\nmode = \"grid\"", "view.mode"),
        ("[view]\ngrouping = 3", "view.grouping"),
        ("[view]\nsort = \"column:nope\"", "view.sort"),
        ("[view]\nsort_descending = \"yes\"", "view.sort_descending"),
        ("[appearance]\nmode = \"sepia\"", "appearance.mode"),
        ("[appearance]\naccent = \"Not An Id\"", "appearance.accent"),
        (
            "[window]\nclose_behavior = \"hide\"",
            "window.close_behavior",
        ),
        (
            "[diagnostics]\ndebug_until = \"tomorrow\"",
            "diagnostics.debug_until",
        ),
        (
            "[diagnostics]\ncrash_reports = \"maybe\"",
            "diagnostics.crash_reports",
        ),
        (
            "[terminal.hosts.web1]\nclipboard_write = \"sometimes\"",
            "terminal.hosts.web1.clipboard_write",
        ),
        ("metrics = 5", "metrics"),
        (
            "[view]\nactive_column_layout = \"Missing\"",
            "view.active_column_layout",
        ),
        (
            "[terminal]\ndefault_profile = \"Missing\"",
            "terminal.default_profile",
        ),
    ];
    for (text, key) in cases {
        let (s, w) = read(text);
        assert!(warned(&w, key), "{text}: {w:?}");
        assert_eq!(s.view.mode, ViewMode::Cards);
        assert_eq!(s.view.active_column_layout, DEFAULT_NAME);
        assert_eq!(s.terminal.default_profile, DEFAULT_NAME);
    }
}

#[test]
fn column_layout_rules() {
    let (s, w) = read(
        "[view.column_layouts.Mine]\ncolumns = [\"cpu\", \"cpu\", \"bogus\"]\n\
         [view.column_layouts.\"\"]\ncolumns = [\"alias\"]\n\
         [view.column_layouts.\"0123456789012345678901234567890123456789x\"]\ncolumns = [\"alias\"]\n",
    );
    let mine = &s.view.column_layouts["Mine"];
    assert_eq!(
        mine.columns,
        [ColumnId::Alias, ColumnId::Cpu],
        "alias added, duplicates dropped"
    );
    assert!(warned(&w, "view.column_layouts.Mine.columns"));
    assert_eq!(
        s.view.column_layouts.len(),
        2,
        "bad names dropped: {:?}",
        s.view.column_layouts.keys()
    );
}

#[test]
fn thresholds_are_not_allowed_for_groups() {
    let (s, w) = read("[metrics.groups.\"tag:prod\"]\nenabled = true\nthresholds = { cpu = 95 }\n");
    assert!(warned(&w, "metrics.groups.tag:prod.thresholds"));
    assert_eq!(s.metrics.groups["tag:prod"].enabled, Some(true));
    let out = toml::to_string(&s.to_table()).unwrap();
    assert!(!out.contains("95"), "{out}");
}

#[test]
fn unknown_keys_are_kept_on_rewrite_and_invalid_values_are_replaced() {
    let (s, _) = read(
        "future_top = 1\n[view]\nmode = \"grid\"\nfuture_view = \"x\"\n\
         [metrics.hosts.web1]\nenabled = true\nfuture_host = 2\n[newsection]\na = 1\n",
    );
    let t = s.to_table();
    assert_eq!(t["future_top"].as_integer(), Some(1));
    assert_eq!(t["view"]["future_view"].as_str(), Some("x"));
    assert_eq!(
        t["view"]["mode"].as_str(),
        Some("cards"),
        "invalid value replaced by default"
    );
    assert_eq!(
        t["metrics"]["hosts"]["web1"]["future_host"].as_integer(),
        Some(2)
    );
    assert_eq!(t["newsection"]["a"].as_integer(), Some(1));
}

#[test]
fn removed_entries_disappear_with_their_unknown_keys() {
    let (mut s, _) = read(
        "[metrics.hosts.web1]\nenabled = true\nfuture = 1\n[metrics.hosts.web2]\nenabled = true\n",
    );
    s.metrics.hosts.remove("web1");
    s.metrics.hosts.get_mut("web2").unwrap().enabled = None;
    let t = s.to_table();
    let hosts = t["metrics"]["hosts"].as_table().unwrap();
    assert!(!hosts.contains_key("web1"));
    assert!(!hosts["web2"].as_table().unwrap().contains_key("enabled"));
}

#[test]
fn orphaned_since_is_read_and_written() {
    let text = "[terminal.hosts.old]\norphaned_since = \"2026-11-01T00:00:00Z\"\n\
                [metrics.hosts.old]\norphaned_since = \"2026-11-01T00:00:00Z\"\n";
    let (s, w) = read(text);
    assert_eq!(w.len(), 0, "{w:?}");
    assert_eq!(
        s.terminal.hosts["old"].orphaned_since.as_deref(),
        Some("2026-11-01T00:00:00Z")
    );
    let (again, _) = AppSettings::from_table(&s.to_table());
    assert_eq!(again, s);
}
