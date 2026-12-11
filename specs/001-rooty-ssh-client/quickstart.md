# Quickstart & Validation Guide: Rooty

**Feature**: [spec.md](./spec.md) | **Plan**: [plan.md](./plan.md)

Runnable checks proving each user story end-to-end. Details live in
[data-model.md](./data-model.md) and [contracts/](./contracts/).

## Prerequisites

| Need | Linux | macOS | Windows |
|------|-------|-------|---------|
| Rust (version in `rust-toolchain.toml`) | rustup | rustup | rustup (MSVC) |
| OpenSSH client ≥ 8.4 | distro package | built-in | Optional Feature "OpenSSH Client" |
| Build deps for GPUI | `libxkbcommon`, `wayland`, `vulkan` dev packages | Xcode CLT | VS Build Tools |
| Test SSH server | Docker or Podman | Docker | Docker / WSL |
| Screen reader (a11y checks) | Orca | VoiceOver | Narrator / NVDA |

## Build & automated tests

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                      # unit + contract tests (no network)
cargo test --workspace --features it -- --test-threads=1   # integration; needs the test server
cargo run -p rooty-app
```

## Test SSH server fixture

```bash
tests/fixtures/sshd/up.sh      # starts 2 disposable OpenSSH containers (target + jump host),
                               # writes tests/fixtures/sshd/config (Host target, Host via-jump);
                               # shells use PS1="ROOTY-PROMPT> " (SC-003 timing, research R35)
export ROOTY_SSH_CONFIG=$PWD/tests/fixtures/sshd/config   # point Rooty at the fixture config
```

Reference config for discovery checks: `tests/fixtures/configs/reference.conf` (includes,
`Host *` defaults, multi-alias lines, wildcard/negated patterns, a `Match` block, jump hosts).

Other fixtures: `tests/fixtures/themes/{valid,invalid}/` (one file per import format),
`tests/fixtures/keymaps/{valid,mixed-invalid}.toml`, `tests/fixtures/configs/relaxed.conf`
(hosts with `StrictHostKeyChecking no`, `accept-new`, `UserKnownHostsFile /dev/null`),
`tests/fixtures/updates/` (signed, tampered, backup-key rotation with sequence 1 and a
replayed sequence 1, reinstall notice), `tests/fixtures/settings/corrupt.toml`.

Performance checks (SC-001, SC-003–SC-005, SC-010–SC-014) run with `cargo xtask perf` on the
reference machine: each figure is the p95 of ≥ 20 runs (spec measurement rule).

## Validation scenarios

### S1 — Host overview (Story 1, FR-001–FR-010, SC-001/002/004)

1. Run with `ROOTY_SSH_CONFIG=tests/fixtures/configs/reference.conf`.
   **Expect**: exactly the concrete hosts listed in `reference.expected.toml`; no `*` entries;
   load < 3 s.
2. Toggle cards ↔ list (`hosts::ToggleView`), restart. **Expect**: mode remembered.
3. Type `prod` in search. **Expect**: list narrows while typing.
4. Append a `Host new1` block to an included file and save. **Expect**: `new1` appears ≤ 5 s.
5. Insert a malformed line. **Expect**: other hosts still shown; problem lists file:line.
6. Generate 1,000 hosts (`tests/fixtures/configs/gen.sh 1000`). **Expect**: view/grouping
   switch < 1 s.

### S2 — Connect (Story 2, FR-015–FR-017d)

1. Connect to `target` from its card. **Expect**: tab opens with a shell; `vim`, `top`,
   colours, resize, copy/paste work.
2. Connect to `via-jump`. **Expect**: shell on target through the jump host.
3. First connect to a host with an unknown key. **Expect**: fingerprint prompt; after
   accepting, `ssh target` in a normal terminal does not ask again.
4. Stop the container. **Expect**: tab shows Disconnected with Reconnect; restart container,
   `tabs::Reconnect` reconnects.
5. Open 3 tabs, quit, start again. **Expect**: offer to reopen 3 tabs in the same order.
6. Opt in to saving the password for a password-only host. **Expect**: next connect needs no
   typing; the secret is in the OS keyring and nowhere in logs.

### S3 — Grouping & tags (Story 3, FR-011–FR-014)

1. Group by domain on `reference.conf`. **Expect**: tree matches `reference.expected.toml`
   (`example.com` › `prod.example.com`…; "IP addresses"; "No domain").
2. Add tags `prod, web` to a host defined in an included file; `diff` the file against its
   backup. **Expect**: only one `#rooty:tags` line added; `ssh -G <alias>` output unchanged.
3. `chmod a-w` that file, edit a tag. **Expect**: not saved, message shown.
4. Edit the file externally, then edit a tag in Rooty without reload. **Expect**: conflict
   detected, reload, message shown.

### S4 — Metrics (Story 4, FR-018–FR-025, SC-005)

1. Enable metrics for `target`, interval 30 s. **Expect**: CPU/mem/disk/load/uptime appear;
   values agree with `top`/`free`/`df` on the container within ±5 points.
2. Stop the container. **Expect**: Unreachable; last values marked stale; other hosts fine.
3. Enable metrics for a password-only host. **Expect**: "authentication required", no prompt.
4. Enable for a host with an unknown key. **Expect**: "host key not trusted".
5. `stress --cpu 4` on target. **Expect**: card highlighted (not colour-only) above 90%.
6. Enable for 50 fixture hosts at 30 s. **Expect**: no value older than 60 s; UI responsive.
7. `metrics::TogglePause`. **Expect**: all probing stops (no `ssh` processes) until resumed.

### S5 — Platform, tray, updates, diagnostics, a11y (Story 5, FR-010a–c, FR-017c, FR-026–FR-031)

1. Run S1–S4 on Windows, macOS, Linux (CI matrix + manual sign-off).
2. Set close behaviour to tray; close window. **Expect**: tray icon with health status;
   metrics continue.
3. Point updater at `tests/fixtures/updates/` serving a validly signed and a tampered
   manifest. **Expect**: valid one staged and applied on restart; tampered one discarded and
   logged; open sessions untouched.
4. Grep the log directory for a test password and for terminal output markers. **Expect**:
   no matches.
5. With mouse unplugged and a screen reader on, complete: find host → connect → switch tab →
   change grouping → enable metrics (SC-009).
6. Run `cargo xtask perf` on each OS's reference machine. **Expect**: every SC-001,
   SC-003–SC-005, SC-010–SC-014 figure within target (p95, ≥ 20 runs); SC-003 is the
   scripted switcher → ≤ 4 characters → Enter run against the sshd fixture (research R35).

### S6 — Added requirements (re-plan 2026-12-11)

Overview and navigation:
1. First launch with an empty state dir. **Expect**: hosts shown at once plus the welcome
   panel (config path, crash reporting "off", three tips); after dismissal it does not return
   on restart; `app::ShowWelcome` reopens it (FR-032).
2. Search `prd`. **Expect**: `web-prod-01` matches; exact alias first, then prefix matches, then
   others; equal ranks ordered by most recent connection (FR-009).
3. List view: hide `port`, move `tags` first, resize, save layout "Ops", restart. **Expect**:
   "Ops" active; header Enter sorts, again reverses; screen reader reads a table (FR-008a).
4. `gen.sh 6000`. **Expect**: all hosts load; "Large config — Rooty may be slow" label;
   enabling metrics for a group of 600 is refused naming 500 (FR-037, FR-018a).
5. `workspace::CycleFocus` from inside a terminal. **Expect**: notice area (if any) → overview
   → tab bar → terminal; `hosts::Focus` jumps to overview (FR-010a).
6. Switch OS to dark mode and high contrast. **Expect**: Rooty follows within 1 s; high
   contrast overrides the accent; 200% text scaling has no clipped text (FR-010b, FR-010e).

Connecting and terminal:
7. Load `relaxed.conf`, connect to each host. **Expect**: no Rooty prompt; markers "host key
   checking off" / "new keys accepted automatically" on card, row, details, tab (FR-016c).
8. Run `printf '\e]52;c;aGVsbG8=\a'` remotely. **Expect**: Allow once / Deny / Always allow
   prompt; clipboard unchanged on Deny. Paste two lines into `cat`. **Expect**: warning with
   preview unless bracketed paste is on (FR-017e).
9. Import each file in `themes/valid` (accepted) and `themes/invalid` (rejected with reason);
   assign profile "Production" to `target`. **Expect**: all `target` tabs use it (FR-017g).
10. Remove `target` from the config while its tab is open. **Expect**: session continues;
    "host no longer in config"; Reconnect disabled; restore the block → marker gone (FR-017h).
11. Suspend the laptop 1 min with a tab open (container stopped meanwhile), resume.
    **Expect**: tab "disconnected" within 15 s; Enter reconnects; no auto-reconnect (FR-017j).
12. Host details → History. **Expect**: sessions with end reasons; "Clear" works; history file
    absent from logs (FR-017i).
13. While Rooty runs: `rooty target` → new tab in the running window, second process exits;
    `xdg-open rooty://open/target` → confirmation naming hostname; `rooty://open/target?x=1`
    and unknown aliases → notice, no connection; second launch from another user session →
    "already running in another session" (FR-033, FR-033a).

Grouping, metrics, platform:
14. Rename tag `prod` across two files, making the second read-only first. **Expect**: nothing
    changed, blocking file named. Simulate failure after the first write with the first file
    edited externally. **Expect**: not restored; listed under "Files need review" (FR-013b).
15. On battery: metrics show "reduced on battery" and interval doubles; OS battery saver:
    "paused: low-power mode"; plug in → normal within one interval (FR-024a).
16. Per-host memory threshold 97 on `target`; `stress --vm` to 95%. **Expect**: no highlight;
    at 98% highlight names "memory" (FR-025). `metrics::AnnounceSummary` reads counts and
    names non-OK hosts (FR-010b).
17. Screen reader on, `yes | head -1000` in a tab. **Expect**: "N lines of output", reading
    resumes after 1 s quiet; `terminal::ReviewMode` reads lines (FR-010d).
18. Import `keymaps/mixed-invalid.toml`. **Expect**: invalid entries skipped and listed;
    plain Ctrl+K rejected with reason; presets switch bindings (FR-010f).
19. Replace `settings.toml` with `corrupt.toml`. **Expect**: start succeeds, `.corrupt-<ts>`
    kept, warning notice (FR-035).
20. Updater fixtures: rotation seq 1 accepted, replayed seq 1 rejected; reinstall notice shown,
    nothing downloaded; a build that crashes at start twice → previous version restored and
    "Update rolled back" notice (FR-028a, FR-028d).
21. Remove alias `web1` (with metrics override), add `web1-new`, "Copy settings from…" →
    `web1`. **Expect**: override copied, credentials not; after 30 days (clock fixture)
    `web1` data deleted, credential listed as orphaned (FR-038).
22. Settings → "Reset Rooty…". **Expect**: listed data removed, credentials kept unless
    ticked, `~/.ssh` byte-identical, welcome panel shown again (FR-036).

### S7 — Clarifications after the re-plan

1. Open a tab, scroll 10,000 lines of output at 80 columns. **Expect**: tab adds ≤ 50 MB;
   the scrollback setting shows the estimated memory for the chosen length (SC-012, FR-017g).
2. Host without `ServerAliveInterval`: drop the container's network for 15 s. **Expect**: tab
   "disconnected" within about 12 s. Host with `ServerAliveInterval 60`: no Rooty override
   (`ssh -G` shows 60) (FR-017j).
3. Install the Flatpak from a local repo (`flatpak-builder --install`). **Expect**: S1–S4 pass;
   `ssh` runs on the host (`ps` shows host `ssh`); agent keys work; no self-update offered;
   `rooty://open/target` opens it (FR-026, FR-028b).
4. AppImage first run. **Expect**: welcome panel offers "Open rooty:// links with Rooty",
   unchecked; links do nothing until checked; Reset removes the registration (FR-033a).
5. Updater fixture build that hangs at start: **Expect**: after the second 60 s timeout the
   previous version starts with "Update rolled back". Quitting during start-up twice does not
   roll back (FR-028a).
6. Fill the state disk (`tests/fixtures/fill-disk.sh`) and change a setting. **Expect**: no
   crash; "Could not save a Rooty file" notice naming the file; old file intact; notice clears
   after space is freed and the next save succeeds (FR-035).
7. Lock the keyring, connect to a host with a saved password, cancel the unlock. **Expect**:
   Rooty's password prompt; saved entry still listed (FR-017f).
8. Dismiss a notice whose cause persists, restart. **Expect**: shown once again (FR-034).
9. `kill -9` Rooty with two tabs open, start again. **Expect**: both history entries "ended
   unexpectedly" with durations ≤ 5 min short (FR-017i).
10. Enable debug logging, set the clock back 2 days, restart. **Expect**: debug reverts within
    24 h of running time; no history or log deleted early (FR-029, FR-022, FR-038).
