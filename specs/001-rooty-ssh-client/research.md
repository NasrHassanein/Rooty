# Phase 0 Research: Rooty Desktop SSH Client

**Feature**: [spec.md](./spec.md) | **Plan**: [plan.md](./plan.md) | **Date**: 2026-12-11

User-mandated stack: **Rust** with the **GPUI** UI framework. Each section records
Decision / Rationale / Alternatives considered. Items marked **RISK** need an early spike
(see plan.md → Phase 2 ordering).

---

## R1. SSH transport: system OpenSSH vs. Rust SSH library

**Decision**: Use the platform's **OpenSSH client binary (`ssh`)** for every connection —
interactive sessions run `ssh <alias>` inside a pseudo-terminal; metric probes run
`ssh -T -o BatchMode=yes -o StrictHostKeyChecking=yes <alias> sh -s` with the probe script on
stdin. Minimum supported client: OpenSSH 8.4 (for `SSH_ASKPASS_REQUIRE`). Windows 10 1809+
ships OpenSSH as an optional feature (enabled by default on Windows 11).

**Rationale**:
- FR-015 requires honoring *all* config settings (ProxyJump, ProxyCommand, Match, ciphers,
  agent, certificates, FIDO keys). Only OpenSSH itself does that exactly; reimplementing it is
  the largest avoidable complexity in the product (Constitution II).
- FR-016/FR-016a: OpenSSH already verifies and appends to the known-hosts file in effect,
  honoring `HashKnownHosts` and `UserKnownHostsFile` — Rooty writes nothing itself.
- FR-023: `BatchMode=yes` guarantees no interactive prompt in background probes;
  `StrictHostKeyChecking=yes` guarantees probes never accept unknown keys (FR-016a), except
  for hosts whose own config relaxes checking, which Rooty honors (FR-016c).
- Users' existing agent setup (ssh-agent, Windows OpenSSH agent service, 1Password/Secretive
  agents) works unchanged.

**Alternatives considered**:
- `russh` (pure Rust): full control and no external binary, but requires reimplementing
  config semantics, ProxyJump chains, ProxyCommand, agent protocols per OS, known-hosts
  hashing, and certificate auth. Rejected: large surface, guaranteed divergence from `ssh`.
- `ssh2` (libssh2 bindings): same config gap plus C dependency and weaker algorithm support.

---

## R2. Effective host settings for display

**Decision**: Rooty parses the config itself (lossless parser, R3) and computes display
settings (HostName, User, Port, ProxyJump) with OpenSSH's "first obtained value wins" rule
over `Host` blocks, including wildcard/negated patterns and `Include`. Hosts affected by
`Match` blocks get a "some settings decided at connect time" note (spec Edge Cases).
`ssh -G <alias>` is used on demand (host details panel) to show the authoritative resolved
configuration.

**Rationale**: Running `ssh -G` for 1,000 hosts at start-up costs seconds and breaks SC-001
(3 s). The display resolver only affects what is *shown*; connections always go through
`ssh`, so fidelity of the actual connection is never at risk.

**Alternatives considered**: `ssh -G` for every host at start-up (too slow, spawns 1,000
processes); `ssh2-config` crate (not lossless, can't write tags back, partial semantics).

---

## R3. Config parsing and tag write-back

**Decision**: A hand-written **lossless (concrete-syntax) parser** in crate `rooty-sshconfig`
that keeps every line verbatim (comments, blank lines, indentation, line endings, BOM) and
exposes a typed view on top. Tag edits modify only the `#rooty:tags` line of the target block
(contract: [contracts/tag-comment.md](./contracts/tag-comment.md)); unchanged lines are
re-emitted byte-for-byte.

Write procedure (FR-007, FR-013a):
1. Re-read the file; if its content hash differs from the hash captured at last load →
   abort, reload, notify user.
2. If file is read-only → abort, notify.
3. Copy current file to `~/.ssh/.rooty-backups/<file-name>.<path-hash>.<UTC timestamp>` (folder
   mode 0700 / user-only ACL; backup keeps the original's permissions); keep the newest 10
   per config file (spec FR-007a).
4. Resolve symbolic links to the real target (spec FR-007b); write new content to a temp
   file in the target's directory, `fsync`, then atomic rename over
   the original (`std::fs::rename` = `rename(2)` on Unix, `MoveFileExW(REPLACE_EXISTING)` on
   Windows). Preserve file permissions (OpenSSH rejects group/world-writable configs).

**Rationale**: Byte-for-byte preservation is a hard requirement (Story 3 scenario 7) and no
existing crate is lossless. The grammar is small (keyword + args, `Host`/`Match`/`Include`).

**Testing**: property tests (`proptest`): parse → print is identity for arbitrary inputs;
tag edit changes only the tag line. Golden-file tests from real-world configs.

---

## R4. Terminal emulation and rendering

**Decision**:
- **Emulation**: `alacritty_terminal` (Apache-2.0) for VT parsing, grid, scrollback,
  selection.
- **PTY**: `portable-pty` (MIT; ConPTY on Windows, openpty on Unix).
- **Rendering**: Rooty's own GPUI `Element` (`rooty-terminal` crate) that paints the
  alacritty grid (cells, colors, cursor, selection) and maps GPUI key/mouse events to PTY
  input.

**Rationale**: This is the same proven combination Zed uses. Zed's own `terminal_view` is
**GPL-3.0** and MUST NOT be copied; small community crates (`gpui-terminal`, `gpui_xterm`
[MIT]) exist but are young — Rooty owns its renderer (~1–2k LOC) and may consult
`gpui_xterm` as an MIT reference.

**Alternatives considered**: Spawning the OS terminal (rejected in spec clarification);
`vt100` crate (less complete: no reflow, weaker scrollback); `wezterm-term` (heavier, less
modular).

---

## R5. GPUI framework and UI components

**Decision**: **`gpui-component`** (Longbridge, Apache-2.0) for inputs, virtualized lists,
tabs, dialogs, settings forms, and theming, on the GPUI it is built on: `gpui-pre` and
`gpui-pre-platform` (snapshots of Zed's GPUI on crates.io), all pinned exactly and upgraded
together. Updated after the Phase 1 spikes: see
[ADR 0012](../../docs/adr/0012-gpui-stack-and-msrv.md) and the accessibility results in
[ADR 0008](../../docs/adr/0008-accessibility-spike.md).

**Rationale**: GPUI gives GPU-accelerated rendering suited to a terminal and a
1,000-card grid (SC-004). `gpui-component` avoids building widgets from scratch
(Constitution IV: reuse before build).

**RISK — Accessibility (FR-010b)**: GPUI's AccessKit integration (UI Automation / NSAccessibility
/ AT-SPI) exists in recent GPUI and in forks, and `gpui-component` has accessibility roles
work in progress (2026). Upstream maturity must be verified with a **spike in the first
implementation phase**: a window with a list, button, text input, and terminal must be
navigable with VoiceOver, Narrator, and Orca. If upstream lacks it, mitigation in order:
(1) contribute/patch roles in `gpui-component`; (2) pin a fork with AccessKit support;
(3) record a Complexity Tracking deviation and escalate before Story 1 ships.
The spike MUST also cover: list view exposed as a table with column headers (FR-008a);
one-time announcement of notices (FR-034) and of the on-demand status summary (FR-010b);
throttled terminal-output announcements (FR-010d); 200% text scaling.

**RISK — API stability**: GPUI is pre-1.0 and changes often. Mitigation: pin exact versions,
keep all GPUI code in `rooty-app` and `rooty-terminal` view modules, keep domain crates
GPUI-free so upgrades touch a small surface.

---

## R6. Async runtime and process management

**Decision**: Use GPUI's executors (foreground for UI state, background for work) with
`smol`-family crates (`async-process`, `async-fs`) — **no Tokio**. A semaphore
(`async-lock`) bounds concurrent probes (default 8, FR-023).

**Rationale**: GPUI is built on its own executor compatible with `smol`; a second runtime
adds complexity and thread overhead (Constitution II).

---

## R7. Metrics collection

**Decision**: One SSH exec per refresh per host running a POSIX `sh` probe script
(contract: [contracts/metrics-probe.md](./contracts/metrics-probe.md)) that reads `/proc`
and `df -P /` and prints `key=value` lines. CPU % is computed from two `/proc/stat` samples
taken 1 s apart inside the script. Non-Linux hosts (`uname -s` ≠ `Linux`) return
`unsupported=1` → "metrics unavailable". Probe time-out: 15 s.

Outcome mapping (FR-022): exit 0 + valid output → OK; exit 255 with "Permission denied" →
authentication required; "Host key verification failed" → host key not trusted;
connect/time-out → unreachable (last values kept, marked stale); parse failure or
`unsupported` → metrics unavailable.

Extensibility (FR-019): each metric is a `MetricKind` entry with its probe snippet, parser,
and formatter registered in one table, so new kinds are added without touching scheduling or
display.

**Alternatives considered**: Installing an agent on servers (violates FR-021);
SNMP/node_exporter (requires server setup); persistent multiplexed connection via
`ControlMaster` (not supported on Windows OpenSSH — may be added later as an optimization on
Unix only).

---

## R8. Saved passwords / passphrases (FR-017, opt-in)

**Decision**: `keyring` crate (macOS Keychain, Windows Credential Manager, Secret Service on
Linux). For interactive sessions where the user opted in, Rooty launches `ssh` with
`SSH_ASKPASS=<rooty executable>`, `SSH_ASKPASS_REQUIRE=prefer`, and a per-session one-time
token; the Rooty binary in askpass mode answers from the keyring (contract:
[contracts/askpass-helper.md](./contracts/askpass-helper.md)). Probes never set
`SSH_ASKPASS` (FR-023).

**RISK**: `SSH_ASKPASS` behaviour in Windows OpenSSH must be verified in the platform spike;
fallback is typing the secret into the terminal prompt (feature degrades, nothing breaks).

---

## R9. Domain grouping (FR-012)

**Decision**: `psl` crate (compiled-in Public Suffix List) to find the registrable domain;
labels below it form nested sub-groups. IPv4/IPv6 literals → "IP addresses"; single-label
names → "No domain".

---

## R10. File watching (FR-005)

**Decision**: `notify` crate (+ `notify-debouncer-full`, 300 ms debounce) watching the main
config and every resolved include file; the watch set is recomputed after each reload.
Editors that save via rename are handled by watching parent directories.

---

## R11. Settings and tab-layout persistence (FR-027, FR-017d)

**Decision**: TOML files in the per-user config directory from the `directories` crate
(`~/.config/rooty`, `~/Library/Application Support/dev.rooty.Rooty`,
`%APPDATA%\rooty\Rooty\config`), with a `schema_version` field and forward migrations
(contract: [contracts/settings-schema.md](./contracts/settings-schema.md)). Written with the
same atomic temp-file + rename helper as R3 (shared in `rooty-fsutil`).

---

## R12. System tray / menu bar (FR-017c)

**Decision**: `tray-icon` crate (Windows, macOS, Linux via AppIndicator/StatusNotifierItem).
On Linux sessions without a StatusNotifier host, the setting is disabled with an explanation
(spec Edge Cases).

---

## R13. Auto-update (FR-028, FR-028a–d)

**Decision**: Rooty-owned updater module: fetch a signed JSON manifest over HTTPS
(contract: [contracts/update-manifest.md](./contracts/update-manifest.md)), verify an
**Ed25519 (minisign)** signature against the current key (or the backup key for key
rotation, with a strictly increasing sequence number), download the artifact, verify its
SHA-256 and signature, stage it, and apply on next start. Never closes sessions.

Per-platform layout and rollback (FR-028a — "keep previous version until the new one
started; restore after 2 failed starts"):

| Platform | Install layout | Apply | Rollback |
|----------|----------------|-------|----------|
| Windows | Per-user MSI installs to `%LOCALAPPDATA%\Programs\Rooty\`: a tiny stable launcher `Rooty.exe` plus versioned `app-<version>\` folders. The MSI is used only for first install, `rooty://` registration and uninstall. | Update artifact is a signed zip of `app-<version>\`; launcher switches `current` in `launcher.toml` | Launcher counts starts; after 2 failures without the success marker it switches back to the previous folder (running EXEs cannot be replaced on Windows, so a separate launcher is required) |
| macOS | `.app` bundle | Replace bundle (previous kept in data dir) | Early start-up guard in `main` (before any UI) sees 2 failed starts, restores the previous bundle and relaunches it |
| Linux AppImage | single file | Replace file (previous kept in data dir) | Same early guard as macOS |
| Linux deb/rpm (and any distro or Flatpak build) | package manager | built-in updater compiled out (`--features distro-package`) | n/a |

"Started successfully" = main window shown and settings loaded; a failed start is a crash
before that or not reaching it within 60 s (detection: R30); a user quit during start-up does
not count. Failures and rollbacks are logged and surfaced with the "Update rolled back"
notice (FR-034). Platform code signing (Apple notarization, Windows Authenticode) is
additionally required.

**Alternatives considered**: `self_update` (no signature verification by default);
`cargo-packager-updater` (fallback); Velopack (handles Windows layout well, but its feed has
no minisign-style manifest signing or key rotation — would need wrapping anyway); running
the MSI on every update (no clean way to roll back automatically).

## R14. Logging and crash reports (FR-029–FR-031)

**Decision**: `tracing` + a size-based rotating writer (`file-rotate`, MIT/Apache) in the
per-user log directory: rotate at **2 MB**, keep **5** files (10 MB total), delete oldest
first; at start-up and daily, delete log files older than **14 days** (FR-029). Debug level
stores `debug_until = now + 24 h` in settings; expiry uses the monotonic clock while running
and the start-up rule in R34, so clock changes cannot extend it. A redaction layer drops fields named `password`, `passphrase`,
`secret`, `token`, never logs PTY byte streams, and never logs connection-history records
(FR-030). Crash reports: `sentry` crate, **initialized only when the user has opted in**,
with `send_default_pii = false` and a `before_send` hook that strips hostnames, usernames,
paths under the home directory, and breadcrumbs.

**Alternatives considered**: `tracing-appender` alone (time-based rotation only, cannot
enforce 2 MB × 5).

## R15. Localization (FR-010c)

**Decision**: Project Fluent (`fluent-bundle`) with `en-US.ftl` as the only shipped locale
(`fluent-langneg` is added with a second locale; it pulls an older ICU); OS locale from `sys-locale`; numbers/dates formatted with
`icu` (ICU4X) using the detected locale. All UI strings are referenced by message ID; a
lint test fails on string literals passed to text elements in `rooty-app`.

---

## R16. Tooling and quality gates (Constitution I, V, VII)

**Decision**: Rust stable (MSRV pinned in `rust-toolchain.toml`, 1.100+, ADR 0012), `cargo fmt`,
`cargo clippy -D warnings`, `#![deny(missing_docs)]` on library crates, `cargo test`
(+ `cargo nextest` in CI), `proptest` for parsers, `insta` for snapshot tests,
`cargo-llvm-cov` for changed-code coverage, `cargo-deny` for licenses/advisories (rejects
GPL to protect against accidental Zed-code copying), CI matrix on Windows/macOS/Linux.
Integration tests use a disposable OpenSSH server container (`linuxserver/openssh-server`)
on Linux CI.

---

## Decisions added in re-plan (2026-12-11)

These cover requirements added during clarification after the first plan. New third-party
crates are justified here (Constitution II); licenses are checked by `cargo-deny`
(no GPL/AGPL; MPL-2.0 allowed as file-level copyleft).

## R17. Fuzzy search and ranking (FR-009, SC-010)

**Decision**: Rooty's own matcher in `rooty-inventory::search`: lowercase the query, split on
spaces; a host matches when every word is an in-order subsequence of at least one of alias,
hostname, user, or a tag. Rank tiers: (1) exact alias, (2) alias prefix, (3) other matches
scored by `nucleo-matcher` (MPL-2.0, from the Helix editor) for closeness; ties by most
recent `ConnectionRecord.started_at`, then alias. A precomputed lowercase index per host keeps
5,000 hosts within the SC-014 budget (target: < 10 ms per keystroke at 1,000 hosts).

**Alternatives considered**: `fuzzy-matcher` (unmaintained); scoring-only use of nucleo for
all tiers (does not give the spec's exact/prefix tiers).

## R18. Single instance and launch requests (FR-033, FR-033a)

**Decision**: An exclusive lock on `<state dir>/instance.lock` (`std::fs::File::try_lock`,
stable since Rust 1.89) decides who runs. The running instance writes its OS session ID into
`instance.json` and listens on a per-user local socket (`interprocess` crate, MIT/Apache:
Unix domain socket under the state dir on macOS/Linux; named pipe `\\.\pipe\rooty-<user SID>`
with a user-only ACL on Windows). A second launch: reads `instance.json`; if the session ID
differs from its own (Linux `XDG_SESSION_ID`, macOS audit session ID, Windows
`ProcessIdToSessionId`) it shows "Rooty is already running in another session of this
account" and exits; otherwise it sends one request (contract:
[contracts/single-instance.md](./contracts/single-instance.md)) and waits ≤ 5 s for an
acknowledgement. The second instance opens no other file.

**Alternatives considered**: `single-instance` crate (no cross-session detection, no
message passing); D-Bus activation (Linux only).

## R19. Light/dark mode, accent color, high contrast (FR-010e, FR-010b)

**Decision**: Light/dark from GPUI's window appearance and its change observer. Accent and
high-contrast via a small `rooty-app::os_appearance` module: macOS
`NSColor.controlAccentColor` and `accessibilityDisplayShouldIncreaseContrast` (`objc2`);
Windows `UISettings` accent and `SPI_GETHIGHCONTRAST` (`windows` crate); Linux
`org.freedesktop.appearance` `accent-color` and `contrast` via the XDG Settings portal
(`zbus`, MIT, using its `async-io` backend — no Tokio). Missing values fall back to the
first palette color / normal contrast. The accent palette is fixed at build time and every
entry is checked against FR-010b ratios by a unit test.

**Timing (FR-010e, ≤ 1 s)**: Rooty listens for change notifications and never polls — GPUI's
window-appearance observer for light/dark, plus macOS
`NSSystemColorsDidChangeNotification` / accessibility-display notification, Windows
`UISettings.ColorValuesChanged` and `WM_SETTINGCHANGE`, and the portal's `SettingChanged`
signal on Linux. On a notification the theme tokens are recomputed and all windows redrawn
in the next frame. A unit test drives a fake appearance source and asserts the new tokens
are in effect before the next frame; quickstart S6 step 6 times the real switch.

## R20. Terminal theme import (FR-017g)

**Decision**: Import converts to Rooty's internal theme TOML (contract:
[contracts/theme-file.md](./contracts/theme-file.md)). Parsers: iTerm2 `.itermcolors`
(XML plist) with `plist` (MIT); Windows Terminal scheme with `serde_json`; Base16 YAML with
`yaml-rust2` (MIT/Apache; flat `baseXX: "rrggbb"` keys only); Alacritty TOML with `toml`
(only `[colors]`). A file is rejected with a reason when required colors (16 ANSI +
foreground + background) are missing or malformed. Imported themes have no light/dark pair;
the same colors are used in both modes.

**Alternatives considered**: `serde_yaml` (deprecated upstream); `serde_yml` (maintenance and
soundness concerns).

## R21. Keymap, presets, and keyboard layouts (FR-010f)

**Decision**: Bindings are stored as GPUI keystroke strings in `keymap.toml` (contract:
[contracts/keyboard-shortcuts.md](./contracts/keyboard-shortcuts.md)). The "no plain Ctrl+key"
rule checks modifiers only, so it is layout-independent. Digit shortcuts (Ctrl+Shift+1) are
matched on the physical key where GPUI reports it; this is verified in the a11y/keyboard spike
with AZERTY and QWERTZ layouts. Presets are static tables shipped in the binary.

## R22. Power state (FR-024a) and sleep/wake for metrics

**Decision**: `rooty-app::power` polls every 60 s and on OS change events where available:
Windows `GetSystemPowerStatus` (AC line, battery-saver flag); macOS IOKit power-source info
and `NSProcessInfo.isLowPowerModeEnabled`; Linux UPower `OnBattery` and power-profiles-daemon
`ActiveProfile == "power-saver"` over D-Bus (`zbus`). Unknown → treated as on AC, not
low-power. The metrics scheduler uses monotonic time; when wall-clock time jumps more than
2× the interval (sleep), it discards overdue slots and re-spreads probes, so no burst occurs.

## R23. Detecting dead sessions after wake or network change (FR-017j)

**Decision**: Rely on OpenSSH keep-alives, not a Rooty-side probe. When the host's effective
config (from `ssh -G`) leaves `ServerAliveInterval` at 0, Rooty passes
`-o ServerAliveInterval=3 -o ServerAliveCountMax=3`, so a dead connection exits `ssh`
within about 12 s after wake; the PTY exit marks the tab "disconnected". When the user set
their own keep-alive values, Rooty passes nothing and their values decide timing.

**Status**: Accepted in the spec (clarification 2026-12-11): the 15 s bound applies only to
hosts without user keep-alive settings, and the help documents that such sessions also end
after network outages of about 9 s or more.

**Alternatives considered**: OS wake notifications plus an in-band check (impossible without
touching the remote shell); `ControlMaster` checks (not on Windows OpenSSH); a relaxed
default with fast re-checks after wake (a running `ssh` cannot change its keep-alive timing).

## R24. Terminal memory vs SC-012

**Finding**: `alacritty_terminal` stores each cell in 24 bytes: about 19 MB per tab for a full
10,000-line scrollback at 80 columns, about 190 MB at 100,000 lines.

**Decision**: Keep `alacritty_terminal`. Per the clarified SC-012, the ≤ 50 MB per-tab target
is measured at the default 10,000 lines and 80 columns. The scrollback setting shows an
estimate `lines × columns × 24 B` (at the current window width) next to the value (FR-017g).

**Alternatives considered**: a compact scrollback store (requires forking the emulator;
rejected under Constitution II).

## R25. Notices and screen-reader announcements (FR-034, FR-010b, FR-010d)

**Decision**: A `Notice` registry in `rooty-app::notices` holds at most one notice per kind
(the closed set in FR-034); content changes bump a revision that triggers one announcement.
Dismissals are kept in memory for the run only; a cause that still exists at next start
shows its notice once more (clarified in FR-034). The set has 10 kinds, including "Could not
save a Rooty file" (FR-035, see R11). Terminal output announcements are throttled in
`rooty-terminal::view::a11y` (500 ms coalescing, > 20 lines/s → "N lines of output").

## R26. `rooty://` link handler registration (FR-033a)

Code location: `rooty-app::link_registration` (register, unregister, is-registered; used by
the welcome panel, settings, and Reset).

**Decision**: macOS `CFBundleURLTypes` in `Info.plist` (URL delivered via GPUI's open-URL
callback); Windows MSI writes `HKCU\Software\Classes\rooty`; deb/rpm and the Flatpak
install a `.desktop` file with `MimeType=x-scheme-handler/rooty`. The AppImage registers
**only on opt-in**: the welcome panel and settings offer "Open rooty:// links with Rooty"
(unchecked); when checked, Rooty writes `~/.local/share/applications/dev.rooty.Rooty.desktop`
(pointing at the AppImage's current path) and runs `xdg-mime default`; unchecking or Reset
removes the file and restores the previous default if one was recorded. The URL is parsed with
the `url` crate and must be exactly `rooty://open/<alias>`.

## R27. Packaging matrix (FR-026, FR-028b, FR-036)

**Decision**: Windows x86_64 per-user MSI (WiX v4 via `cargo-wix`/`cargo-packager`), with an
unchecked "Remove my Rooty data" option at uninstall; macOS universal `.app` in a notarized
DMG; Linux x86_64 AppImage (self-updating), deb and rpm (`distro-package` feature, no
self-update), and an official Flatpak on Flathub (`distro-package` feature; Flathub delivers
updates). Flatpak specifics: R29.

## R28. Per-host data lifecycle (FR-038)

**Decision**: On each config reload, per-host tables in `settings.toml` and per-host history
whose alias vanished get `orphaned_since`; the mark is cleared if the alias returns; a daily
sweep deletes entries older than 30 days. Saved credentials are never swept; the credential
page lists entries whose alias is absent as "orphaned".

## R29. Flatpak on Flathub (FR-026, FR-015a, FR-028b)

**Decision**: App ID `dev.rooty.Rooty`, built with `flatpak-builder` and the Freedesktop
runtime plus the Rust SDK extension. The Flatpak must use the host's OpenSSH (FR-015a), so
every `ssh` invocation (sessions, probes, `ssh -G`, version check) is run on the host through
`flatpak-spawn --host`, which forwards the PTY file descriptors. Rooty detects the sandbox
(`/.flatpak-info`) and prefixes the shared command builder (R1) accordingly; nothing else
changes. Finish-args:

| Need | Permission |
|------|------------|
| Run host `ssh` | `--talk-name=org.freedesktop.Flatpak` |
| Real `~/.ssh` (config, includes, known-hosts, backups) | `--filesystem=~/.ssh` |
| SSH agent | `--socket=ssh-auth` |
| Credential store | `--talk-name=org.freedesktop.secrets` |
| Tray | `--talk-name=org.kde.StatusNotifierWatcher` |
| Power state | `--system-talk-name=org.freedesktop.UPower`, `--system-talk-name=net.hadess.PowerProfiles` |
| Display | `--socket=wayland`, `--socket=fallback-x11`, `--device=dri` |
| Network (updater off; crash reports) | `--share=network` |

Askpass (R8) in the Flatpak: host `ssh` cannot execute `/app/bin/rooty`, so `SSH_ASKPASS`
points to a small wrapper script that Rooty writes to
`~/.var/app/dev.rooty.Rooty/data/askpass.sh` (`exec flatpak run --command=rooty
dev.rooty.Rooty "$@"`); the askpass socket lives under `$XDG_RUNTIME_DIR/app/dev.rooty.Rooty/`,
which host and sandbox share. Single-instance session detection reads `XDG_SESSION_ID` via
`flatpak-spawn --host` when absent in the sandbox.

**RISK**: Flathub reviewers must accept `org.freedesktop.Flatpak` (a sandbox escape); it is
granted to terminal and IDE apps with this justification. Verified in a Phase 0 spike; if
refused, v1 ships the same Flatpak from Rooty's own Flatpak repository (`.flatpakrepo` file
on the download page, same permissions, signed with Rooty's GPG key) and the Flathub listing
follows later; a bundled `ssh` is never shipped (spec FR-026).

**Alternatives considered**: bundling OpenSSH in the Flatpak (violates FR-015a, breaks
host agent/FIDO setups); no Flatpak (rejected in clarification).

## R30. Update start-failure detection (FR-028a)

**Decision**: A start is "failed" if the app crashes before the success marker (main window
shown and settings loaded) or does not reach it within 60 s. Mechanism: before any UI, the
launcher (Windows) or the early guard in `main` (macOS, AppImage) increments
`failed_starts` and starts a 60 s watchdog; reaching the success marker resets it to 0; a
user quit during start-up decrements it before exiting. If the watchdog fires, the attempt
stays counted; when `failed_starts` reaches 2 the guard restores the previous version and
relaunches it (the hung process exits). Counted only for the first starts of a newly applied
version.

## R31. Save failures of Rooty-owned files (FR-035)

**Decision**: `rooty-settings::versioned` returns a typed write error; the owning store keeps
its in-memory state, marks itself dirty, and raises the "Could not save a Rooty file" notice
(one per run, listing all affected files and reasons). A retry runs on the next change and on
a 5-minute timer; the notice clears when all dirty stores have saved. The atomic temp-file +
rename write (R3/R11) guarantees the old file is untouched.

## R32. Locked credential store (FR-017f)

**Decision**: When a saved secret is needed, the askpass handler calls the keyring once;
`keyring` on macOS and Secret Service triggers the OS unlock prompt itself; Windows Credential
Manager never locks per entry. On `NoEntry`, `PlatformFailure`, or a cancelled unlock, Rooty
shows its own secret prompt for that session; the entry is never modified. At most one unlock
attempt per connection attempt (guarded per session token).

## R33. Connection history while sessions run (FR-017i)

**Decision**: A record with `end = "running"` is written when a session starts and its
`duration_secs` is rewritten every 5 minutes (one atomic write of `history.toml` for all
running sessions). At start-up, any `running` record — which only exists if the previous run
crashed or the OS shut down — becomes `ended_unexpectedly` with its last duration.

## R34. Clock changes (FR-022, FR-029, FR-017i, FR-038)

**Decision**: Staleness, probe scheduling, retry timers, and the debug limit run on the
monotonic clock (`std::time::Instant`) while Rooty runs. `debug_until` is still stored as
wall-clock time for the settings display; at start, debug reverts if `debug_until` is in the
past or more than 24 h in the future. Retention sweeps (90-day history, 30-day orphans,
14-day logs) compare calendar dates and never delete an entry whose timestamp is in the
future.

## R35. Measuring SC-003 (find and start a session)

**Decision**: `cargo xtask perf` runs a scripted keyboard flow against the real app and the
sshd fixture: config with 200 generated hosts, open the host switcher, type at most 4
characters of a randomly chosen alias, press Enter. The timer starts at the first key event
and stops when the new tab's terminal grid contains the fixture's fixed prompt marker
(`ROOTY-PROMPT>` set as `PS1` in the container). Pass: p95 < 10 s over ≥ 20 runs, like the
other release gates. Keys are injected through GPUI's test input path into a real window,
so no OS-level input automation is needed.

**Rationale**: SC-003 measures a person; a scripted run measures Rooty's share of it
reliably on every OS in CI, and the human share is covered by the SC-008 usability study.

**Alternatives considered**: timing real users only (not repeatable, cannot gate a release);
OS-level input automation (different tool per OS, flaky).

