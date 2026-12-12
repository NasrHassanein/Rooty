---

description: "Task list for Rooty Desktop SSH Client"
---

# Tasks: Rooty Desktop SSH Client

**Input**: Design documents from `/specs/001-rooty-ssh-client/`

**Prerequisites**: plan.md, spec.md (FR-001–FR-038, SC-001–SC-014, 75 clarifications), research.md (R1–R35), data-model.md, contracts/ (9 files), quickstart.md (S1–S7)

**Tests**: Included. The constitution (Principle V, non-negotiable) requires test-first development, a contract test per contract file, and ≥ 80% changed-code coverage. In every phase the "Tests" block comes first: write those tests, see them fail, then implement.

**Organization**: Tasks are grouped by user story so each story can be implemented, tested, and delivered independently.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: Which user story this task belongs to (US1–US5)
- Paths follow plan.md §Project Structure (`crates/<crate>/…`, `tests/…`, `packaging/…`)
- Constrained fields are cited as `data-model.md` `Entity.field`; their rules live there

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Workspace, tooling, fixtures, and de-risking spikes (plan.md §Implementation Phasing step 0)

- [X] T001 Create the cargo workspace with crates `rooty-fsutil`, `rooty-sshconfig`, `rooty-inventory`, `rooty-ssh`, `rooty-metrics`, `rooty-settings`, `rooty-terminal`, `rooty-launcher`, `rooty-app` and the `xtask` package, with dependencies pinned to exact versions per plan.md §Technical Context, in `Cargo.toml`
- [X] T002 [P] Pin MSRV 1.90 (raised to 1.100 by ADR 0012) / edition 2024 in `rust-toolchain.toml`, add `rustfmt.toml`, workspace clippy lints with `-D warnings` in `Cargo.toml`, and `#![deny(missing_docs)]` in every library crate's `src/lib.rs`
- [X] T003 [P] Configure `cargo-deny` (deny GPL/AGPL, allow MPL-2.0, advisories, duplicate check) in `deny.toml`
- [X] T004 [P] Set up CI on Linux, macOS, Windows running fmt, clippy, `cargo nextest`, `cargo deny`, `cargo llvm-cov` with a changed-code ≥ 80% gate, plus a Linux Flatpak build job, in `.github/workflows/ci.yml`
- [X] T005 [P] Create `README.md` (purpose, setup, run, test), `CHANGELOG.md`, and ADR stubs `docs/adr/0001-system-openssh.md`, `0002-terminal-stack.md`, `0003-updater.md`, `0004-single-instance.md`, `0005-relaxed-host-key-policy.md`, `0006-notice-model.md`, `0007-flatpak.md`
- [X] T006 [P] Create config fixtures `tests/fixtures/configs/reference.conf` (+ `includes/`), `reference.expected.toml`, `relaxed.conf` (StrictHostKeyChecking no / accept-new / UserKnownHostsFile /dev/null), and `gen.sh` (N hosts up to 6,000)
- [X] T007 [P] Create the OpenSSH container fixture (target + jump host, password-only host, unknown-key host; shells use `PS1="ROOTY-PROMPT> "` for SC-003 timing, research R35) in `tests/fixtures/sshd/up.sh`
- [X] T008 [P] Create fixtures `tests/fixtures/themes/{valid,invalid}/`, `tests/fixtures/keymaps/{valid,mixed-invalid}.toml`, `tests/fixtures/settings/corrupt.toml`, `tests/fixtures/updates/` (signed, tampered, rotation seq 1, replayed seq 1, reinstall notice, hanging build), and `tests/fixtures/fill-disk.sh`
- [ ] T009 [P] Spike: GPUI + gpui-component accessibility (roles, table semantics, notice and throttled announcements, 200% scaling) with VoiceOver, Narrator/NVDA, Orca; record in `docs/adr/0008-accessibility-spike.md` (research R5)
- [X] T010 [P] Spike: terminal element on alacritty_terminal + portable-pty incl. Windows ConPTY; record in `docs/adr/0002-terminal-stack.md` (research R4)
- [X] T011 [P] Spike: `SSH_ASKPASS` on Windows OpenSSH and cross-session single-instance detection per OS; record in `docs/adr/0004-single-instance.md` (research R8, R18)
- [ ] T012 [P] Spike: tray on GNOME/KDE/Windows/macOS and `rooty://` registration per package incl. AppImage opt-in; record in `docs/adr/0009-tray-and-links.md` (research R12, R26)
- [ ] T013 [P] Spike: AZERTY/QWERTZ shortcut matching and OS accent/high-contrast reading; record in `docs/adr/0010-keyboard-and-appearance.md` (research R19, R21)
- [X] T014 [P] Spike: keep-alive detection of dead sessions after sleep (≤ 15 s) without overriding user keep-alives; record in `docs/adr/0011-session-liveness.md` (research R23)
- [ ] T015 [P] Spike: Flatpak running host `ssh` via `flatpak-spawn --host` with a PTY, askpass wrapper, finish-args review with Flathub, own-repo fallback; record in `docs/adr/0007-flatpak.md` (research R29)
- [X] T016 [P] Spike: update watchdog and rollback with a build that hangs and one that crashes at start (Windows launcher, macOS, AppImage); record in `docs/adr/0003-updater.md` (research R13, R30)

**Checkpoint**: Stop and re-plan if any spike fails (plan.md §Implementation Phasing)

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Shared infrastructure every story needs

**⚠️ CRITICAL**: No user story work begins until this phase is complete

### Tests (write first)

- [X] T017 [P] Tests for atomic write, symlink-chain resolution, backup naming and newest-10 rotation, folder mode 0700 / user-only ACL, permission preservation, and failed write leaving the old file intact in `crates/rooty-fsutil/tests/fsutil.rs` (FR-007, FR-007a, FR-007b)
- [X] T018 [P] Tests for versioned files: corrupt → `.corrupt-<ts>` + defaults, newer → read-only + version sibling, older → `.pre-v<old>`, save failure → typed error with in-memory state kept, in `crates/rooty-settings/tests/versioning.rs` (FR-035; contracts/settings-schema.md §Versioning)
- [X] T019 [P] Contract tests for every key, default, and range in contracts/settings-schema.md in `crates/rooty-settings/tests/settings_contract.rs` (FR-027)
- [X] T020 [P] Tests for per-OS config/state/data/log directories incl. Flatpak `~/.var/app/dev.rooty.Rooty` in `crates/rooty-settings/tests/paths.rs`
- [X] T021 [P] Tests for admin policy reading on Linux, macOS, Windows registry and "managed by your administrator" precedence in `crates/rooty-settings/tests/policy.rs` (FR-028b)
- [X] T022 [P] Tests for logging: 2 MB × 5 rotation, 14-day pruning, debug expiry after 24 h of running time and the start-up rule (past or > 24 h ahead), redaction of secrets, terminal I/O and history, in `crates/rooty-app/tests/logging.rs` (FR-029, FR-030; research R34)
- [X] T023 [P] Tests for Fluent message lookup, OS-locale number/date formatting, and a lint that fails on string literals in UI text in `crates/rooty-app/tests/i18n.rs` (FR-010c)
- [X] T024 [P] Contract tests for single instance: lock, `instance.json`, cross-session message, 5 s no-reply error, request validation, no other file opened by the second launch, in `crates/rooty-app/tests/single_instance.rs` (contracts/single-instance.md; FR-033)
- [X] T025 [P] Tests for the notice registry: 10 kinds, severity order then newest, dismissal lasting until quit, re-announce only on content change, "Could not save a Rooty file" raised on save failure, retried every 5 min and cleared after success, in `crates/rooty-app/tests/notices.rs` (FR-034, FR-035)
- [X] T026 [P] View-model tests for focus cycling (notice area when non-empty → overview → tab bar → terminal) and `hosts::Focus` working from inside a terminal in `crates/rooty-app/tests/focus.rs` (FR-010a)
- [X] T027 [P] Tests for light/dark/system mode, accent palette contrast ratios (4.5:1 text, 3:1 large text and UI elements), high-contrast precedence, re-theme within 1 s of an OS appearance change (fake appearance source; tokens in effect before the next frame), and status colors unaffected by accent in `crates/rooty-app/tests/theme.rs` (FR-010b, FR-010e)
- [X] T028 [P] View-model tests for the command palette (lists registered actions with their current shortcuts, fuzzy filter, runs the chosen action, unavailable actions shown disabled) in `crates/rooty-app/tests/command_palette.rs`

### Implementation

- [X] T029 [P] Implement atomic write-then-rename, symlink resolution, SHA-256 content hash, and backups in `~/.ssh/.rooty-backups/` in `crates/rooty-fsutil/src/{atomic,backup,hash}.rs` (FR-007, FR-007a, FR-007b; data-model.md `ConfigSource.content_hash`)
- [X] T030 Implement per-OS and Flatpak directory resolution in `crates/rooty-settings/src/paths.rs` (research R11, R29)
- [X] T031 Implement the versioned-file framework (schema version, corrupt/newer/older handling, dirty flag and typed save errors) in `crates/rooty-settings/src/versioned.rs` (FR-035; research R31; data-model.md `TabLayout.schema_version`)
- [X] T032 Implement `AppSettings` load/validate/save per contracts/settings-schema.md in `crates/rooty-settings/src/settings.rs` (FR-027)
- [X] T033 [P] Implement admin policy reading in `crates/rooty-settings/src/policy.rs` (FR-028b; data-model.md `AdminPolicy.updates_disabled`)
- [X] T034 [P] Implement tracing with size rotation, 14-day pruning, monotonic debug expiry, start-up revert rule, and redaction layer in `crates/rooty-app/src/logging.rs` (FR-029, FR-030; research R14, R34)
- [X] T035 [P] Implement Fluent i18n and ICU formatting in `crates/rooty-app/src/i18n.rs` and `crates/rooty-app/locales/en-US/rooty.ftl` (FR-010c)
- [X] T036 Implement single-instance lock, `instance.json`, local socket/pipe server and client, OS session detection (incl. Flatpak via `flatpak-spawn --host`) in `crates/rooty-app/src/single_instance.rs` (FR-033; contracts/single-instance.md; data-model.md `InstanceRequest.kind`, `InstanceRequest.hosts`, `InstanceRequest.source`)
- [X] T037 Create the GPUI app shell: `main` order askpass-helper dispatch → update-guard hook → single instance → UI; app state and action registry, in `crates/rooty-app/src/{main.rs,app_state.rs,actions.rs}`
- [X] T038 Implement the command palette in `crates/rooty-app/src/views/command_palette.rs` (contracts/keyboard-shortcuts.md)
- [X] T039 Implement the notice registry and notice area view in `crates/rooty-app/src/notices.rs` and `crates/rooty-app/src/views/notice_area.rs` (FR-034; data-model.md `Notice.kind`, `Notice.severity`, `Notice.dismissible`, `Notice.content`, `Notice.revision`, `Notice.created_at`, `Notice.dismissed`)
- [X] T040 Implement the save monitor that collects dirty stores, raises/clears the "Could not save a Rooty file" notice, and retries on change and every 5 minutes in `crates/rooty-app/src/save_monitor.rs` (FR-035; research R31)
- [X] T041 Implement focus cycling and `hosts::Focus` in `crates/rooty-app/src/focus.rs` (FR-010a; contracts/keyboard-shortcuts.md)
- [X] T042 [P] Implement OS appearance, accent color, and high-contrast reading per platform, listening for OS change notifications (never polling) in `crates/rooty-app/src/os_appearance.rs` (FR-010e; research R19)
- [X] T043 Implement light/dark/system mode, accent palette, high-contrast precedence, and contrast-checked design tokens, re-applied in the next frame after an OS change (≤ 1 s) in `crates/rooty-app/src/theme.rs` (FR-010b, FR-010e)

**Checkpoint**: Foundation ready — user stories can start (US1 and US2 in parallel)

---

## Phase 3: User Story 1 - See all my SSH hosts at a glance (Priority: P1) 🎯 MVP

**Goal**: Read the SSH config and show every concrete host as cards or a list, with fuzzy search, sort, column layouts, live reload, and the first-run welcome panel.

**Independent Test**: Point Rooty at `tests/fixtures/configs/reference.conf`; exactly the hosts in `reference.expected.toml` appear with alias, hostname, user, port; cards/list, search, sort, and column layouts work; edits appear within 5 s (quickstart S1, S6 steps 1–6).

### Tests for User Story 1 (write first) ⚠️

- [X] T044 [P] [US1] Proptest byte-for-byte round-trip and golden-file tests for the lossless parser incl. CRLF and BOM in `crates/rooty-sshconfig/tests/roundtrip.rs`
- [X] T045 [P] [US1] Tests for Include globs, depth ≤ 16, cycles, missing files, and never including `~/.ssh/.rooty-backups/` even via `Include ~/.ssh/*` in `crates/rooty-sshconfig/tests/include.rs` (FR-002, FR-007a)
- [X] T046 [P] [US1] Tests for the effective-settings resolver ("first obtained value wins") and host-key policy derivation exactly per FR-016c in `crates/rooty-sshconfig/tests/resolve.rs` (FR-004, FR-016c)
- [X] T047 [P] [US1] Tests for host extraction (wildcards/negations excluded, multi-alias, first-definition-wins, Match note) against `reference.expected.toml` in `crates/rooty-inventory/tests/hosts.rs` (FR-003, FR-004; SC-002)
- [X] T048 [P] [US1] Tests for parse problems with file:line and other hosts still shown in `crates/rooty-sshconfig/tests/problems.rs` (FR-006)
- [X] T049 [P] [US1] Tests for fuzzy matching and ranking tiers (exact alias, prefix, closeness, recency, alias) in `crates/rooty-inventory/tests/search.rs` (FR-009)
- [X] T050 [P] [US1] Tests for sort by alias, hostname, health order, and list column with reversal in `crates/rooty-inventory/tests/sort.rs` (FR-010, FR-008a)
- [X] T051 [P] [US1] Tests for column layouts (Default undeletable, alias required, widths 40–800, active layout fallback) in `crates/rooty-settings/tests/columns.rs` (FR-008a)
- [X] T052 [P] [US1] Tests for config-path selection and reload within 5 s incl. editors that save by rename in `crates/rooty-app/tests/config_watch.rs` (FR-001, FR-005)
- [X] T053 [P] [US1] View-model tests for the overview: cards/list persistence, empty states, parse-problem panel, "Large config" label above 5,000 hosts, list exposed as a table in `crates/rooty-app/tests/overview.rs` (FR-006, FR-008, FR-008a, FR-037)
- [X] T054 [P] [US1] View-model tests for the host switcher and the welcome panel (shown once, reopenable, crash choice off, AppImage-only link opt-in unchecked) in `crates/rooty-app/tests/{host_switcher,welcome}.rs` (FR-010a, FR-031, FR-032, FR-033a)
- [X] T055 [P] [US1] View-model tests for host details (effective settings, source file:line, Match note, host-key policy explanation, on-demand `ssh -G` result and its error message) in `crates/rooty-app/tests/host_details.rs` (FR-004, FR-016c)
- [X] T056 [P] [US1] Tests for AppImage link registration (writes the desktop file pointing at the current AppImage path, sets and restores the previous default handler, unregister removes it, no-op outside AppImage) in `crates/rooty-app/tests/link_registration.rs` (FR-033a; research R26)
- [ ] T057 [P] [US1] Criterion benchmarks for search per keystroke and grouping switch at 1,000 and 5,000 hosts in `crates/rooty-inventory/benches/scale.rs` (SC-004, SC-010, SC-014)

### Implementation for User Story 1

- [X] T058 [P] [US1] Implement the lexer and lossless line model in `crates/rooty-sshconfig/src/{lexer,parser}.rs` (data-model.md `ConfigSource.path`, `ConfigSource.lines`, `ConfigSource.line_ending`, `ConfigSource.has_bom`, `ConfigSource.problems`, `ParseProblem.path`, `ParseProblem.line_number`, `ParseProblem.severity`, `ParseProblem.message_id`)
- [X] T059 [US1] Implement Include resolution with depth, cycle, and backup-folder exclusion in `crates/rooty-sshconfig/src/include.rs` (FR-002; data-model.md `ConfigSet.root`, `ConfigSet.sources`, `ConfigSet.blocks`)
- [X] T060 [US1] Implement the effective-settings resolver incl. host-key and keep-alive fields in `crates/rooty-sshconfig/src/resolve.rs` (data-model.md `Host.effective`)
- [X] T061 [P] [US1] Implement the `Host` model and extraction in `crates/rooty-inventory/src/host.rs` (FR-003, FR-004, FR-016c; data-model.md `Host.id`, `Host.aliases`, `Host.tags`, `Host.source`, `Host.match_dependent`, `Host.host_key_policy`)
- [X] T062 [P] [US1] Implement fuzzy search with tiered ranking and a recency hook in `crates/rooty-inventory/src/search.rs` (FR-009; research R17)
- [X] T063 [P] [US1] Implement sorting and view state in `crates/rooty-inventory/src/{sort,view_state}.rs` (FR-008, FR-010; data-model.md `ViewState.view_mode`, `ViewState.grouping`, `ViewState.sort`, `ViewState.sort_descending`, `ViewState.active_column_layout`, `ViewState.search_query`)
- [X] T064 [P] [US1] Implement column layouts in `crates/rooty-settings/src/columns.rs` (FR-008a; data-model.md `ColumnLayout.name`, `ColumnLayout.columns`, `ColumnLayout.widths`)
- [X] T065 [US1] Implement config-path selection and file watching in `crates/rooty-app/src/config_watch.rs` (FR-001, FR-005; research R10)
- [X] T066 [US1] Implement the host card view with metric slots and the FR-016c text marker in `crates/rooty-app/src/views/host_card.rs` (FR-004, FR-016c, FR-019a)
- [X] T067 [US1] Implement the list view as an accessible table with show/hide/reorder/resize, saved layouts, and header sort in `crates/rooty-app/src/views/host_list.rs` (FR-008a)
- [X] T068 [US1] Implement the overview: cards/list toggle, search box, sort control, parse-problem panel, empty states, "Large config" label in `crates/rooty-app/src/views/overview.rs` (FR-006, FR-008, FR-037)
- [X] T069 [US1] Implement host details (effective settings, source file:line, Match note, host-key policy explanation, on-demand `ssh -G`) in `crates/rooty-app/src/views/host_details.rs` (FR-004, FR-016c)
- [X] T070 [US1] Implement the quick host switcher in `crates/rooty-app/src/views/host_switcher.rs` (FR-009, FR-010a)
- [X] T071 [US1] Implement AppImage `rooty://` registration and unregistration in `crates/rooty-app/src/link_registration.rs` (FR-033a; research R26)
- [X] T072 [US1] Implement the welcome panel incl. AppImage link-handler opt-in in `crates/rooty-app/src/views/welcome.rs` (FR-031, FR-032, FR-033a; data-model.md `AppSettings.link_handler`)
- [X] T073 [US1] Persist view state and column layouts through settings in `crates/rooty-settings/src/view_state.rs` (FR-008, FR-008a)

**Checkpoint**: US1 complete — quickstart S1 passes

---

## Phase 4: User Story 2 - Connect to a host (Priority: P1)

**Goal**: Interactive sessions through the installed `ssh` in built-in tabs, with host-key safety, secrets, terminal safety and appearance, tab restore, history, liveness after sleep, and launch requests.

**Independent Test**: Connect to `target` and `via-jump` from the sshd fixture; unknown-key prompt and known-hosts append work; disconnect, reconnect, tab restore, history, relaxed-host markers, and `rooty://` confirmation work (quickstart S2, S6 steps 7–13, S7 steps 1–2, 7, 9).

### Tests for User Story 2 (write first) ⚠️

- [X] T074 [P] [US2] Tests for ssh discovery, version ≥ 8.4 banner trigger, command builder for sessions/probes/`ssh -G`, keep-alive injection only when the host sets none, and the Flatpak host prefix in `crates/rooty-ssh/tests/command.rs` (FR-015, FR-015a, FR-017j; research R23, R29)
- [X] T075 [P] [US2] Contract tests for the askpass helper incl. per-session token, never for probes or a second launch, locked store with one unlock attempt then fallback in `crates/rooty-ssh/tests/askpass_contract.rs` (contracts/askpass-helper.md; FR-017, FR-017f)
- [X] T076 [P] [US2] Tests for host-key handling: unknown confirm and append honoring hashing, changed key blocks with old/new fingerprints and removal command, relaxed policies without prompts in `crates/rooty-ssh/tests/host_keys.rs` (FR-016, FR-016a, FR-016b, FR-016c)
- [X] T077 [P] [US2] Tests for keyring credentials (opt-in save, account format, orphan listing, never auto-deleted) in `crates/rooty-ssh/tests/keyring.rs` (FR-017, FR-017f, FR-038)
- [X] T078 [P] [US2] Tests for the terminal sequence policy (OSC 52 ask/allow/deny, reads refused, state-reporting and local-action sequences ignored, capability reports allowed, hyperlink confirm) and paste warnings in `crates/rooty-terminal/tests/security.rs` (FR-017e)
- [X] T079 [P] [US2] Session state-machine tests incl. disconnect on `ssh` exit, reconnect only when host is in config, Enter to reconnect, no auto-reconnect in `crates/rooty-terminal/tests/session.rs` (FR-017b, FR-017h, FR-017j)
- [X] T080 [P] [US2] Tests for tab layout save/restore, skipped removed hosts, and tabs without the host in config not saved in `crates/rooty-settings/tests/tab_layout.rs` (FR-017d, FR-017h)
- [X] T081 [P] [US2] Contract tests for the history file: `running` records, 5-minute duration updates, `ended_unexpectedly` at start, 90-day pruning by date, future-dated records kept, clear per host/all in `crates/rooty-settings/tests/history.rs` (contracts/history-file.md; FR-017i)
- [X] T082 [P] [US2] Contract tests for theme import in all four formats, rejection reasons, and the internal theme file in `crates/rooty-settings/tests/themes.rs` (contracts/theme-file.md; FR-017g)
- [X] T083 [P] [US2] Tests for appearance profiles, per-host terminal preferences, scrollback range and memory estimate, and profile fallback when deleted in `crates/rooty-settings/tests/profiles.rs` (FR-017e, FR-017g; SC-012)
- [X] T084 [P] [US2] Screen-reader throttling tests (≤ 1 announcement per 500 ms, > 20 lines/s summary, resume after 1 s quiet, toggle off) in `crates/rooty-terminal/tests/a11y_throttle.rs` (FR-010d)
- [X] T085 [P] [US2] Tests for launch requests: CLI aliases, `rooty://open/<alias>` validation, mandatory link confirmation, unknown-alias notice in `crates/rooty-app/tests/launch.rs` (FR-033a)
- [X] T086 [P] [US2] View-model tests for tabs: close confirmation, titles, "host no longer in config" and host-key markers, reconnect states, history view, credential page in `crates/rooty-app/tests/tabs.rs` (FR-016c, FR-017b, FR-017f, FR-017h, FR-017i)
- [X] T087 [P] [US2] View-model tests for the terminal settings page (font and cursor choices, scrollback range with memory estimate, theme import errors shown, profile create/delete, output-announcement toggle, per-host clipboard and paste choices) in `crates/rooty-app/tests/settings_terminal.rs` (FR-010d, FR-017e, FR-017g)
- [X] T088 [US2] Integration test against the sshd fixture: connect, jump host, unknown key, password prompt, failure reasons for every failure type incl. failing jump hop, disconnect/reconnect, in `tests/integration/connect.rs` (FR-015, FR-016; SC-006)

### Implementation for User Story 2

- [X] T089 [P] [US2] Implement ssh discovery, version check, and periodic re-check trigger in `crates/rooty-ssh/src/discover.rs` (FR-015a)
- [X] T090 [P] [US2] Implement the shared SSH command builder incl. keep-alive injection and Flatpak `flatpak-spawn --host` prefix in `crates/rooty-ssh/src/command.rs` (FR-015, FR-017j; research R23, R29)
- [X] T091 [US2] Implement askpass helper mode, per-session socket and token, locked-store fallback, and the Flatpak wrapper script in `crates/rooty-ssh/src/askpass.rs` and dispatch in `crates/rooty-app/src/main.rs` (contracts/askpass-helper.md; research R8, R32)
- [X] T092 [P] [US2] Implement the keyring store with orphan detection in `crates/rooty-ssh/src/keyring.rs` (FR-017, FR-017f; data-model.md `SavedCredential.service`, `SavedCredential.account`)
- [X] T093 [US2] Implement host-key decision logic and messages in `crates/rooty-ssh/src/host_keys.rs` (FR-016, FR-016a, FR-016b, FR-016c)
- [X] T094 [US2] Implement the PTY session core and state machine in `crates/rooty-terminal/src/core/session.rs` (FR-017a, FR-017b, FR-017h, FR-017j; data-model.md `Session.id`, `Session.host`, `Session.title`, `Session.state`, `Session.host_in_config`, `Session.host_key_policy`, `Session.started_at`, `Session.terminal`)
- [X] T095 [US2] Implement the terminal sequence policy, OSC 52 approval, hyperlink confirmation, and paste warning in `crates/rooty-terminal/src/core/policy.rs` (FR-017e)
- [X] T096 [US2] Implement the GPUI terminal element with profiles, cursor styles, and scrollback 1,000–100,000 in `crates/rooty-terminal/src/view/element.rs` (FR-017a, FR-017g)
- [X] T097 [US2] Implement terminal screen-reader support (host/state announce, throttled output, line review mode) in `crates/rooty-terminal/src/view/a11y.rs` (FR-010d)
- [X] T098 [P] [US2] Implement built-in themes and the four importers in `crates/rooty-settings/src/themes/{mod,iterm2,windows_terminal,base16,alacritty}.rs` (FR-017g; data-model.md `Theme.id`, `Theme.name`, `Theme.source`, `Theme.light`, `Theme.dark` and their `Palette`)
- [X] T099 [P] [US2] Implement appearance profiles and per-host terminal preferences in `crates/rooty-settings/src/profiles.rs` (FR-017e, FR-017g; data-model.md `AppearanceProfile.name`, `AppearanceProfile.font_family`, `AppearanceProfile.font_size`, `AppearanceProfile.theme`, `AppearanceProfile.cursor_style`, `AppearanceProfile.cursor_blink`, `HostTerminalPrefs.clipboard_write`, `HostTerminalPrefs.paste_warning`, `HostTerminalPrefs.profile`)
- [X] T100 [US2] Implement the tabs view (open, close confirm, reorder, titles, markers, Disconnected/Reconnect button and Enter) in `crates/rooty-app/src/views/tabs.rs` (FR-016c, FR-017b, FR-017h, FR-017j)
- [X] T101 [US2] Implement the connect flow from card/row/switcher incl. host-key dialogs and the secret prompt with save offer in `crates/rooty-app/src/connect.rs` and `crates/rooty-app/src/views/dialogs.rs` (FR-015, FR-016, FR-016b, FR-017f)
- [X] T102 [P] [US2] Implement tab layout persistence and the restore offer in `crates/rooty-settings/src/tab_layout.rs` and `crates/rooty-app/src/restore.rs` (FR-017d; data-model.md `TabLayout.saved_at`, `TabLayout.tabs`, `TabLayout.active_index`)
- [X] T103 [P] [US2] Implement the history store and host-details history view in `crates/rooty-settings/src/history.rs` and `crates/rooty-app/src/views/host_history.rs` (FR-017i; research R33; data-model.md `ConnectionRecord.host_alias`, `ConnectionRecord.started_at`, `ConnectionRecord.duration_secs`, `ConnectionRecord.end_reason`)
- [X] T104 [US2] Wire most-recent connection into search ranking in `crates/rooty-inventory/src/search.rs` (FR-009, FR-017i)
- [X] T105 [US2] Implement the saved-credentials settings page (list, remove, remove all, orphaned, unavailable explanation) in `crates/rooty-app/src/views/settings_credentials.rs` (FR-017f, FR-038)
- [X] T106 [US2] Implement launch-request handling (CLI parsing, link validation and confirmation, forwarding from second launch) in `crates/rooty-app/src/launch.rs` (FR-033, FR-033a; data-model.md `InstanceRequest.hosts`, `InstanceRequest.source`)
- [X] T107 [US2] Implement the terminal settings page (font, cursor, scrollback with memory estimate, theme import, profiles, output announcements, per-host clipboard and paste choices) in `crates/rooty-app/src/views/settings_terminal.rs` (FR-010d, FR-017e, FR-017g)

**Checkpoint**: US1 + US2 = MVP — quickstart S2 passes

---

## Phase 5: User Story 3 - Group hosts by tags or by domain (Priority: P2)

**Goal**: Group by tags or domain; edit tags stored as `#rooty:tags` comments with safe, recoverable write-back.

**Independent Test**: With multi-domain, multi-tag fixtures, switch grouping, collapse groups, edit and rename tags; config files change only in tag lines; failed multi-file renames roll back correctly (quickstart S3, S6 step 14).

### Tests for User Story 3 (write first) ⚠️

- [X] T108 [P] [US3] Contract tests for tag comments (parse, normalize, write, mixed wildcard blocks, CRLF/BOM preserved) in `crates/rooty-sshconfig/tests/tag_contract.rs` (contracts/tag-comment.md; FR-013, FR-013c)
- [X] T109 [P] [US3] Tests for domain grouping with PSL, unlisted suffixes, IPs, and single-label names in `crates/rooty-inventory/tests/grouping.rs` (FR-011, FR-012)
- [X] T110 [P] [US3] Tests for tag writes: read-only and changed-on-disk refusal, symlink target written, backup created in `crates/rooty-sshconfig/tests/tag_write.rs` (FR-007, FR-007b, FR-013a)
- [X] T111 [P] [US3] Tests for multi-file rename/delete: pre-check blocks, rollback only of files matching what Rooty wrote, review notice for others, persisted tag keys renamed in `crates/rooty-sshconfig/tests/tag_ops.rs` (FR-013b)
- [X] T112 [P] [US3] View-model tests for group headers (collapse persistence) and the tag editor (validation, mixed-block warning) in `crates/rooty-app/tests/grouping_views.rs` (FR-013c, FR-014)

### Implementation for User Story 3

- [X] T113 [P] [US3] Implement the tag model and grouping (tags, untagged, domain tree) in `crates/rooty-inventory/src/{tag,grouping}.rs` (FR-011, FR-012; data-model.md `Tag.name`, `Tag.key`, `GroupNode.key`, `GroupNode.label`, `GroupNode.children`, `GroupNode.hosts`)
- [X] T114 [US3] Implement tag line edit and safe write with conflict and read-only checks in `crates/rooty-sshconfig/src/{tags,write}.rs` (FR-007, FR-013, FR-013a; data-model.md `ConfigSource.read_only`, `ConfigSource.content_hash`)
- [X] T115 [US3] Implement global tag rename/delete with written-hash rollback and the "Files need review" notice in `crates/rooty-sshconfig/src/tag_ops.rs` (FR-013b, FR-034)
- [X] T116 [US3] Implement group headers with collapse/expand persistence in `crates/rooty-app/src/views/group_header.rs` (FR-014; data-model.md `ViewState.collapsed_groups`)
- [X] T117 [US3] Implement the tag editor dialog in `crates/rooty-app/src/views/tag_editor.rs` (FR-013, FR-013c)

**Checkpoint**: US3 complete — quickstart S3 passes

---

## Phase 6: User Story 4 - Glance at live server metrics (Priority: P2)

**Goal**: Opt-in, read-only metrics with states, thresholds, power awareness, limits, and an on-demand status summary.

**Independent Test**: Enable metrics for the sshd target at 30 s; values appear and refresh; stop the container → Unreachable then stale; thresholds and per-host overrides highlight; battery/low-power labels and the 500-host cap apply (quickstart S4, S6 steps 15–16).

### Tests for User Story 4 (write first) ⚠️

- [X] T118 [P] [US4] Contract tests for the probe command, output parsing, size limits, exit/stderr → state mapping incl. failing jump hop, and relaxed host-key handling in `crates/rooty-metrics/tests/probe_contract.rs` (contracts/metrics-probe.md; FR-019, FR-021, FR-016c)
- [X] T119 [P] [US4] ProbeState transition tests incl. stale rule on the effective interval, HostKeyChanged pause and resume in `crates/rooty-metrics/tests/state.rs` (FR-016b, FR-022)
- [X] T120 [P] [US4] Scheduler tests (interval ≥ 10 s, override resolution, concurrency, spreading, stretching, battery doubling, low-power pause, 500-host cap, monotonic time, no burst after sleep or clock change) in `crates/rooty-metrics/tests/scheduler.rs` (FR-018, FR-018a, FR-020, FR-023, FR-023a, FR-024, FR-024a)
- [X] T121 [P] [US4] Threshold tests (per metric 50–100, per-host overrides, no group scope, triggering metric named) in `crates/rooty-metrics/tests/thresholds.rs` (FR-025)
- [ ] T122 [P] [US4] Tests for power-state detection fallbacks (unknown → AC, no low-power) in `crates/rooty-app/tests/power.rs` (FR-024a; research R22)
- [ ] T123 [P] [US4] View-model tests for metric display on cards, rows, details, state labels, "updated X ago", and the status summary text in `crates/rooty-app/tests/metrics_views.rs` (FR-010b, FR-019a, FR-022, FR-024a)
- [ ] T124 [P] [US4] View-model tests for metrics controls (enable at global/group/host scope, 500-host refusal message, pause, per-host threshold overrides 50–100, no thresholds at group scope) in `crates/rooty-app/tests/metrics_controls.rs` (FR-018, FR-018a, FR-024, FR-025)
- [X] T125 [US4] Integration test for metrics against the sshd fixture incl. container stop/start and password-only host in `tests/integration/metrics.rs` (FR-021, FR-023; SC-005)

### Implementation for User Story 4

- [X] T126 [P] [US4] Implement the metric-kind registry and probe output parser in `crates/rooty-metrics/src/{registry,parse}.rs` (FR-019; data-model.md `MetricKind.id`, `MetricKind.probe_keys`, `MetricKind.threshold_applies`)
- [X] T127 [US4] Implement the probe runner (BatchMode, no askpass, strict host-key only for `Strict` policy, 15 s timeout) in `crates/rooty-metrics/src/probe.rs` (FR-021, FR-023, FR-016c)
- [X] T128 [US4] Implement the ProbeState machine and snapshots in `crates/rooty-metrics/src/state.rs` (FR-022; data-model.md `MetricsSnapshot.host`, `MetricsSnapshot.values`, `MetricsSnapshot.collected_at`, `MetricsSnapshot.attempted_at`, `MetricsSnapshot.last_error`, `MetricsSnapshot.state`, `MetricsSnapshot.over_threshold`, `MetricsSnapshot.display_label`)
- [X] T129 [US4] Implement the scheduler with overrides, concurrency, spreading, stretching notice, pause, power awareness, and 500-host cap in `crates/rooty-metrics/src/scheduler.rs` (FR-018, FR-018a, FR-020, FR-023a, FR-024, FR-024a; data-model.md `MetricsSetting.enabled`, `MetricsSetting.interval_secs`, `MetricsSetting.paused`, `MetricsSetting.power_saving`, `MetricsSetting.max_concurrent_probes`)
- [ ] T130 [P] [US4] Implement OS power-state detection in `crates/rooty-app/src/power.rs` (FR-024a; research R22)
- [X] T131 [US4] Implement thresholds with per-host overrides in `crates/rooty-metrics/src/thresholds.rs` (FR-025; data-model.md `MetricsSetting.thresholds`)
- [ ] T132 [US4] Render metrics on cards, list columns, and host details incl. labels and "updated X ago" in `crates/rooty-app/src/views/{host_card,host_list,host_details}.rs` (FR-019a, FR-022, FR-024a)
- [ ] T133 [US4] Implement metrics controls (global, group, host enable; pause; threshold overrides in host details) in `crates/rooty-app/src/views/metrics_controls.rs` (FR-018, FR-018a, FR-024, FR-025)
- [ ] T134 [US4] Implement the status-summary action and focusable status area in `crates/rooty-app/src/views/status_area.rs` (FR-010b; contracts/keyboard-shortcuts.md `metrics::AnnounceSummary`)

**Checkpoint**: US4 complete — quickstart S4 passes

---

## Phase 7: User Story 5 - Same experience on Windows, macOS and Linux (Priority: P3)

**Goal**: Platform parity, tray, updates with rollback and key rotation, crash reports, keymap customization, Reset, and packaging (MSI, DMG, AppImage, deb, rpm, Flatpak).

**Independent Test**: Run quickstart S1–S7 on each platform and package in plan.md §Target Platform; tray, updates, rollback, keymap, Reset, and the Flatpak behave as specified.

### Tests for User Story 5 (write first) ⚠️

- [ ] T135 [P] [US5] Contract tests for the update manifest (signature, artifact hash, rotation sequence replay rejection, revoked keys, reinstall notice, skipped versions) in `crates/rooty-app/tests/update_contract.rs` (contracts/update-manifest.md; FR-028, FR-028c, FR-028d)
- [ ] T136 [P] [US5] Tests for start-failure detection and rollback (crash, 60 s watchdog, user quit not counted, two in a row) and opt-out/admin policy/distro-package precedence in `crates/rooty-app/tests/update_rollback.rs` (FR-028a, FR-028b)
- [ ] T137 [P] [US5] Tests for the Windows launcher (version switch, counter, rollback to previous folder) in `crates/rooty-launcher/tests/launcher.rs` (FR-028a; research R13)
- [ ] T138 [P] [US5] Keymap tests (validation, always-bound actions, duplicates warning, import skip report, export round-trip, presets) in `crates/rooty-settings/tests/keymap.rs` (contracts/keyboard-shortcuts.md; FR-010f)
- [ ] T139 [P] [US5] Tests for Reset (exact deletion list, credentials only when ticked, AppImage link registration removed, `~/.ssh` byte-identical, first-run state) in `crates/rooty-app/tests/reset.rs` (FR-036)
- [ ] T140 [P] [US5] Tests for crash-report consent and field allow-list/redaction in `crates/rooty-app/tests/crash.rs` (FR-030, FR-031)
- [ ] T141 [P] [US5] View-model tests for the tray (health indicator, close-to-tray, unsupported Linux tray explanation, quit confirmation) in `crates/rooty-app/tests/tray.rs` (FR-017c)
- [ ] T142 [P] [US5] View-model tests for the Keyboard Shortcuts page and the settings screen (conflict warning, always-bound actions locked, managed-by-administrator state, AppImage link-handler toggle, Reset entry) in `crates/rooty-app/tests/{settings_keymap,settings}.rs` (FR-010f, FR-028b, FR-033a, FR-036)

### Implementation for User Story 5

- [ ] T143 [P] [US5] Implement the tray icon, health indicator, menu, and close-to-tray setting in `crates/rooty-app/src/tray.rs` (FR-017c; research R12)
- [ ] T144 [US5] Implement the updater (check, verify, stage, apply on restart, key rotation with sequence, reinstall notice) in `crates/rooty-app/src/updater.rs` (FR-028, FR-028c, FR-028d; data-model.md `UpdaterState.current_key`, `UpdaterState.revoked_keys`, `UpdaterState.rotation_sequence`, `UpdaterState.staged_version`, `UpdaterState.previous_version`, `UpdaterState.skipped_versions`, `UpdaterState.reinstall_notice`)
- [ ] T145 [US5] Implement the early update guard with 60 s watchdog and rollback for macOS and AppImage in `crates/rooty-app/src/update_guard.rs` (FR-028a; research R30; data-model.md `UpdaterState.failed_starts`)
- [ ] T146 [P] [US5] Implement the Windows launcher in `crates/rooty-launcher/src/main.rs` (FR-028a; research R13)
- [ ] T147 [P] [US5] Implement opt-in crash reporting in `crates/rooty-app/src/crash.rs` (FR-030, FR-031)
- [ ] T148 [P] [US5] Implement keymap storage, validation, import/export, and presets in `crates/rooty-settings/src/keymap.rs` (FR-010f; data-model.md `Keymap.preset`, `Keymap.bindings`)
- [ ] T149 [US5] Implement the Keyboard Shortcuts settings page in `crates/rooty-app/src/views/settings_keymap.rs` (FR-010f)
- [ ] T150 [US5] Implement the settings screen sections (general, appearance, metrics, updates incl. managed state, diagnostics, AppImage link handler, Reset) in `crates/rooty-app/src/views/settings.rs` (FR-007a, FR-010e, FR-017c, FR-024a, FR-028b, FR-029, FR-031, FR-033a; data-model.md `AppSettings.link_handler`)
- [ ] T151 [US5] Implement "Reset Rooty…" in `crates/rooty-app/src/reset.rs` (FR-036)
- [ ] T152 [P] [US5] Package the per-user Windows MSI with launcher layout, optional data removal on uninstall, and `rooty://` registration in `packaging/windows/` (FR-026, FR-033a, FR-036)
- [ ] T153 [P] [US5] Package the macOS universal app, notarized DMG, and URL scheme in `packaging/macos/` (FR-026, FR-033a)
- [ ] T154 [P] [US5] Package the Linux AppImage (self-updating) and deb/rpm (`distro-package`, desktop file with `x-scheme-handler/rooty`) in `packaging/linux/` (FR-026, FR-028b, FR-033a)
- [ ] T155 [P] [US5] Package the Flatpak (`dev.rooty.Rooty.yml`, finish-args per research R29, `distro-package`), submit to Flathub, and set up the own-repo fallback in `packaging/flatpak/` (FR-026, FR-028b)
- [ ] T156 [US5] Document data locations per OS and package, and Reset, in `docs/data-locations.md` (FR-036)

**Checkpoint**: All stories complete — quickstart S5 passes on every platform

---

## Phase 8: Polish & Cross-Cutting Concerns

- [ ] T157 [P] Tests for the per-host data lifecycle (30-day retention, restore on alias return, "Copy settings from…", credentials never moved, future-dated entries kept) in `crates/rooty-settings/tests/orphans.rs` (FR-038)
- [ ] T158 Implement the per-host data lifecycle and "Copy settings from…" in `crates/rooty-settings/src/orphans.rs` and `crates/rooty-app/src/views/host_details.rs` (FR-038; research R28; data-model.md `HostTerminalPrefs.orphaned_since`)
- [ ] T159 [P] Implement the release-gate performance harness (p95 over ≥ 20 runs) for SC-001, SC-003–SC-005, SC-010–SC-014, incl. the scripted SC-003 run (switcher → ≤ 4 characters → Enter, timed to `ROOTY-PROMPT>`; research R35), in `xtask/src/perf.rs` and `tests/perf/`
- [ ] T160 [P] Accessibility pass with VoiceOver, Narrator/NVDA, Orca (SC-009) and contrast/200% scaling checks (FR-010b) recorded in `docs/a11y-report.md`
- [ ] T161 [P] i18n audit: no hard-coded user-facing strings in `crates/rooty-app/src/`; complete `crates/rooty-app/locales/en-US/rooty.ftl` (FR-010c)
- [ ] T162 [P] Security review against `specs/001-rooty-ssh-client/checklists/security.md`; write `docs/adr/0012-threat-model.md`
- [ ] T163 Run quickstart S1–S7 on every platform and package and record results in `docs/release-validation.md` (SC-007)
- [ ] T164 [P] Finalize `README.md`, `CHANGELOG.md`, and `docs/adr/` (Constitution VII)

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: none. Spikes T009–T016 must finish (or trigger a re-plan) before Phase 2.
- **Foundational (Phase 2)**: depends on Setup; blocks all stories.
- **US1 (Phase 3)** and **US2 (Phase 4)**: start after Phase 2 and can run in parallel; US2's connect-from-card (T101) needs US1 views T066–T068; T104 needs T062.
- **US3 (Phase 5)**: needs US1 (hosts, overview).
- **US4 (Phase 6)**: needs US1 (cards/list) and US2's command builder (T090).
- **US5 (Phase 7)**: needs Phase 2; tray health (T143) needs US4 states; Reset (T151) needs the stores from US1/US2.
- **Link registration**: T071 (`link_registration.rs`) is used by the welcome panel (T072), the settings screen (T150) and Reset (T151).
- **Polish (Phase 8)**: after the stories it touches; T158 needs T099, T103, T092.

### Within Each Phase

- Tests first and failing → models → services → views → integration
- Same-file tasks run in order (e.g. T062 → T104 in `search.rs`; T066/T067/T069 → T132; T069 → T158)

### Parallel Opportunities

- Setup: T002–T016 in parallel after T001
- Foundational: tests T017–T028 together; then T029, T033, T034, T035, T042 together
- US1: tests T044–T057 together; then T058, T061, T062, T063, T064 together
- US2: tests T074–T087 together; then T089, T090, T092, T098, T099, T102, T103 together
- US3–US5: each story's tests together; US3, US4, US5 can proceed in parallel once US1 is done

## Parallel Example: User Story 1

```bash
# Tests together:
T044 roundtrip.rs · T045 include.rs · T046 resolve.rs · T047 hosts.rs · T048 problems.rs · T049 search.rs
T050 sort.rs · T051 columns.rs · T052 config_watch.rs · T053 overview.rs · T054 switcher/welcome · T055 host_details.rs
T056 link_registration.rs · T057 scale.rs
# Then independent models together:
T058 lexer/parser · T061 host.rs · T062 search.rs · T063 sort/view_state · T064 columns.rs
```

## Parallel Example: User Story 2

```bash
T074 command.rs · T075 askpass_contract.rs · T076 host_keys.rs · T077 keyring.rs · T078 security.rs · T079 session.rs
T080 tab_layout.rs · T081 history.rs · T082 themes.rs · T083 profiles.rs · T084 a11y_throttle.rs · T085 launch.rs · T086 tabs.rs · T087 settings_terminal.rs
T089 discover.rs · T090 command.rs · T092 keyring.rs · T098 themes/* · T099 profiles.rs · T102 tab_layout.rs · T103 history.rs
```

## Parallel Example: User Story 4

```bash
T118 probe_contract.rs · T119 state.rs · T120 scheduler.rs · T121 thresholds.rs · T122 power.rs · T123 metrics_views.rs · T124 metrics_controls.rs
T126 registry/parse · T130 power.rs
```

---

## Implementation Strategy

### MVP First (User Stories 1 + 2)

1. Phase 1 incl. spikes T009–T016 (stop and re-plan if one fails)
2. Phase 2
3. Phase 3 (US1) → validate quickstart S1
4. Phase 4 (US2) → validate quickstart S2 → MVP: browse and connect

### Incremental Delivery

1. MVP (US1 + US2)
2. + US3 grouping and tags → S3
3. + US4 metrics → S4
4. + US5 tray, updates, keymap, Reset, packaging → S5, S7
5. Polish → S1–S7 on every platform and package (T163)

### Parallel Team Strategy

After Phase 2: developer A on US1, developer B on US2 core (T089–T099); then A → US3, B → US4, C → US5 (packaging T152–T155 can start as soon as the app shell runs).

---

## Notes

- [P] = different files, no dependencies on incomplete tasks
- Commit after each task or logical group; every bug fix gets a regression test (Constitution V)
- Checklists in `checklists/` are reviewer-owned gates; implementation work never ticks them
