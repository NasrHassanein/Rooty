//! `settings.toml`: every user preference (FR-027; contracts/settings-schema.md).
//!
//! Reading never fails. Missing keys take defaults; a value of the wrong type or out of range
//! is replaced by its default and reported as a [`Warning`] (the caller logs it). Keys Rooty
//! does not know are kept in [`AppSettings::extra`] and written back unchanged.

// The section readers use short names throughout: r = reader, t = table, p = key path,
// d = defaults.
#![allow(clippy::many_single_char_names)]

use std::collections::BTreeMap;

use toml::{Table, Value};

/// A value that was ignored while reading, with the key path and the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// Dotted key path, for example `metrics.interval_secs`.
    pub key: String,
    /// What was wrong, for the log.
    pub reason: String,
}

/// Declares a string-valued setting with its TOML spellings and default.
macro_rules! choice {
    ($(#[$m:meta])* $name:ident { $($var:ident = $text:literal),+ $(,)? } default $def:ident) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name {
            $(#[doc = concat!("`", $text, "`")] $var,)+
        }
        impl Default for $name {
            fn default() -> Self {
                Self::$def
            }
        }
        impl $name {
            /// Every value, in declaration order.
            pub const ALL: &[Self] = &[$(Self::$var),+];
            /// The TOML spelling.
            #[must_use]
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$var => $text),+ }
            }
            /// Parses the TOML spelling.
            #[must_use]
            pub fn parse(text: &str) -> Option<Self> {
                match text { $($text => Some(Self::$var),)+ _ => None }
            }
        }
    };
}

choice!(
    /// Card or list view (FR-008).
    ViewMode { Cards = "cards", List = "list" } default Cards
);
choice!(
    /// How hosts are grouped.
    Grouping { None = "none", Tags = "tags", Domain = "domain" } default None
);
choice!(
    /// A list-view column (FR-008a).
    ColumnId {
        Status = "status", Alias = "alias", Hostname = "hostname", User = "user",
        Port = "port", Tags = "tags", Cpu = "cpu", Memory = "memory", Disk = "disk",
        Load = "load", Uptime = "uptime", Updated = "updated",
    } default Alias
);
choice!(
    /// Light, dark, or follow the OS (FR-010e).
    AppearanceMode { System = "system", Light = "light", Dark = "dark" } default System
);
choice!(
    /// What closing the main window does (FR-017c).
    CloseBehavior { Quit = "quit", Tray = "tray" } default Quit
);
choice!(
    /// Whether to offer restoring tabs at start (FR-017d).
    RestoreTabs { Ask = "ask", Never = "never" } default Ask
);
choice!(
    /// Terminal cursor shape.
    CursorStyle { Block = "block", Bar = "bar", Underline = "underline" } default Block
);
choice!(
    /// Whether a remote program may write the clipboard (FR-017e).
    ClipboardWrite { Ask = "ask", Allow = "allow", Deny = "deny" } default Ask
);
choice!(
    /// Warning before pasting multiple lines (FR-017e).
    PasteWarning { Warn = "warn", Off = "off" } default Warn
);
choice!(
    /// Log detail (FR-029).
    LogLevel { Info = "info", Debug = "debug" } default Info
);
choice!(
    /// Crash-report consent (FR-031).
    CrashReports { Unset = "unset", On = "on", Off = "off" } default Unset
);

/// Sort order for hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    /// By alias.
    #[default]
    Alias,
    /// By host name.
    Hostname,
    /// By health (only when metrics are on).
    Health,
    /// By a list-view column (`column:<id>`).
    Column(ColumnId),
}

impl SortKey {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "alias" => Some(Self::Alias),
            "hostname" => Some(Self::Hostname),
            "health" => Some(Self::Health),
            _ => text
                .strip_prefix("column:")
                .and_then(ColumnId::parse)
                .map(Self::Column),
        }
    }

    fn to_text(self) -> String {
        match self {
            Self::Alias => "alias".into(),
            Self::Hostname => "hostname".into(),
            Self::Health => "health".into(),
            Self::Column(c) => format!("column:{}", c.as_str()),
        }
    }
}

/// Name of the built-in column layout and appearance profile.
pub const DEFAULT_NAME: &str = "Default";

/// Allowed ranges (contracts/settings-schema.md).
pub mod limits {
    use std::ops::RangeInclusive;
    /// Column width in logical pixels.
    pub const COLUMN_WIDTH: RangeInclusive<i64> = 40..=800;
    /// Layout and profile name length in characters.
    pub const NAME_CHARS: RangeInclusive<usize> = 1..=40;
    /// Metrics interval in seconds (lower bound only).
    pub const MIN_INTERVAL_SECS: i64 = 10;
    /// Concurrent probes.
    pub const PROBES: RangeInclusive<i64> = 1..=32;
    /// Alert thresholds in percent.
    pub const THRESHOLD: RangeInclusive<i64> = 50..=100;
    /// Scrollback lines.
    pub const SCROLLBACK: RangeInclusive<i64> = 1000..=100_000;
    /// Terminal font size in points.
    pub const FONT_SIZE: RangeInclusive<i64> = 6..=72;
}

/// A named set of list-view columns (data-model.md `ColumnLayout`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnLayout {
    /// Columns in order; always contains `alias`, no duplicates.
    pub columns: Vec<ColumnId>,
    /// Widths in logical pixels; a missing column is sized automatically.
    pub widths: BTreeMap<ColumnId, u32>,
}

impl Default for ColumnLayout {
    fn default() -> Self {
        Self {
            columns: ColumnId::ALL.to_vec(),
            widths: BTreeMap::new(),
        }
    }
}

/// Alert thresholds in percent (FR-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thresholds {
    /// CPU.
    pub cpu: u8,
    /// Memory.
    pub memory: u8,
    /// Disk.
    pub disk: u8,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            cpu: 90,
            memory: 90,
            disk: 90,
        }
    }
}

/// Per-host threshold overrides; each is optional.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ThresholdOverrides {
    /// CPU.
    pub cpu: Option<u8>,
    /// Memory.
    pub memory: Option<u8>,
    /// Disk.
    pub disk: Option<u8>,
}

/// Metrics overrides for a group (thresholds are not allowed at group scope, FR-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GroupMetrics {
    /// Override of `enabled`.
    pub enabled: Option<bool>,
    /// Override of `interval_secs`.
    pub interval_secs: Option<u32>,
}

/// Metrics overrides for a host.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HostMetrics {
    /// Override of `enabled`.
    pub enabled: Option<bool>,
    /// Override of `interval_secs`.
    pub interval_secs: Option<u32>,
    /// Threshold overrides.
    pub thresholds: ThresholdOverrides,
    /// RFC 3339 time the alias left the config (FR-038).
    pub orphaned_since: Option<String>,
}

/// `[metrics]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetricsSettings {
    /// Global default (FR-018).
    pub enabled: bool,
    /// Seconds between probes, at least 10 (FR-020).
    pub interval_secs: u32,
    /// All probing paused (FR-024).
    pub paused: bool,
    /// Slow down on battery, pause in low-power mode (FR-024a).
    pub power_saving: bool,
    /// 1–32.
    pub max_concurrent_probes: u32,
    /// Global thresholds.
    pub thresholds: Thresholds,
    /// Overrides by group key.
    pub groups: BTreeMap<String, GroupMetrics>,
    /// Overrides by host alias.
    pub hosts: BTreeMap<String, HostMetrics>,
}

impl Default for MetricsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_secs: 60,
            paused: false,
            power_saving: true,
            max_concurrent_probes: 8,
            thresholds: Thresholds::default(),
            groups: BTreeMap::new(),
            hosts: BTreeMap::new(),
        }
    }
}

/// A terminal appearance profile (data-model.md `AppearanceProfile`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// Empty = platform monospace default.
    pub font_family: String,
    /// 6–72 points.
    pub font_size: u32,
    /// Theme id.
    pub theme: String,
    /// Cursor shape.
    pub cursor: CursorStyle,
    /// Whether the cursor blinks.
    pub cursor_blink: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            font_family: String::new(),
            font_size: 13,
            theme: "rooty-classic".into(),
            cursor: CursorStyle::Block,
            cursor_blink: true,
        }
    }
}

/// Terminal choices for one host (data-model.md `HostTerminalPrefs`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HostTerminal {
    /// Appearance profile; missing or unknown = default profile.
    pub profile: Option<String>,
    /// Clipboard write permission.
    pub clipboard_write: ClipboardWrite,
    /// Multi-line paste warning.
    pub paste_warning: PasteWarning,
    /// RFC 3339 time the alias left the config (FR-038).
    pub orphaned_since: Option<String>,
}

/// `[terminal]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalSettings {
    /// 1,000–100,000.
    pub scrollback_lines: u32,
    /// Name of an existing profile.
    pub default_profile: String,
    /// Screen reader reads new output (FR-010d).
    pub announce_output: bool,
    /// Profiles by name; `Default` always exists.
    pub profiles: BTreeMap<String, Profile>,
    /// Per-host choices by alias.
    pub hosts: BTreeMap<String, HostTerminal>,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            scrollback_lines: 10_000,
            default_profile: DEFAULT_NAME.into(),
            announce_output: true,
            profiles: BTreeMap::from([(DEFAULT_NAME.into(), Profile::default())]),
            hosts: BTreeMap::new(),
        }
    }
}

/// `[view]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewSettings {
    /// Cards or list.
    pub mode: ViewMode,
    /// Grouping.
    pub grouping: Grouping,
    /// Sort key.
    pub sort: SortKey,
    /// Reverse order.
    pub sort_descending: bool,
    /// Name of an existing column layout.
    pub active_column_layout: String,
    /// Column layouts by name; `Default` always exists.
    pub column_layouts: BTreeMap<String, ColumnLayout>,
    /// Collapsed group keys (FR-014).
    pub collapsed_groups: Vec<String>,
}

impl Default for ViewSettings {
    fn default() -> Self {
        Self {
            mode: ViewMode::Cards,
            grouping: Grouping::None,
            sort: SortKey::Alias,
            sort_descending: false,
            active_column_layout: DEFAULT_NAME.into(),
            column_layouts: BTreeMap::from([(DEFAULT_NAME.into(), ColumnLayout::default())]),
            collapsed_groups: Vec::new(),
        }
    }
}

/// All preferences in `settings.toml` (data-model.md `AppSettings`).
#[derive(Debug, Clone, PartialEq)]
pub struct AppSettings {
    /// `ssh.config_path`; empty = platform default (FR-001).
    pub ssh_config_path: String,
    /// `ssh.ssh_binary`; empty = find `ssh` (FR-015a).
    pub ssh_binary: String,
    /// `[view]`.
    pub view: ViewSettings,
    /// `[metrics]`.
    pub metrics: MetricsSettings,
    /// `appearance.mode`.
    pub appearance_mode: AppearanceMode,
    /// `appearance.accent`: `system` or a palette id.
    pub accent: String,
    /// `window.close_behavior`.
    pub close_behavior: CloseBehavior,
    /// `window.restore_tabs`.
    pub restore_tabs: RestoreTabs,
    /// `[terminal]`.
    pub terminal: TerminalSettings,
    /// `updates.enabled` (the admin policy may override it, FR-028b).
    pub updates_enabled: bool,
    /// `diagnostics.log_level`.
    pub log_level: LogLevel,
    /// `diagnostics.debug_until`: RFC 3339 or empty (FR-029).
    pub debug_until: String,
    /// `diagnostics.crash_reports`.
    pub crash_reports: CrashReports,
    /// `ui.welcome_shown` (FR-032).
    pub welcome_shown: bool,
    /// `integration.link_handler` (`AppImage` only, FR-033a).
    pub link_handler: bool,
    /// Keys Rooty does not know, kept as they were.
    pub extra: Table,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            ssh_config_path: String::new(),
            ssh_binary: String::new(),
            view: ViewSettings::default(),
            metrics: MetricsSettings::default(),
            appearance_mode: AppearanceMode::System,
            accent: "system".into(),
            close_behavior: CloseBehavior::Quit,
            restore_tabs: RestoreTabs::Ask,
            terminal: TerminalSettings::default(),
            updates_enabled: true,
            log_level: LogLevel::Info,
            debug_until: String::new(),
            crash_reports: CrashReports::Unset,
            welcome_shown: false,
            link_handler: false,
            extra: Table::new(),
        }
    }
}

/// Supported `settings.toml` schema version.
pub const SCHEMA_VERSION: u32 = 1;

/// Takes known keys out of a table, recording warnings; what is left is unknown.
struct Reader {
    warnings: Vec<Warning>,
}

impl Reader {
    fn warn(&mut self, key: String, reason: impl Into<String>) {
        self.warnings.push(Warning {
            key,
            reason: reason.into(),
        });
    }

    fn sub(&mut self, t: &mut Table, path: &str, key: &str) -> Table {
        match t.remove(key) {
            Some(Value::Table(sub)) => sub,
            None => Table::new(),
            Some(other) => {
                self.warn(
                    join(path, key),
                    format!("expected a table, found {}", other.type_str()),
                );
                Table::new()
            }
        }
    }

    fn bool(&mut self, t: &mut Table, path: &str, key: &str, default: bool) -> bool {
        self.opt_bool(t, path, key).unwrap_or(default)
    }

    fn opt_bool(&mut self, t: &mut Table, path: &str, key: &str) -> Option<bool> {
        match t.remove(key)? {
            Value::Boolean(b) => Some(b),
            other => {
                self.warn(
                    join(path, key),
                    format!("expected true or false, found {other}"),
                );
                None
            }
        }
    }

    fn string(&mut self, t: &mut Table, path: &str, key: &str, default: &str) -> String {
        self.opt_string(t, path, key)
            .unwrap_or_else(|| default.to_owned())
    }

    fn opt_string(&mut self, t: &mut Table, path: &str, key: &str) -> Option<String> {
        match t.remove(key)? {
            Value::String(s) => Some(s),
            other => {
                self.warn(join(path, key), format!("expected text, found {other}"));
                None
            }
        }
    }

    fn opt_int(
        &mut self,
        t: &mut Table,
        path: &str,
        key: &str,
        ok: impl Fn(i64) -> bool,
        rule: &str,
    ) -> Option<i64> {
        match t.remove(key)? {
            Value::Integer(n) if ok(n) => Some(n),
            other => {
                self.warn(join(path, key), format!("{other} is not {rule}"));
                None
            }
        }
    }

    fn int<T: TryFrom<i64>>(
        &mut self,
        t: &mut Table,
        path: &str,
        key: &str,
        default: T,
        ok: impl Fn(i64) -> bool,
        rule: &str,
    ) -> T {
        self.opt_int(t, path, key, ok, rule)
            .and_then(|n| T::try_from(n).ok())
            .unwrap_or(default)
    }

    fn choice<E: Copy>(
        &mut self,
        t: &mut Table,
        path: &str,
        key: &str,
        default: E,
        parse: impl Fn(&str) -> Option<E>,
    ) -> E {
        let Some(text) = self.opt_string(t, path, key) else {
            return default;
        };
        parse(&text).unwrap_or_else(|| {
            self.warn(join(path, key), format!("unknown value \"{text}\""));
            default
        })
    }

    fn string_list(&mut self, t: &mut Table, path: &str, key: &str) -> Option<Vec<String>> {
        match t.remove(key)? {
            Value::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    match item {
                        Value::String(s) => out.push(s),
                        other => self.warn(join(path, key), format!("ignored item {other}")),
                    }
                }
                Some(out)
            }
            other => {
                self.warn(join(path, key), format!("expected a list, found {other}"));
                None
            }
        }
    }

    /// Takes a table of named sub-tables. Entries that are not tables are dropped.
    fn named(&mut self, t: &mut Table, path: &str, key: &str) -> Vec<(String, Table)> {
        let sub = self.sub(t, path, key);
        let here = join(path, key);
        let mut out = Vec::new();
        for (name, value) in sub {
            match value {
                Value::Table(entry) => out.push((name, entry)),
                other => self.warn(
                    join(&here, &name),
                    format!("expected a table, found {other}"),
                ),
            }
        }
        out
    }
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

fn in_range(r: std::ops::RangeInclusive<i64>) -> impl Fn(i64) -> bool {
    move |n| r.contains(&n)
}

pub(crate) fn valid_name(name: &str) -> bool {
    limits::NAME_CHARS.contains(&name.chars().count())
}

fn valid_accent(accent: &str) -> bool {
    !accent.is_empty() && accent.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
}

impl AppSettings {
    /// Reads settings from a parsed `settings.toml` table (without `schema_version`).
    #[must_use]
    pub fn from_table(table: &Table) -> (Self, Vec<Warning>) {
        let mut t = table.clone();
        let mut r = Reader {
            warnings: Vec::new(),
        };
        let d = Self::default();
        let mut s = Self::default();

        let mut ssh = r.sub(&mut t, "", "ssh");
        s.ssh_config_path = r.string(&mut ssh, "ssh", "config_path", "");
        s.ssh_binary = r.string(&mut ssh, "ssh", "ssh_binary", "");
        put_back(&mut t, "ssh", ssh);

        s.view = read_view(&mut r, &mut t);
        s.metrics = read_metrics(&mut r, &mut t);

        let mut ap = r.sub(&mut t, "", "appearance");
        s.appearance_mode = r.choice(
            &mut ap,
            "appearance",
            "mode",
            d.appearance_mode,
            AppearanceMode::parse,
        );
        let accent = r.string(&mut ap, "appearance", "accent", &d.accent);
        s.accent = if valid_accent(&accent) {
            accent
        } else {
            r.warn(
                "appearance.accent".into(),
                format!("\"{accent}\" is not a palette id"),
            );
            d.accent.clone()
        };
        put_back(&mut t, "appearance", ap);

        let mut w = r.sub(&mut t, "", "window");
        s.close_behavior = r.choice(
            &mut w,
            "window",
            "close_behavior",
            d.close_behavior,
            CloseBehavior::parse,
        );
        s.restore_tabs = r.choice(
            &mut w,
            "window",
            "restore_tabs",
            d.restore_tabs,
            RestoreTabs::parse,
        );
        put_back(&mut t, "window", w);

        s.terminal = read_terminal(&mut r, &mut t);

        let mut u = r.sub(&mut t, "", "updates");
        s.updates_enabled = r.bool(&mut u, "updates", "enabled", d.updates_enabled);
        put_back(&mut t, "updates", u);

        let mut dg = r.sub(&mut t, "", "diagnostics");
        s.log_level = r.choice(
            &mut dg,
            "diagnostics",
            "log_level",
            d.log_level,
            LogLevel::parse,
        );
        let until = r.string(&mut dg, "diagnostics", "debug_until", "");
        s.debug_until = if until.is_empty() || rooty_fsutil::time::parse_rfc3339(&until).is_some() {
            until
        } else {
            r.warn(
                "diagnostics.debug_until".into(),
                format!("\"{until}\" is not an RFC 3339 time"),
            );
            String::new()
        };
        s.crash_reports = r.choice(
            &mut dg,
            "diagnostics",
            "crash_reports",
            d.crash_reports,
            CrashReports::parse,
        );
        put_back(&mut t, "diagnostics", dg);

        let mut ui = r.sub(&mut t, "", "ui");
        s.welcome_shown = r.bool(&mut ui, "ui", "welcome_shown", false);
        put_back(&mut t, "ui", ui);

        let mut ig = r.sub(&mut t, "", "integration");
        s.link_handler = r.bool(&mut ig, "integration", "link_handler", false);
        put_back(&mut t, "integration", ig);

        s.extra = t;
        (s, r.warnings)
    }

    /// The table to save: these settings plus the unknown keys in [`Self::extra`].
    #[must_use]
    pub fn to_table(&self) -> Table {
        let mut t = Table::new();
        let ssh = table([
            ("config_path", Value::String(self.ssh_config_path.clone())),
            ("ssh_binary", Value::String(self.ssh_binary.clone())),
        ]);
        t.insert("ssh".into(), ssh.into());
        t.insert("view".into(), write_view(&self.view).into());
        t.insert("metrics".into(), write_metrics(&self.metrics).into());
        t.insert(
            "appearance".into(),
            table([
                ("mode", self.appearance_mode.as_str().into()),
                ("accent", self.accent.clone().into()),
            ])
            .into(),
        );
        t.insert(
            "window".into(),
            table([
                ("close_behavior", self.close_behavior.as_str().into()),
                ("restore_tabs", self.restore_tabs.as_str().into()),
            ])
            .into(),
        );
        t.insert("terminal".into(), write_terminal(&self.terminal).into());
        t.insert(
            "updates".into(),
            table([("enabled", self.updates_enabled.into())]).into(),
        );
        t.insert(
            "diagnostics".into(),
            table([
                ("log_level", self.log_level.as_str().into()),
                ("debug_until", self.debug_until.clone().into()),
                ("crash_reports", self.crash_reports.as_str().into()),
            ])
            .into(),
        );
        t.insert(
            "ui".into(),
            table([("welcome_shown", self.welcome_shown.into())]).into(),
        );
        t.insert(
            "integration".into(),
            table([("link_handler", self.link_handler.into())]).into(),
        );
        let mut extra = self.extra.clone();
        drop_removed_entries(&mut extra, &t);
        merge(&mut extra, t);
        extra
    }
}

/// Puts a section's unknown leftovers back so they are preserved; empty sections vanish.
fn put_back(t: &mut Table, key: &str, rest: Table) {
    if rest.is_empty() {
        t.remove(key);
    } else {
        t.insert(key.into(), Value::Table(rest));
    }
}

fn table<const N: usize>(entries: [(&str, Value); N]) -> Table {
    entries
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect()
}

/// Deep-merges `known` into `extra` (known values win).
fn merge(extra: &mut Table, known: Table) {
    for (k, v) in known {
        match (extra.get_mut(&k), v) {
            (Some(Value::Table(a)), Value::Table(b)) => merge(a, b),
            (_, v) => {
                extra.insert(k, v);
            }
        }
    }
}

/// Maps whose entries Rooty owns: an entry removed from the settings is removed with its
/// unknown keys too.
const OWNED_MAPS: &[&[&str]] = &[
    &["view", "column_layouts"],
    &["metrics", "groups"],
    &["metrics", "hosts"],
    &["terminal", "profiles"],
    &["terminal", "hosts"],
];

fn drop_removed_entries(extra: &mut Table, known: &Table) {
    for path in OWNED_MAPS {
        let keep = lookup(known, path).cloned().unwrap_or_default();
        if let Some(map) = lookup_mut(extra, path) {
            map.retain(|name, _| keep.contains_key(name));
        }
    }
}

fn lookup<'a>(t: &'a Table, path: &[&str]) -> Option<&'a Table> {
    path.iter().try_fold(t, |t, k| t.get(*k)?.as_table())
}

fn lookup_mut<'a>(t: &'a mut Table, path: &[&str]) -> Option<&'a mut Table> {
    path.iter()
        .try_fold(t, |t, k| t.get_mut(*k)?.as_table_mut())
}

fn read_view(r: &mut Reader, t: &mut Table) -> ViewSettings {
    let d = ViewSettings::default();
    let p = "view";
    let mut v = r.sub(t, "", p);
    let mode = r.choice(&mut v, p, "mode", d.mode, ViewMode::parse);
    let grouping = r.choice(&mut v, p, "grouping", d.grouping, Grouping::parse);
    let sort = r.choice(&mut v, p, "sort", d.sort, SortKey::parse);
    let sort_descending = r.bool(&mut v, p, "sort_descending", false);
    let mut active = r.string(&mut v, p, "active_column_layout", DEFAULT_NAME);

    let mut layouts = BTreeMap::new();
    let lp = "view.column_layouts";
    let mut leftovers = Table::new();
    for (name, mut entry) in r.named(&mut v, p, "column_layouts") {
        let here = join(lp, &name);
        if !valid_name(&name) {
            r.warn(here, "name must be 1 to 40 characters");
            continue;
        }
        let layout = read_layout(r, &mut entry, &here);
        if !entry.is_empty() {
            leftovers.insert(name.clone(), entry.into());
        }
        layouts.insert(name, layout);
    }
    layouts
        .entry(DEFAULT_NAME.to_owned())
        .or_insert_with(ColumnLayout::default);
    if !layouts.contains_key(&active) {
        r.warn(
            "view.active_column_layout".into(),
            format!("no layout named \"{active}\""),
        );
        active = DEFAULT_NAME.into();
    }
    if !leftovers.is_empty() {
        v.insert("column_layouts".into(), leftovers.into());
    }

    let mut st = r.sub(&mut v, p, "state");
    let collapsed_groups = r
        .string_list(&mut st, "view.state", "collapsed_groups")
        .unwrap_or_default();
    put_back(&mut v, "state", st);
    put_back(t, p, v);
    ViewSettings {
        mode,
        grouping,
        sort,
        sort_descending,
        active_column_layout: active,
        column_layouts: layouts,
        collapsed_groups,
    }
}

fn read_layout(r: &mut Reader, entry: &mut Table, here: &str) -> ColumnLayout {
    let mut columns = Vec::new();
    match r.string_list(entry, here, "columns") {
        None => columns = ColumnId::ALL.to_vec(),
        Some(names) => {
            for name in names {
                match ColumnId::parse(&name) {
                    Some(c) if !columns.contains(&c) => columns.push(c),
                    Some(_) => r.warn(join(here, "columns"), format!("\"{name}\" listed twice")),
                    None => r.warn(join(here, "columns"), format!("unknown column \"{name}\"")),
                }
            }
            if !columns.contains(&ColumnId::Alias) {
                r.warn(join(here, "columns"), "must contain alias");
                columns.insert(0, ColumnId::Alias);
            }
        }
    }
    let mut widths = BTreeMap::new();
    let wp = join(here, "widths");
    let mut w = r.sub(entry, here, "widths");
    for name in w.keys().cloned().collect::<Vec<_>>() {
        let Some(id) = ColumnId::parse(&name) else {
            w.remove(&name);
            r.warn(join(&wp, &name), "unknown column");
            continue;
        };
        if let Some(px) = r
            .opt_int(
                &mut w,
                &wp,
                &name,
                in_range(limits::COLUMN_WIDTH),
                "40 to 800",
            )
            .and_then(|n| u32::try_from(n).ok())
        {
            widths.insert(id, px);
        }
    }
    ColumnLayout { columns, widths }
}

fn write_view(v: &ViewSettings) -> Table {
    let layouts: Table = v
        .column_layouts
        .iter()
        .map(|(name, l)| {
            let cols: Vec<Value> = l.columns.iter().map(|c| c.as_str().into()).collect();
            let widths: Table = l
                .widths
                .iter()
                .map(|(c, px)| (c.as_str().to_owned(), Value::Integer(i64::from(*px))))
                .collect();
            (
                name.clone(),
                table([("columns", cols.into()), ("widths", widths.into())]).into(),
            )
        })
        .collect();
    let collapsed: Vec<Value> = v
        .collapsed_groups
        .iter()
        .map(|g| g.clone().into())
        .collect();
    table([
        ("mode", v.mode.as_str().into()),
        ("grouping", v.grouping.as_str().into()),
        ("sort", v.sort.to_text().into()),
        ("sort_descending", v.sort_descending.into()),
        (
            "active_column_layout",
            v.active_column_layout.clone().into(),
        ),
        ("column_layouts", layouts.into()),
        (
            "state",
            table([("collapsed_groups", collapsed.into())]).into(),
        ),
    ])
}

fn read_thresholds(r: &mut Reader, t: &mut Table, path: &str) -> ThresholdOverrides {
    let here = join(path, "thresholds");
    let mut th = r.sub(t, path, "thresholds");
    let mut one = |key: &str| {
        r.opt_int(
            &mut th,
            &here,
            key,
            in_range(limits::THRESHOLD),
            "50 to 100",
        )
        .and_then(|n| u8::try_from(n).ok())
    };
    let out = ThresholdOverrides {
        cpu: one("cpu"),
        memory: one("memory"),
        disk: one("disk"),
    };
    put_back(t, "thresholds", th);
    out
}

fn read_metrics(r: &mut Reader, t: &mut Table) -> MetricsSettings {
    let d = MetricsSettings::default();
    let p = "metrics";
    let mut m = r.sub(t, "", p);
    let interval_ok = |n: i64| n >= limits::MIN_INTERVAL_SECS && n <= i64::from(u32::MAX);
    let interval_rule = "a number of seconds of at least 10";
    let enabled = r.bool(&mut m, p, "enabled", d.enabled);
    let interval_secs = r.int(
        &mut m,
        p,
        "interval_secs",
        d.interval_secs,
        interval_ok,
        interval_rule,
    );
    let paused = r.bool(&mut m, p, "paused", d.paused);
    let power_saving = r.bool(&mut m, p, "power_saving", d.power_saving);
    let max_concurrent_probes = r.int(
        &mut m,
        p,
        "max_concurrent_probes",
        d.max_concurrent_probes,
        in_range(limits::PROBES),
        "1 to 32",
    );
    let o = read_thresholds(r, &mut m, p);
    let thresholds = Thresholds {
        cpu: o.cpu.unwrap_or(d.thresholds.cpu),
        memory: o.memory.unwrap_or(d.thresholds.memory),
        disk: o.disk.unwrap_or(d.thresholds.disk),
    };

    let mut groups = BTreeMap::new();
    let mut group_rest = Table::new();
    for (key, mut e) in r.named(&mut m, p, "groups") {
        let here = join("metrics.groups", &key);
        let g = GroupMetrics {
            enabled: r.opt_bool(&mut e, &here, "enabled"),
            interval_secs: r
                .opt_int(&mut e, &here, "interval_secs", interval_ok, interval_rule)
                .and_then(|n| u32::try_from(n).ok()),
        };
        if e.remove("thresholds").is_some() {
            r.warn(
                join(&here, "thresholds"),
                "thresholds cannot be set for a group",
            );
        }
        if !e.is_empty() {
            group_rest.insert(key.clone(), e.into());
        }
        groups.insert(key, g);
    }
    if !group_rest.is_empty() {
        m.insert("groups".into(), group_rest.into());
    }

    let mut hosts = BTreeMap::new();
    let mut host_rest = Table::new();
    for (alias, mut e) in r.named(&mut m, p, "hosts") {
        let here = join("metrics.hosts", &alias);
        let h = HostMetrics {
            enabled: r.opt_bool(&mut e, &here, "enabled"),
            interval_secs: r
                .opt_int(&mut e, &here, "interval_secs", interval_ok, interval_rule)
                .and_then(|n| u32::try_from(n).ok()),
            thresholds: read_thresholds(r, &mut e, &here),
            orphaned_since: read_orphaned(r, &mut e, &here),
        };
        if !e.is_empty() {
            host_rest.insert(alias.clone(), e.into());
        }
        hosts.insert(alias, h);
    }
    if !host_rest.is_empty() {
        m.insert("hosts".into(), host_rest.into());
    }
    put_back(t, p, m);
    MetricsSettings {
        enabled,
        interval_secs,
        paused,
        power_saving,
        max_concurrent_probes,
        thresholds,
        groups,
        hosts,
    }
}

fn read_orphaned(r: &mut Reader, e: &mut Table, here: &str) -> Option<String> {
    let since = r.opt_string(e, here, "orphaned_since")?;
    if rooty_fsutil::time::parse_rfc3339(&since).is_some() {
        Some(since)
    } else {
        r.warn(
            join(here, "orphaned_since"),
            format!("\"{since}\" is not an RFC 3339 time"),
        );
        None
    }
}

fn opt_insert(t: &mut Table, key: &str, value: Option<Value>) {
    if let Some(v) = value {
        t.insert(key.into(), v);
    }
}

fn write_overrides(o: ThresholdOverrides) -> Table {
    let mut t = Table::new();
    opt_insert(&mut t, "cpu", o.cpu.map(|n| Value::Integer(n.into())));
    opt_insert(&mut t, "memory", o.memory.map(|n| Value::Integer(n.into())));
    opt_insert(&mut t, "disk", o.disk.map(|n| Value::Integer(n.into())));
    t
}

fn write_metrics(m: &MetricsSettings) -> Table {
    let groups: Table = m
        .groups
        .iter()
        .map(|(k, g)| {
            let mut t = Table::new();
            opt_insert(&mut t, "enabled", g.enabled.map(Value::Boolean));
            opt_insert(
                &mut t,
                "interval_secs",
                g.interval_secs.map(|n| Value::Integer(n.into())),
            );
            (k.clone(), t.into())
        })
        .collect();
    let hosts: Table = m
        .hosts
        .iter()
        .map(|(k, h)| {
            let mut t = Table::new();
            opt_insert(&mut t, "enabled", h.enabled.map(Value::Boolean));
            opt_insert(
                &mut t,
                "interval_secs",
                h.interval_secs.map(|n| Value::Integer(n.into())),
            );
            let th = write_overrides(h.thresholds);
            if !th.is_empty() {
                t.insert("thresholds".into(), th.into());
            }
            opt_insert(
                &mut t,
                "orphaned_since",
                h.orphaned_since.clone().map(Value::String),
            );
            (k.clone(), t.into())
        })
        .collect();
    let all = ThresholdOverrides {
        cpu: Some(m.thresholds.cpu),
        memory: Some(m.thresholds.memory),
        disk: Some(m.thresholds.disk),
    };
    table([
        ("enabled", m.enabled.into()),
        ("interval_secs", Value::Integer(m.interval_secs.into())),
        ("paused", m.paused.into()),
        ("power_saving", m.power_saving.into()),
        (
            "max_concurrent_probes",
            Value::Integer(m.max_concurrent_probes.into()),
        ),
        ("thresholds", write_overrides(all).into()),
        ("groups", groups.into()),
        ("hosts", hosts.into()),
    ])
}

fn read_terminal(r: &mut Reader, t: &mut Table) -> TerminalSettings {
    let d = TerminalSettings::default();
    let p = "terminal";
    let mut m = r.sub(t, "", p);
    let scrollback_lines = r.int(
        &mut m,
        p,
        "scrollback_lines",
        d.scrollback_lines,
        in_range(limits::SCROLLBACK),
        "1000 to 100000",
    );
    let mut default_profile = r.string(&mut m, p, "default_profile", DEFAULT_NAME);
    let announce_output = r.bool(&mut m, p, "announce_output", d.announce_output);

    let pd = Profile::default();
    let mut profiles = BTreeMap::new();
    let mut prof_rest = Table::new();
    for (name, mut e) in r.named(&mut m, p, "profiles") {
        let here = join("terminal.profiles", &name);
        if !valid_name(&name) {
            r.warn(here, "name must be 1 to 40 characters");
            continue;
        }
        let profile = Profile {
            font_family: r.string(&mut e, &here, "font_family", &pd.font_family),
            font_size: r.int(
                &mut e,
                &here,
                "font_size",
                pd.font_size,
                in_range(limits::FONT_SIZE),
                "6 to 72",
            ),
            theme: r.string(&mut e, &here, "theme", &pd.theme),
            cursor: r.choice(&mut e, &here, "cursor", pd.cursor, CursorStyle::parse),
            cursor_blink: r.bool(&mut e, &here, "cursor_blink", pd.cursor_blink),
        };
        if !e.is_empty() {
            prof_rest.insert(name.clone(), e.into());
        }
        profiles.insert(name, profile);
    }
    profiles
        .entry(DEFAULT_NAME.to_owned())
        .or_insert_with(Profile::default);
    if !profiles.contains_key(&default_profile) {
        r.warn(
            "terminal.default_profile".into(),
            format!("no profile named \"{default_profile}\""),
        );
        default_profile = DEFAULT_NAME.into();
    }
    if !prof_rest.is_empty() {
        m.insert("profiles".into(), prof_rest.into());
    }

    let mut hosts = BTreeMap::new();
    let mut host_rest = Table::new();
    for (alias, mut e) in r.named(&mut m, p, "hosts") {
        let here = join("terminal.hosts", &alias);
        let h = HostTerminal {
            profile: r.opt_string(&mut e, &here, "profile"),
            clipboard_write: r.choice(
                &mut e,
                &here,
                "clipboard_write",
                ClipboardWrite::Ask,
                ClipboardWrite::parse,
            ),
            paste_warning: r.choice(
                &mut e,
                &here,
                "paste_warning",
                PasteWarning::Warn,
                PasteWarning::parse,
            ),
            orphaned_since: read_orphaned(r, &mut e, &here),
        };
        if !e.is_empty() {
            host_rest.insert(alias.clone(), e.into());
        }
        hosts.insert(alias, h);
    }
    if !host_rest.is_empty() {
        m.insert("hosts".into(), host_rest.into());
    }
    put_back(t, p, m);
    TerminalSettings {
        scrollback_lines,
        default_profile,
        announce_output,
        profiles,
        hosts,
    }
}

fn write_terminal(s: &TerminalSettings) -> Table {
    let profiles: Table = s
        .profiles
        .iter()
        .map(|(name, p)| {
            let t = table([
                ("font_family", p.font_family.clone().into()),
                ("font_size", Value::Integer(p.font_size.into())),
                ("theme", p.theme.clone().into()),
                ("cursor", p.cursor.as_str().into()),
                ("cursor_blink", p.cursor_blink.into()),
            ]);
            (name.clone(), t.into())
        })
        .collect();
    let hosts: Table = s
        .hosts
        .iter()
        .map(|(alias, h)| {
            let mut t = table([
                ("clipboard_write", h.clipboard_write.as_str().into()),
                ("paste_warning", h.paste_warning.as_str().into()),
            ]);
            opt_insert(&mut t, "profile", h.profile.clone().map(Value::String));
            opt_insert(
                &mut t,
                "orphaned_since",
                h.orphaned_since.clone().map(Value::String),
            );
            (alias.clone(), t.into())
        })
        .collect();
    table([
        (
            "scrollback_lines",
            Value::Integer(s.scrollback_lines.into()),
        ),
        ("default_profile", s.default_profile.clone().into()),
        ("announce_output", s.announce_output.into()),
        ("profiles", profiles.into()),
        ("hosts", hosts.into()),
    ])
}
