# Phase 1 Data Model: Rooty Desktop SSH Client

**Feature**: [spec.md](./spec.md) | **Research**: [research.md](./research.md)

Types are described language-neutrally; each lives in the crate noted in brackets.

Persisted data:

| File | Location | Owner | Contract |
|------|----------|-------|----------|
| SSH config files (tag lines only) | user's | rooty-sshconfig | [tag-comment.md](./contracts/tag-comment.md) |
| `settings.toml` | config dir | rooty-settings | [settings-schema.md](./contracts/settings-schema.md) |
| `keymap.toml` | config dir | rooty-settings | [keyboard-shortcuts.md](./contracts/keyboard-shortcuts.md) |
| `themes/<id>.toml` | config dir | rooty-settings | [theme-file.md](./contracts/theme-file.md) |
| `session-layout.toml` | state dir | rooty-settings | [settings-schema.md](./contracts/settings-schema.md) |
| `history.toml` | state dir | rooty-settings | [history-file.md](./contracts/history-file.md) |
| `updater.toml`, `launcher.toml` (Windows) | data dir | rooty-app | [update-manifest.md](./contracts/update-manifest.md) |
| `instance.lock`, `instance.json`, socket | state dir | rooty-app | [single-instance.md](./contracts/single-instance.md) |
| logs | log dir | rooty-app | research R14 |
| OS keyring entries | OS | rooty-ssh | [askpass-helper.md](./contracts/askpass-helper.md) |

Every Rooty-owned file above carries `schema_version` and follows the FR-035 rules
(contract: settings-schema.md §Versioning), including the save-failure rule (keep in-memory
state, "Could not save a Rooty file" notice, retry; research R31). Everything else is in
memory. Timers that must ignore clock changes (staleness, scheduling, retries, debug expiry)
use monotonic time; retention sweeps use calendar dates and never delete future-dated entries
(research R34).

---

## ConfigSource  [rooty-sshconfig]

One parsed file (main config or an included file).

| Field | Type | Constraints |
|-------|------|-------------|
| path | absolute path | canonicalized; symlinks resolved to the real target for writes (FR-007b) |
| lines | list of `Line` | lossless; re-emitting all lines reproduces the file byte-for-byte |
| content_hash | SHA-256 | captured at load and after each Rooty write; used for conflict detection (FR-013a) and rollback eligibility (FR-013b) |
| line_ending | `LF` \| `CRLF` | detected from the first line ending; preserved on write |
| has_bom | bool | preserved on write |
| read_only | bool | checked immediately before tag writes |
| problems | list of `ParseProblem` | |

**Line** = `{ raw_text, kind }` where kind ∈ `Blank`, `Comment`, `TagComment(tags)`,
`Directive{ keyword, args, keyword_span }`, `Unparseable`.

## ParseProblem  [rooty-sshconfig]

| Field | Type | Constraints |
|-------|------|-------------|
| path | absolute path | |
| line_number | int | 1-based; ≥ 1 |
| severity | `Warning` \| `Error` | `Error` only for lines that cannot be parsed at all |
| message_id | string | Fluent message ID (FR-010c) |

Examples: unknown keyword, missing argument, include cycle, missing include file, duplicate
alias, tag line outside a `Host` block.

## ConfigSet  [rooty-sshconfig]

The main file plus all includes in OpenSSH evaluation order.

| Field | Type | Constraints |
|-------|------|-------------|
| root | path | settings `ssh.config_path` if set, else `~/.ssh/config` (`%USERPROFILE%\.ssh\config` on Windows) (FR-001) |
| sources | ordered list of `ConfigSource` | include order = evaluation order; `Include` depth ≤ 16; cycles detected by canonical path; paths inside `~/.ssh/.rooty-backups/` are never included (FR-002, FR-007a) |
| blocks | ordered list of `Block` | flattened across sources |

**Block** = `Host{ patterns, source_ref, line_range }` | `Match{ criteria, source_ref,
line_range }` | `Global` (directives before the first Host/Match).

---

## Host  [rooty-inventory]

A concrete, connectable entry derived from a `Host` block pattern list.

| Field | Type | Constraints |
|-------|------|-------------|
| id | `HostId` = primary alias | unique; first definition wins (OpenSSH rule), later duplicates → ParseProblem |
| aliases | list of strings | all concrete (non-wildcard, non-negated) patterns of the defining block; ≥ 1 |
| effective | `EffectiveSettings` | |
| tags | ordered set of `Tag` | from the block's `#rooty:tags` line(s) |
| source | `{ path, line_range }` | where the defining block lives (tags are written here) |
| match_dependent | bool | true if any `Match` block could apply → "some settings decided at connect time" note |
| host_key_policy | `Strict` \| `AcceptNew` \| `Off` | derived from `effective` exactly per FR-016c; `AcceptNew` → "new keys accepted automatically", `Off` → "host key checking off" |

**EffectiveSettings**: `hostname` (defaults to alias), `user` (optional → OS user), `port`
(1–65535, default 22), `proxy_jump` (list of hops), `proxy_command` (bool presence),
`identity_files` (list), `strict_host_key_checking`, `user_known_hosts_files` (list),
`known_hosts_command` (optional), `server_alive_interval` (optional). Computed by "first
obtained value wins" over matching Host blocks.

Rules:
- Wildcard (`*`, `?`) or negated (`!`) patterns never become Hosts (FR-003).
- A block `Host web web.prod` yields one Host with `id = web`, aliases `[web, web.prod]`.
- In a block mixing concrete and wildcard patterns, tags apply only to the concrete names
  (FR-013c).

## Tag  [rooty-inventory]

| Field | Type | Constraints |
|-------|------|-------------|
| name | string | trimmed, 1–64 chars, no `,`, CR or LF; display keeps first-seen casing |
| key | string | lowercase `name`; used for equality, grouping, de-duplication, and persisted keys (`tag:<key>`) |

---

## Grouping  [rooty-inventory]

`GroupingMode` = `None` | `Tags` | `Domain`.

**GroupNode** (derived, never persisted except collapse state):

| Field | Type | Constraints |
|-------|------|-------------|
| key | `GroupKey` | `Tag(key)` \| `Untagged` \| `Domain(fqdn)` \| `IpAddresses` \| `NoDomain`; persisted form `tag:<key>`, `untagged`, `domain:<fqdn>`, `ip`, `nodomain` |
| label | string | |
| children | list of GroupNode | Domain mode only: sub-domains nest under registrable domain; empty otherwise |
| hosts | list of HostId | a host may appear in several Tag groups |

Domain derivation (FR-012): registrable domain via Public Suffix List of
`effective.hostname`; unlisted endings: last label is the suffix (three or more labels →
last two labels; two labels → last label). Each additional left label creates a nested node,
down to the parent of the host's own label.

## ViewState  [rooty-inventory]

| Field | Type | Constraints |
|-------|------|-------------|
| view_mode | `Cards` \| `List` | persisted (FR-008) |
| grouping | `GroupingMode` | persisted |
| sort | `SortKey` = `Alias` \| `Hostname` \| `Health` \| `Column(ColumnId)` | `Health` only when metrics are on for some host; `Column` only in list view (FR-010, FR-008a); persisted |
| sort_descending | bool | toggled by activating the same column header again; persisted |
| active_column_layout | string | name of a `ColumnLayout`; must exist, else `"Default"`; persisted |
| collapsed_groups | set of `GroupKey` | persisted (FR-014); follows tag renames (FR-013b) |
| search_query | string | not persisted |

## ColumnLayout  [rooty-settings]

| Field | Type | Constraints |
|-------|------|-------------|
| name | string | 1–40 chars, unique; `"Default"` always exists and cannot be deleted |
| columns | ordered list of `ColumnId` | `ColumnId` ∈ status, alias, hostname, user, port, tags, cpu, memory, disk, load, uptime, updated; must contain `alias`; no duplicates |
| widths | map ColumnId → int | logical px, 40–800; missing = automatic |

Metric columns are rendered only when metrics are on for any visible host (FR-008a).

---

## MetricsSetting  [rooty-metrics]

One value per scope: global, group (keyed by `GroupKey`), host (keyed by alias).

| Field | Type | Constraints |
|-------|------|-------------|
| enabled | optional bool | global default `false` (FR-018); enabling must not raise the total enabled hosts above 500, else refused with nothing applied (FR-018a) |
| interval_secs | optional int | ≥ 10; global default 60 (FR-020) |
| thresholds | optional `{ cpu, memory, disk }`, each optional int | each 50–100; global default 90 each; **global and host scopes only** — not allowed at group scope (FR-025) |

Resolution per field: host → most specific group (domain group, then tag groups in tag
order) → global. For `thresholds`, each metric resolves separately: host → global.

Global-only settings: `paused` (bool, FR-024), `power_saving` (bool, default true, FR-024a),
`max_concurrent_probes` (int 1–32, default 8, FR-023).

**Effective interval** = configured interval × (2 if on battery and power saving on) ×
stretch factor from FR-023a; staleness uses the effective interval.

## MetricKind  [rooty-metrics]

| Field | Type | Constraints |
|-------|------|-------------|
| id | string | one of `cpu_pct`, `mem_pct`, `disk_root_pct`, `load_1m`, `uptime_secs` in v1; unique |
| probe_keys | list of strings | keys read from probe output |
| threshold_applies | bool | true for cpu, mem, disk only |

Plus `parse(fields) → value` and `format(value, locale)` functions; registry order is display
order (FR-019).

## MetricsSnapshot  [rooty-metrics]

| Field | Type | Constraints |
|-------|------|-------------|
| host | HostId | |
| values | map MetricKind → value | from the last successful probe; kept (marked stale) in `Unreachable` |
| collected_at | optional timestamp | time of last *successful* probe |
| attempted_at | optional timestamp | time of last probe attempt |
| last_error | optional string | failing hop named for jump-host failures |
| state | `ProbeState` | see below |
| over_threshold | set of MetricKind | only kinds with `threshold_applies`; value > effective threshold (FR-025) |
| display_label | optional `ReducedOnBattery` \| `PausedLowPower` \| `PausedByUser` | label, not a state (FR-024, FR-024a) |

**ProbeState** and FR-010 health order (index 1 = most urgent):

| Order | State | FR-010b summary category |
|-------|-------|--------------------------|
| 1 | `HostKeyChanged` | host key changed |
| 2 | `Unreachable` | unreachable |
| 3 | `Ok` with `over_threshold` non-empty | over threshold |
| 4 | `AuthRequired`, `HostKeyUntrusted` | authentication required / host key not trusted |
| 5 | `Stale` | stale |
| 6 | `Ok` | OK |
| 7 | `Unavailable` | metrics unavailable |
| 8 | `Disabled`, `Pending` | metrics off |

Transitions (FR-022):

```text
Disabled ──enable──▶ Pending ──probe ok──▶ Ok
                        │                    │
                        └──probe fails──▶ {Unreachable | AuthRequired | HostKeyUntrusted | HostKeyChanged | Unavailable}
Ok ──age > 2×effective interval──▶ Stale        any ──disable──▶ Disabled
any failure state ──next probe ok──▶ Ok   any ──global pause / low-power──▶ (state kept, no probes)
```

`HostKeyChanged` pauses probing for that host until the known-hosts file changes or the user
chooses "check again" (FR-016b).

---

## Session  [rooty-terminal / rooty-app]

| Field | Type | Constraints |
|-------|------|-------------|
| id | SessionId | unique per app run |
| host | HostId | |
| title | string | alias (+ " (n)" if several tabs to the same host) |
| state | `Connecting` \| `Connected` \| `Disconnected{ exit_code, end_reason }` | `end_reason` uses `ConnectionRecord.end_reason` values |
| host_in_config | bool | false after a reload drops the alias → "host no longer in config" marker; reconnect disabled (FR-017h) |
| host_key_policy | copy of `Host.host_key_policy` at connect | drives the FR-016c tab marker |
| started_at | timestamp | |
| terminal | handle to emulator + PTY | not persisted |

Transitions: Connecting → Connected (first PTY output) → Disconnected (process exit, incl.
keep-alive timeout after wake, research R23); Disconnected → Connecting (Reconnect button or
Enter, only if `host_in_config`) spawns a new process.

## ConnectionRecord  [rooty-settings]

Stored in `history.toml` (contract: [history-file.md](./contracts/history-file.md)).

| Field | Type | Constraints |
|-------|------|-------------|
| host_alias | string | HostId at connect time |
| started_at | timestamp (UTC) | |
| duration_secs | int | ≥ 0; 0 when it failed to connect; while running, rewritten at least every 5 minutes |
| end_reason | enum | `Running` (only while the session is open) · `UserClosed` · `RemoteDisconnect` · `NetworkLost` · `Failed(FailureCategory)` · `EndedUnexpectedly`; `FailureCategory` ∈ `Unreachable`, `AuthRejected`, `HostKeyChanged`, `HostKeyRejected`, `SshMissing`, `Other` |

Rules: a record is written with `Running` when the session starts; at start-up any `Running`
record (left by a crash or OS shutdown) becomes `EndedUnexpectedly` with its last duration
(FR-017i, research R33). Entries older than 90 days are pruned at startup and daily; cleared per host or
entirely on request; most recent `started_at` per alias feeds FR-009 ranking; never written to
logs or crash reports (FR-030); kept 30 days after the alias disappears (FR-038).

## TabLayout  [rooty-settings]

| Field | Type | Constraints |
|-------|------|-------------|
| schema_version | int | FR-035 |
| saved_at | timestamp | |
| tabs | ordered list of `{ host }` | host aliases only, no terminal content; tabs with `host_in_config = false` are not written (FR-017d, FR-017h) |
| active_index | int | 0 ≤ index < len(tabs), or 0 when empty |

Written on every tab open/close/reorder and on exit (survives crashes).

## AppearanceProfile  [rooty-settings]

| Field | Type | Constraints |
|-------|------|-------------|
| name | string | 1–40 chars, unique; `"Default"` always exists |
| font_family | string | empty = platform monospace default |
| font_size | int | 6–72 pt |
| theme | ThemeId | must exist; falls back to the default built-in theme if deleted |
| cursor_style | `Block` \| `Bar` \| `Underline` | |
| cursor_blink | bool | |

Terminal-wide: `scrollback_lines` 1,000–100,000, default 10,000; `announce_output` bool,
default true (FR-010d).

## Theme  [rooty-settings]

| Field | Type | Constraints |
|-------|------|-------------|
| id | ThemeId | built-in: `rooty-*`; imported: `imported:<slug>` |
| name | string | 1–64 chars |
| source | `BuiltIn` \| `Imported{ format }` | format ∈ `Iterm2`, `WindowsTerminal`, `Base16`, `Alacritty` |
| light, dark | `Palette` | built-in: distinct; imported: identical |

**Palette** = foreground, background, cursor, selection, 16 ANSI colors (all `#rrggbb`).
Built-in palettes must meet FR-010b text contrast (checked by a unit test). 4–6 built-ins.

## HostTerminalPrefs  [rooty-settings]  (spec: Clipboard Permission)

Keyed by alias.

| Field | Type | Constraints |
|-------|------|-------------|
| clipboard_write | `Ask` \| `Allow` \| `Deny` | default `Ask` (FR-017e) |
| paste_warning | `Warn` \| `Off` | default `Warn` (FR-017e) |
| profile | optional profile name | must exist, else Default (FR-017g) |
| orphaned_since | optional timestamp | set when alias leaves the config (FR-038) |

## Keymap  [rooty-settings]

| Field | Type | Constraints |
|-------|------|-------------|
| preset | `Default` \| `WindowsTerminal` \| `GnomeTerminal` \| `Iterm2` | |
| bindings | map ActionId → `{ macos?, other? }` keystroke | only overrides stored; ActionId must exist; Windows/Linux keystroke must not be plain Ctrl+key (Ctrl+Tab/Ctrl+Shift+Tab excepted); macOS keystroke must not be a reserved system shortcut; `workspace::CycleFocus` and `hosts::Focus` must stay bound (FR-010a, FR-010f) |

Duplicates are allowed with a warning naming the other action.

## Notice  [rooty-app]

| Field | Type | Constraints |
|-------|------|-------------|
| kind | `NoticeKind` | closed set of 10 kinds from FR-034 (incl. `CouldNotSave`); at most one live notice per kind |
| severity | `Error` \| `Warning` \| `Info` | fixed per kind (FR-034 table) |
| dismissible | bool | fixed per kind |
| content | message ID + args | e.g. list of affected hosts |
| revision | int | incremented when content changes → one screen-reader announcement |
| created_at | timestamp | ordering: severity, then newest first |
| dismissed | bool | in memory only; reset at every start, so a cause still present shows its notice once more (FR-034) |

## AppSettings  [rooty-settings]

See [contracts/settings-schema.md](./contracts/settings-schema.md). Includes ViewState
(persisted parts), ColumnLayouts, MetricsSetting tree, appearance (mode, accent), terminal
settings and profiles, HostTerminalPrefs, close behaviour, restore-tabs prompt, updates,
diagnostics (log level, `debug_until`), crash-report choice, `welcome_shown`,
`link_handler` (AppImage only: opt-in `rooty://` registration, default false, FR-033a).

## AdminPolicy  [rooty-settings]

Read-only `{ updates_disabled: bool }` from the OS policy location (FR-028b); overrides
`AppSettings.updates.enabled`.

## UpdaterState  [rooty-app]

| Field | Type | Constraints |
|-------|------|-------------|
| current_key, revoked_keys | key IDs | FR-028c |
| rotation_sequence | int | highest accepted; a rotation must be strictly greater (FR-028d) |
| staged_version | optional semver | |
| previous_version | optional semver | kept until the new version marks success (FR-028a) |
| failed_starts | int | 0–2; incremented before UI starts, reset on success (main window + settings loaded), decremented on user quit during start-up; a start not succeeding within 60 s stays counted; at 2 → rollback (research R30) |
| skipped_versions | list of semver | |
| reinstall_notice | optional `{ message_id, download_url }` | shown, never acted on (FR-028d) |

## SavedCredential  [rooty-ssh]

| Field | Type | Constraints |
|-------|------|-------------|
| service | string | always `"dev.rooty.Rooty"` |
| account | string | `"<host_id>:password"` or `"<host_id>:passphrase:<identity file path>"` |

Never stored elsewhere, never logged, never used by probes (FR-017, FR-023); never deleted
automatically; listed as orphaned when the alias is absent (FR-038). If the store is locked,
at most one OS unlock request per connection attempt; on failure the session prompts for the
secret and the entry is left unchanged (FR-017f).

## InstanceRequest  [rooty-app]

Message from a second launch to the running instance; see
[contracts/single-instance.md](./contracts/single-instance.md). `{ kind: Activate, hosts:
list of alias, source: Cli \| Link }`; at most 50 aliases.
