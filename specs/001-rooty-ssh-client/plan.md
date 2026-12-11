# Implementation Plan: Rooty Desktop SSH Client

**Branch**: `001-rooty-ssh-client` | **Date**: 2026-12-11 (re-planned three times the same day; latest covers 75 clarifications) | **Spec**: [spec.md](./spec.md)

## Summary

Rooty is a cross-platform desktop SSH client that turns the user's existing OpenSSH config
into a browsable host inventory (cards/list, grouped by tags or domain), opens sessions in a
built-in tabbed terminal, and shows lightweight, opt-in server metrics on a configurable
interval.

Technical approach (from [research.md](./research.md)): a **Rust** cargo workspace with a
**GPUI** + `gpui-component` UI. All connections go through the **system OpenSSH client**
(exact config fidelity, host-key handling, agents) — interactive sessions in a PTY rendered
by an `alacritty_terminal`-based GPUI terminal element; metrics via read-only `BatchMode`
probe scripts. A **lossless config parser** shows hosts and writes `#rooty:tags` comments
back byte-for-byte safely. Domain logic lives in small GPUI-free library crates so it is
testable and reusable without a GUI.

This re-plan covers the full spec (FR-001–FR-038, SC-001–SC-014, 72 clarifications) and
replaces the earlier plan, which predated FR-008a, FR-010b/d/e/f, FR-016c, FR-017g–j,
FR-018a, FR-024a, FR-028d, FR-032–FR-038 and SC-010–SC-014.

## Technical Context

**Language/Version**: Rust stable, MSRV 1.92 (ADR 0012; pinned in `rust-toolchain.toml`), edition 2024

**Primary Dependencies** (each justified in research.md; exact versions pinned at T001):

| Area | Crates | Research |
|------|--------|----------|
| UI | `gpui-pre` (as `gpui`), `gpui-pre-platform`, `gpui-component` (ADR 0012) | R5 |
| Terminal | `alacritty_terminal`, `portable-pty` | R4 |
| Transport | system OpenSSH ≥ 8.4 (not bundled) | R1 |
| Async / processes | `async-process`, `async-lock`, `async-fs` (GPUI executors, no Tokio) | R6 |
| Config & files | `notify` + `notify-debouncer-full`, `sha2`, `directories` | R3, R10, R11 |
| Inventory | `psl`, `nucleo-matcher` | R9, R17 |
| Secrets | `keyring` | R8 |
| Settings & formats | `serde`, `toml`, `serde_json`, `plist`, `yaml-rust2` | R11, R20 |
| OS integration | `tray-icon`, `interprocess`, `url`, `zbus` (Linux), `objc2` (macOS), `windows` (Windows) | R12, R18, R19, R22, R26 |
| Diagnostics | `tracing`, `file-rotate`, `sentry` (opt-in) | R14 |
| Updates | `minisign-verify`, `sha2`, `ureq`, `zip` | R13 |
| i18n | `fluent-bundle`, `fluent-langneg`, `sys-locale`, `icu` | R15 |
| Testing | `proptest`, `insta`, `cargo-nextest`, `cargo-llvm-cov`, `criterion` | R16 |

**Storage**: Local files only, no database — user's SSH config (tag lines only) and
backups in `~/.ssh/.rooty-backups/`; `settings.toml`, `keymap.toml`, `themes/*.toml`
(config dir); `session-layout.toml`, `history.toml`, `instance.lock`/`instance.json`
(state dir); `updater.toml`, `launcher.toml` (data dir); rotating logs; OS keyring. Full
table in [data-model.md](./data-model.md). Every Rooty-owned file is versioned per FR-035.

**Testing**: `cargo nextest`; `proptest` (parser round-trip); `insta` (snapshots);
`gpui::TestAppContext` (view-model tests); contract tests per contract file; integration
tests against disposable OpenSSH containers; `criterion` benchmarks plus a `cargo xtask
perf` harness on the reference machine (p95 over ≥ 20 runs); `cargo-llvm-cov` (changed-code
coverage ≥ 80%)

**Target Platform**: Windows 10 1809+/11 (x86_64), macOS 13+ (Apple Silicon and Intel,
universal build), Linux x86_64 (X11 and Wayland, 2022+ distros). Packages: per-user MSI,
notarized DMG, AppImage, deb, rpm, and an official Flatpak on Flathub (research R27, R29). ARM64 Windows/Linux out of scope (FR-026).

**Project Type**: Desktop application (cargo workspace: 1 app binary, 1 Windows launcher
stub, library crates)

**Performance Goals** (release-gating, p95 over ≥ 20 runs on the reference machine, spec
§Success Criteria):

| Target | Value | Source |
|--------|-------|--------|
| Hosts visible after first launch | < 3 s at 1,000 hosts | SC-001 |
| Find and start a session among 200 hosts | < 10 s, scripted: switcher → ≤ 4 characters → Enter, until the remote prompt (R35) | SC-003 |
| View/grouping switch | < 1 s at 1,000 hosts | SC-004 |
| Metrics freshness | no value older than 2 intervals, 50 hosts @ 30 s | SC-005 |
| Search per keystroke / switcher open | ≤ 50 ms / ≤ 150 ms at 1,000 hosts | SC-010 |
| Keystroke echo / scrolling | ≤ 16 ms / ≥ 60 fps | SC-011 |
| Memory | ≤ 200 MB idle (1,000 hosts, 10 tabs); ≤ 50 MB per tab at default 10,000-line scrollback, 80 columns (R24) | SC-012 |
| CPU hidden in tray | ≤ 1% of one core (50 hosts @ 30 s) | SC-013 |
| 1,001–5,000 hosts | ≤ 3× the SC-001/004/010 values | SC-014 |
| Config change reflected | ≤ 5 s | FR-005 |
| OS light/dark change followed | ≤ 1 s (R19) | FR-010e |
| Dead session after wake marked | ≤ 15 s for hosts without own keep-alive settings (R23) | FR-017j |
| Failed update start detected | crash, or no main window within 60 s (R30) | FR-028a |

**Constraints**: never write user SSH files except tag lines and backups (known-hosts is
appended by `ssh` itself); probes read-only and non-interactive; no secrets, terminal
content or connection history in logs; offline-capable (only updater and opt-in crash
reporting use the network); one instance per user account (FR-033); a second launch opens
no file except `instance.json`; save failures of Rooty files never crash the app (R31);
short timers use monotonic time, retention uses calendar dates (R34); the Flatpak runs `ssh`
on the host (R29).

**Scale/Scope**: up to 5,000 hosts supported (larger loads with a "Large config" label,
FR-037); metrics on ≤ 500 hosts (FR-018a); 20+ concurrent tabs; UI surfaces: overview
(cards, list with column layouts, groups), host details (incl. history, credentials,
thresholds, "Copy settings from…"), tag editor, tabs/terminal, host switcher, command
palette, notice area, status area, welcome panel, settings (general, appearance, terminal
and profiles, metrics, keyboard shortcuts, saved credentials, updates, diagnostics, Reset),
tray menu, dialogs (host key, secrets, link confirmation, paste warning, clipboard).

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| # | Principle | Gate | Pre-research | Post-design |
|---|-----------|------|--------------|-------------|
| I | Code Quality | fmt + clippy `-D warnings` in CI; explicit errors (`thiserror` in libs, `anyhow` only in app); validation at every trust boundary: config files, probe output, settings/keymap/theme/history files, imported themes, update manifest, askpass socket, single-instance socket, `rooty://` links | ✅ | ✅ each boundary has a contract with validation rules |
| II | Simplicity | Reuse system `ssh`; no Tokio; no database; no new dependency without a research entry; keep-alives instead of a custom liveness protocol (R23); no compact scrollback fork (R24) | ✅ | ✅ every crate in the dependency table maps to a research entry |
| III | Readability | One responsibility per crate/module; files ≤ ~400 lines, functions ≤ ~50 lines; names from data-model | ✅ | ✅ structure below |
| IV | Reusability | Shared: atomic write + versioned files (`rooty-fsutil`, `rooty-settings::versioned` — used by 7 file types), SSH command builder (sessions, probes, `ssh -G`), metric-kind registry, notice registry, single fuzzy matcher for search and switcher | ✅ | ✅ |
| V | Testing | Test-first in every phase; parser property tests; contract test per contract file (8); regression test per bug; integration on real OpenSSH; CI on 3 OSes; ≥ 80% changed-code coverage; perf harness for release gates | ✅ | ✅ quickstart S1–S6 |
| VI | Maintainability | Dependencies point inward (app → domain crates); GPUI only in `rooty-app` and `rooty-terminal::view`; OS-specific code isolated in `rooty-app::{os_appearance,power,single_instance}` and `rooty-launcher`; FR-035 versioning; `cargo-deny` | ✅ | ✅ |
| VII | Documentation | README, `#![deny(missing_docs)]` on libs, spec/plan kept current (this re-plan), ADRs for system ssh, terminal stack, updater/rollback, single instance, relaxed host-key policy, notice model, threat model; CHANGELOG; data-locations doc | ✅ | ✅ |

**Result**: PASS. No unjustified violations (see Complexity Tracking). The two items earlier
raised with the spec owner (R23 keep-alives, R24 per-tab memory) are settled in the spec.
Open risks: GPUI accessibility (R5), Windows `SSH_ASKPASS` (R8), keyboard layouts (R21),
Flathub acceptance of host `ssh` access (R29) — all covered by Phase 0 spikes.

## Project Structure

### Documentation (this feature)

```text
specs/001-rooty-ssh-client/
├── plan.md              # This file
├── research.md          # Phase 0 output (R1–R35)
├── data-model.md        # Phase 1 output
├── quickstart.md        # Phase 1 output (S1–S7)
├── contracts/           # Phase 1 output
│   ├── tag-comment.md
│   ├── metrics-probe.md
│   ├── settings-schema.md
│   ├── askpass-helper.md
│   ├── update-manifest.md
│   ├── keyboard-shortcuts.md
│   ├── single-instance.md
│   ├── history-file.md
│   └── theme-file.md
├── checklists/
└── tasks.md             # Phase 2 output (/speckit-tasks)
```

### Source Code (repository root)

```text
Cargo.toml                    # workspace, shared lints, pinned deps
rust-toolchain.toml  rustfmt.toml  deny.toml
README.md  CHANGELOG.md
docs/
├── adr/                      # 0001 system-openssh … 0008 threat-model
└── data-locations.md         # FR-036
xtask/                        # `cargo xtask perf` harness (SC gates)

crates/
├── rooty-fsutil/             # atomic write, symlink resolution, backups, content hash   (no GPUI)
├── rooty-sshconfig/          # lossless parser, includes, resolver, tags, multi-file tag ops (no GPUI)
│   └── src/{lexer,parser,include,resolve,tags,write,tag_ops}.rs
├── rooty-inventory/          # Host, Tag, grouping, fuzzy search, sort, ViewState      (no GPUI)
│   └── src/{host,tag,grouping,search,sort,view_state}.rs
├── rooty-ssh/                # ssh discovery, command builder, host-key policy, askpass, keyring (no GPUI)
│   └── src/{discover,command,host_keys,askpass,keyring}.rs
├── rooty-metrics/            # registry, probe, parser, ProbeState, scheduler, thresholds (no GPUI)
│   └── src/{registry,parse,probe,state,scheduler,thresholds}.rs
├── rooty-settings/           # versioned files, settings, policy, keymap, themes, profiles,
│   │                         # column layouts, tab layout, history, orphans               (no GPUI)
│   └── src/{paths,versioned,settings,policy,keymap,themes/,profiles,columns,tab_layout,history,orphans}.rs
├── rooty-terminal/
│   └── src/core/{session,policy}.rs   src/view/{element,a11y}.rs
├── rooty-launcher/           # Windows-only stable launcher: version switch + rollback (R13)
└── rooty-app/                # binary
    ├── src/
    │   ├── main.rs           # askpass-helper dispatch → early update guard → single instance → UI
    │   ├── app_state.rs  actions.rs  focus.rs  theme.rs  notices.rs  i18n.rs
    │   ├── single_instance.rs  launch.rs  config_watch.rs  connect.rs  restore.rs
    │   ├── link_registration.rs  (AppImage `rooty://` opt-in, R26)
    │   ├── os_appearance.rs  power.rs  tray.rs  updater.rs  logging.rs  crash.rs  reset.rs
    │   └── views/{overview,host_card,host_list,group_header,host_details,host_history,
    │              tag_editor,tabs,host_switcher,command_palette,notice_area,status_area,
    │              welcome,metrics_controls,dialogs,settings,settings_keymap,
    │              settings_credentials}.rs
    └── locales/en-US/rooty.ftl

packaging/{windows,macos,linux,flatpak}/   # flatpak: dev.rooty.Rooty.yml manifest
tests/
├── fixtures/{configs,sshd,updates,themes,keymaps,settings}/
├── integration/              # cross-crate end-to-end tests (feature `it`)
└── perf/                     # scenarios driven by xtask
```

**Structure Decision**: Cargo workspace with one GPUI binary (`rooty-app`), a tiny
Windows-only launcher, and GPUI-free library crates per domain area. Crate boundaries follow
the spec's areas (config, inventory, ssh, metrics, settings, terminal) so each is
unit-tested headless and the fast-moving GPUI dependency is confined to two places. New
persisted entities from the re-plan (keymap, themes, profiles, column layouts, history,
orphans) all live in `rooty-settings`, which owns every Rooty file format.

## Implementation Phasing (input for `/speckit-tasks`)

0. **Spikes (de-risk first; stop and re-plan if one fails)**: GPUI + gpui-component a11y
   incl. table semantics, notice and throttled announcements, 200% scaling (R5); terminal
   element + ConPTY (R4); `SSH_ASKPASS` on Windows OpenSSH (R8); single-instance
   cross-session detection (R18); tray on GNOME/KDE (R12); `rooty://` registration incl.
   AppImage (R26); keyboard layouts AZERTY/QWERTZ (R21); OS accent/high-contrast reading
   (R19); keep-alive detection after sleep (R23); Flatpak with host `ssh` via
   `flatpak-spawn --host`, PTY, askpass wrapper, and Flathub review of permissions (R29);
   update watchdog and rollback on a hanging build (R30).
1. **Foundation**: workspace, CI matrix, lints, `rooty-fsutil`, versioned files (FR-035),
   settings + admin policy, logging (FR-029/030), i18n, single instance, app shell, notice
   area (FR-034), focus cycle (FR-010a), theme/appearance (FR-010e).
2. **Story 1 (P1)**: parser/includes/resolver, Host extraction, fuzzy search (FR-009), sort,
   cards, list with column layouts (FR-008a), overview with Large-config label (FR-037),
   file watching, host details, switcher, welcome panel (FR-032).
3. **Story 2 (P1)**: ssh discovery and command builder, askpass, host-key policy incl.
   FR-016c markers, keyring, terminal core/policy (FR-017e), terminal view with profiles and
   themes (FR-017g), screen-reader support (FR-010d), tabs incl. FR-017h/j, restore, history
   (FR-017i), credential page, launch requests (FR-033a).
4. **Story 3 (P2)**: grouping, tag editor, safe write-back, multi-file rename/rollback.
5. **Story 4 (P2)**: metrics registry/probe/state, scheduler incl. 500 cap and power
   awareness (FR-018a, FR-024a), thresholds with per-host overrides, card/list display,
   status summary (FR-010b).
6. **Story 5 (P3)**: tray, updater with launcher/rollback/key rotation (FR-028a–d), crash
   reporting, keymap editor and presets (FR-010f), settings screen, Reset (FR-036),
   packaging for 3 OSes incl. the Flathub Flatpak and AppImage opt-in link handler.
7. **Polish**: per-host data lifecycle (FR-038), perf harness gates, a11y and i18n audits,
   threat model, docs.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|-----------|------------|-------------------------------------|
| 9 crates instead of a single crate | Headless, fast unit tests for domain logic (V); confines pre-1.0 GPUI churn to 2 crates (VI); `rooty-fsutil`, `rooty-ssh`, `rooty-settings` each have ≥ 2 consumers (IV) | Single crate forces every test to compile GPUI and lets UI types leak into domain logic |
| Windows launcher stub (`rooty-launcher`) | FR-028a automatic rollback; running EXEs cannot be replaced on Windows (R13) | Re-running the MSI per update has no automatic rollback path; Velopack lacks the required manifest signing and key rotation |
| Custom lossless config parser | Byte-for-byte preservation on tag writes (Story 3 sc. 7) | `ssh2-config`, `ssh_config` drop comments/formatting and can't write back |
| Own terminal GPUI element | Zed's terminal view is GPL-3.0; community crates are immature | Spawning an external terminal was rejected in clarification |
| Own updater module | Mandatory signature verification, key rotation with sequence numbers, rollback, "never close sessions" | `self_update` has no signature verification by default; `cargo-packager-updater` kept as fallback |
| Four theme-format converters | FR-017g names exactly four formats | No crate covers all four; each converter is a small mapping to one internal format |
| Flatpak host-command prefix and askpass wrapper | FR-026 requires an official Flatpak that uses the host OpenSSH (FR-015a) | Bundling `ssh` in the sandbox violates FR-015a and breaks host agents/FIDO keys |
| Search tiering on top of `nucleo-matcher` | FR-009 requires exact/prefix tiers and recency tie-breaks that a pure fuzzy score doesn't give | Pure fuzzy score orders results differently from the spec |
