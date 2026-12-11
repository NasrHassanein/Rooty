# Contract: Settings Files

Implements FR-001, FR-008, FR-008a, FR-010d, FR-010e, FR-014, FR-017c, FR-017d, FR-017e,
FR-017g, FR-018, FR-020, FR-024, FR-024a, FR-025, FR-027, FR-028b, FR-029, FR-031, FR-032,
FR-035, FR-038. Entities: [data-model.md](../data-model.md) `ViewState`, `ColumnLayout`,
`MetricsSetting`, `AppearanceProfile`, `HostTerminalPrefs`, `TabLayout`, `AdminPolicy`.
Owner: `rooty-settings`. Format: TOML, UTF-8. Location: per-user config dir
(see [research.md R11](../research.md#r11-settings-and-tab-layout-persistence-fr-027-fr-017d)).

Unknown keys are preserved on rewrite; missing keys take defaults; invalid values are
replaced by defaults with a logged warning (app still starts). `schema_version` enables
forward migrations; files with a newer version than the app understands are read
best-effort and never overwritten.

## `settings.toml`

```toml
schema_version = 1

[ssh]
config_path = ""            # empty = platform default (FR-001)
ssh_binary = ""             # empty = find `ssh` on PATH / platform default

[view]
mode = "cards"              # "cards" | "list"
grouping = "none"           # "none" | "tags" | "domain"
sort = "alias"              # "alias" | "hostname" | "health" | "column:<id>" (list view, FR-008a)
sort_descending = false
active_column_layout = "Default"

[view.column_layouts."Default"]      # FR-008a; column ids: status, alias, hostname, user, port,
                                     # tags, cpu, memory, disk, load, uptime, updated
columns = ["status", "alias", "hostname", "user", "port", "tags",
           "cpu", "memory", "disk", "load", "uptime", "updated"]
widths = {}                          # column id -> width in logical px (40..800); missing = automatic
                                     # layout name 1..40 chars; "Default" cannot be deleted; must contain "alias"

[view.state]
collapsed_groups = []       # e.g. ["tag:prod", "domain:example.com", "ip", "nodomain", "untagged"]

[metrics]
enabled = false             # global default (FR-018)
interval_secs = 60          # >= 10 (FR-020)
paused = false              # FR-024
power_saving = true         # FR-024a: double interval on battery, pause in OS low-power mode
max_concurrent_probes = 8   # 1..32
thresholds = { cpu = 90, memory = 90, disk = 90 }   # FR-025; each 50..100

[metrics.groups."tag:prod"]          # optional overrides; key = group key
enabled = true
interval_secs = 30                   # thresholds are NOT allowed at group scope (FR-025)

[metrics.hosts."web1"]               # optional overrides; key = HostId
enabled = true
thresholds = { memory = 97 }         # per-host override of any subset (FR-025)

[appearance]                 # FR-010e
mode = "system"             # "system" | "light" | "dark"
accent = "system"           # "system" | one of the palette ids, e.g. "blue", "green", "purple"

[window]
close_behavior = "quit"     # "quit" | "tray" (FR-017c)
restore_tabs = "ask"        # "ask" | "never" (FR-017d)

[terminal]                   # FR-017g
scrollback_lines = 10000     # 1000..100000
default_profile = "Default"
announce_output = true       # FR-010d: screen reader reads new output lines

[terminal.profiles."Default"]
font_family = ""             # empty = platform monospace default
font_size = 13               # 6..72
theme = "rooty-classic"      # built-in id or imported theme id
cursor = "block"             # "block" | "bar" | "underline"
cursor_blink = true

[terminal.profiles."Production"]
theme = "imported:red-alert"

[terminal.hosts."web1"]            # optional per-host terminal choices, key = HostId
profile = "Production"      # optional appearance profile (FR-017g)
clipboard_write = "ask"     # "ask" | "allow" | "deny" (FR-017e)
paste_warning = "warn"      # "warn" | "off" (FR-017e)

[updates]
enabled = true              # FR-028b; ignored (forced off) when admin policy or distro package says so

[diagnostics]
log_level = "info"          # "info" | "debug" (FR-029)
debug_until = ""            # RFC 3339 time set when debug is enabled; reverts after 24 h of running
                            # time, and at start if this is past or > 24 h in the future (FR-029)
crash_reports = "unset"     # "unset" (ask once) | "on" | "off" (FR-031)

[ui]
welcome_shown = false       # FR-032: set when the welcome panel is first shown

[integration]
link_handler = false        # AppImage only: register as rooty:// handler (FR-033a); ignored elsewhere
```

## `session-layout.toml` (state dir)

```toml
schema_version = 1
saved_at = "2026-12-11T10:15:00Z"
active_index = 1
tabs = [ { host = "web1" }, { host = "db.stg" } ]
```

Contains host IDs only — never terminal content (FR-017d).

## Administrator policy file (FR-028b)

Read-only for Rooty; overrides `settings.toml`.

| OS | Location |
|----|----------|
| Linux | `/etc/rooty/policy.toml` |
| macOS | `/Library/Application Support/Rooty/policy.toml` |
| Windows | `HKLM\Software\Policies\Rooty` (DWORD `UpdatesDisabled`) |

```toml
updates_disabled = true
```

## Imported themes (FR-017g)

Imported themes are converted to Rooty's internal TOML form and stored under
`<config dir>/themes/<id>.toml`; the original file is not referenced after import.

## Versioning, corruption, and rollback (spec FR-035)

Applies to `settings.toml`, `keymap.toml`, `themes/*.toml`, `history.toml`, the tab layout, and
updater state. Each has top-level `schema_version`.

| Situation | Behaviour |
|-----------|-----------|
| Unparseable / invalid | rename to `<name>.corrupt-<RFC3339 UTC, colons replaced by '-'>`, use defaults, warning notice |
| `schema_version` > supported | read known keys; never write this file; write changes to `<name>.v<supported>.toml`; ignore that sibling once a version supporting the newer schema runs |
| `schema_version` < supported | copy to `<name>.pre-v<old>`, upgrade in memory, write atomically |
| Save fails during use (disk full, permission denied, folder removed) | keep in-memory state, old file untouched, one "Could not save a Rooty file" warning notice listing file(s) and reason, retry on next change and every 5 min, clear notice after success |

## Orphaned per-host data (spec FR-038)

Per-host tables (`[metrics.hosts."<alias>"]`, `[terminal.hosts."<alias>"]`) whose alias is no
longer in the config get `orphaned_since = "<RFC 3339 UTC>"`; the key is removed when the alias
returns and the table is deleted 30 days after `orphaned_since`. Saved credentials are exempt.

