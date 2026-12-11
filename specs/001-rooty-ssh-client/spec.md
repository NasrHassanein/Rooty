# Feature Specification: Rooty Desktop SSH Client

**Feature Branch**: `001-rooty-ssh-client`

**Created**: 2026-12-11

**Status**: Draft

**Input**: User description: "Develop Rooty, a desktop SSH client that works on windows, macos
and linux that relies on ssh client config under ~/.ssh/config to show all ssh hosts as cards or
list groups by tags or top level domains/sub-domains. Rooty can briefly show metrics that are
pulled from those ssh servers according to configurable interval."

## Clarifications

### Session 2026-12-11

- Q: Should sessions open in a built-in terminal or the OS terminal? → A: Built-in, tabbed
  terminal inside Rooty.
- Q: Where are tags stored? → A: As tag comments inside the SSH config file (Rooty writes to
  the config, with backup and format preservation).
- Q: When a new host key is accepted, should Rooty save it to the standard known-hosts file?
  → A: Yes — append to the known-hosts file(s) the SSH config specifies (default
  `~/.ssh/known_hosts`), exactly as standard SSH does.
- Q: May background metrics use a password saved in the OS keychain? → A: No — metrics use
  only non-interactive key/agent authentication; saved passwords are for interactive
  sessions only.
- Q: How should Rooty get updated to new versions? → A: Automatically — updates download
  and install in the background.
- Q: How much should Rooty support keyboard-only use and accessibility? → A: Full keyboard
  operation (incl. quick host switcher) plus screen-reader, high-contrast, and text-size
  support; no formal certification.
- Q: Can users define their own metrics beyond the fixed set? → A: No — fixed set only in v1;
  the metrics design must allow adding custom metrics later.
- Q: What should Rooty record in its own log files for troubleshooting? → A: Local rotating
  log of errors and key events with optional debug level, never secrets or terminal content,
  plus opt-in anonymous crash reports.
- Q: What should happen when the main window is closed? → A: User setting — default quits
  Rooty; optional "keep running in tray/menu bar" continues metrics with a health indicator.
- Q: Should Rooty reopen previously open terminal tabs after a restart? → A: Yes — remember
  open tabs (host + order) and offer to reconnect them on restart; remote shell state and
  scrollback are not preserved.
- Q: What languages should the interface support in v1? → A: English only, with all UI text
  translatable and dates/numbers formatted per the OS locale.
- Q: Where should Rooty keep the backup it makes before editing the SSH config? → A: In a
  single `~/.ssh/.rooty-backups/` folder, newest 10 per config file kept.
- Q: Should a remote server be able to write to the local clipboard through the terminal?
  → A: Ask the first time per host (allow once / deny / always for this host); title changes
  and links allowed; clipboard reads never allowed.
- Q: What happens when metrics are enabled for more hosts than can be collected within the
  interval? → A: Spread probes evenly, never overlap per host, auto-stretch the effective
  interval and show a notice with the actual interval.
- Q: Should metrics distinguish a changed host key from an unknown one? → A: Yes — separate
  prominent "host key changed" warning state; probes for that host pause until resolved.
- Q: On Windows and Linux, how should Rooty's shortcuts coexist with terminal keys? → A:
  Rooty's shortcuts always use Ctrl+Shift+key on Windows/Linux (inside and outside the
  terminal); plain Ctrl+key always goes to the terminal.
- Q: What happens when the OpenSSH client is missing or older than 8.4? → A: Start normally
  and show hosts; persistent banner with OS-specific install steps and a custom `ssh` path
  setting; connect and metrics disabled until resolved; re-checked automatically.
- Q: What should Rooty do if a newly installed update fails to start? → A: Keep the previous
  version until the new one starts successfully; after 2 failed starts roll back
  automatically, skip that release until a newer one exists, log it and tell the user.
- Q: How do users save, see, and remove saved passwords and key passphrases? → A: Offer to
  save after a successful interactive login (default No); Settings → Saved credentials lists
  host and type (never the secret) with Remove per entry and Remove all; host details show
  whether a secret is saved.
- Q: Can automatic updates be turned off, and how do Linux package-manager installs update?
  → A: On by default; user setting can turn them off; an administrator policy can turn them
  off and lock the setting; Linux package-manager installs never self-update.
- Q: Which OS versions and processor types must v1 support? → A: Windows 10 (1809+) and 11 on
  x86_64; macOS 13+ on Apple Silicon and Intel; Linux x86_64 on X11 and Wayland,
  distributions released 2022 or later.
- Q: How should tag changes be written when the SSH config file is a symbolic link? → A:
  Follow the link and atomically write the real target file; the link itself stays
  unchanged; the backup is of the real file.
- Q: Does renaming a tag change it on every host, across several config files? → A: Yes —
  rename on all hosts; pre-check all affected files and change nothing if any cannot be
  written; if a write fails midway, restore already-changed files from their backups.
- Q: How should domain grouping handle internal names whose ending is not a public domain
  suffix (e.g., `.internal`, `.lan`)? → A: Treat the last label as the suffix:
  `web1.corp.internal` → `corp.internal`; `db.lan` → `lan`.
- Q: Where are tags written when a `Host` line mixes concrete names and wildcard patterns
  (e.g., `Host web1 web2 *.prod`)? → A: In that block; the tag applies only to the concrete
  names on the line, never to wildcard matches; the user is warned before writing.
- Q: How should Rooty handle rotation or compromise of the update-signing key? → A: Two keys
  built in (current + offline backup); a manifest signed by the backup key can name a new
  current key and revoke the old one; updates signed only by a revoked key are rejected.
- Q: How much of a terminal tab's content must screen readers be able to read? → A: Tab name
  and state, new output announced (can be turned off), and line-by-line review of the visible
  screen and scrollback; full cursor tracking is out of scope for v1.
- Q: On what hardware must the speed targets hold? → A: A ~5-year-old mid-range laptop
  (4 CPU cores, 8 GB RAM, SSD, integrated graphics, 1080p display) on each supported OS.
- Q: In what order are hosts listed when sorted by health? → A: Host key changed →
  unreachable → over threshold (highest usage first) → authentication required / host key
  not trusted → stale → OK (highest usage first) → metrics unavailable → metrics off; ties
  by alias.
- Q: What do host cards and list rows show when metrics are on? → A: Card: CPU/memory/disk %
  as small bars with numbers, load (1 min) and uptime as text, status label, "updated X
  ago". Row: CPU/memory/disk % as numbers plus status label. All values also in host
  details.
- Q: If a host's SSH config disables host-key checking (`StrictHostKeyChecking no` or
  `UserKnownHostsFile /dev/null`), should Rooty still block on changed keys? → A: No — honor
  the config for sessions and metrics, and show a persistent "host key checking off" marker
  on the host's card, row, and tabs.
- Q: When undoing a failed multi-file tag rename, should Rooty restore a file that was
  edited outside Rooty in the meantime? → A: No — restore only files that still match what
  Rooty wrote; leave externally changed files untouched and list them with their backup
  locations for manual review.
- Q: How does a keyboard-only user move focus out of a focused terminal? → A: Ctrl+Shift+E
  (Cmd+Shift+E on macOS) cycles focus host overview → tab bar → active terminal; Ctrl+Shift+1
  (Cmd+1) jumps to the host overview; both work from inside a terminal.
- Q: How are replayed key-rotation messages prevented, and what if the backup key is lost or
  compromised? → A: Rotations carry an increasing sequence number; Rooty rejects any not
  higher than the last accepted. Backup-key loss requires a manual reinstall, announced via
  an in-app notice signed by the current key.
- Q: Beyond the clipboard, which remote terminal control sequences are blocked, and is there
  paste protection? → A: Block by default all sequences that report local state back or
  trigger local actions; warn before pasting multi-line or control-character text unless
  bracketed paste is on; each warning offers "don't ask again for this host".
- Q: How much can users customize the terminal's appearance in v1? → A: Font family/size,
  4–6 built-in themes (light/dark variants), cursor style, scrollback 1,000–100,000 lines
  (default 10,000), plus custom theme import and per-host appearance profiles.
- Q: Should the app UI have light/dark modes, and how are they chosen? → A: Light and dark;
  default follows the OS live; setting can force light or dark; OS high contrast takes
  precedence; plus a choice of accent color.
- Q: What minimum contrast and text scaling must the UI support? → A: Text ≥ 4.5:1 (large
  text ≥ 3:1); UI elements ≥ 3:1; layout usable at 200% OS text scaling with no clipped
  text.
- Q: Can users remap keyboard shortcuts in v1? → A: Yes — settings page to reassign any
  action with rule enforcement, conflict warnings, and reset; plus keymap file import/export
  and presets resembling other terminals.
- Q: What happens the first time someone opens Rooty? → A: Host overview shown immediately
  plus one dismissible welcome panel (config found / empty-state guidance, crash-report
  choice defaulting to off, three tips); shown once, reopenable from Help.
- Q: What happens if Rooty is started while already running? → A: One instance per user
  account; a second launch brings the running window forward (restoring it from the tray),
  forwards any requested host to open as a new tab, and exits.
- Q: How does host search match input in the search box and quick host switcher? → A: Fuzzy,
  case-insensitive, every typed word must match some field; ranked exact alias > alias
  prefix > other fuzzy, recently connected first among equals; search box filters within the
  current grouping, switcher shows one ranked list.
- Q: What should a screen reader announce when metrics refresh in the background? → A:
  Nothing automatically; users request a spoken status summary on demand with a shortcut.
- Q: Where are app-wide notices shown and how are they dismissed? → A: One notice area at the
  top of the main window, ordered by severity (error/warning/info) then recency; notices
  whose cause persists stay until resolved, others are dismissible and reappear only if the
  cause recurs; each is announced once when it appears and reachable by focus cycling.
- Q: What happens to an open tab when its host is renamed or removed from the config? → A:
  Session keeps running; tab marked "host no longer in config" with reconnect disabled
  (explained); mark clears if the alias reappears; such tabs are not restored and the
  restore offer lists them as skipped.
- Q: What should the screen reader announce when a terminal produces a lot of output
  quickly? → A: At most one announcement per 500 ms (lines in between combined); if > 20
  lines arrive within 1 s, stop reading, announce "N lines of output", and resume after 1 s
  of quiet; skipped lines remain reviewable.
- Q: How are the CPU/memory/disk warning thresholds set? → A: Separate threshold per metric
  (50–100%, default 90%), set globally, with optional per-host overrides of any of them; a
  host is flagged when any metric exceeds its threshold.
- Q: How much log data is kept, and for how long? → A: Up to 5 files of ≤ 2 MB each (10 MB
  total), oldest deleted first; files older than 14 days deleted; debug level reverts to
  normal automatically after 24 hours.
- Q: Which columns does list view show, and can users change them? → A: Default columns
  status, alias, hostname, user, port, tags (+ CPU, memory, disk, load, uptime, last updated
  when metrics are on); users can show/hide (except alias), reorder, and resize columns,
  save named column layouts; header activation sorts by that column.
- Q: What does Rooty remember about past connections, and can users clear it? → A: A full
  connection list (start time, duration, how it ended) kept 90 days, shown in host details,
  with a clear action.
- Q: How can a user ask Rooty to open a specific host at launch? → A: Command line
  (`rooty <alias>…` / `rooty --open <alias>…`) plus a registered `rooty://open/<alias>` link
  handler; links always ask for confirmation before connecting.
- Q: What happens when a Rooty-owned file is corrupt, or was written by a newer version
  after a rollback? → A: Schema version in every file; corrupt files renamed aside and
  replaced by defaults with a warning notice; newer-version files read best-effort but never
  overwritten (changes go to a separate file); older files upgraded automatically after a
  backup.
- Q: Which speed and memory targets are release-gating beyond the existing success
  criteria? → A: Search ≤ 50 ms/keystroke at 1,000 hosts; switcher opens ≤ 150 ms; terminal
  keystroke-to-screen ≤ 16 ms; views scroll ≥ 60 fps; idle ≤ 200 MB (1,000 hosts, 10 tabs);
  ≤ 50 MB per tab at 100,000-line scrollback; idle CPU ≤ 1% hidden with metrics on 50 hosts;
  95th percentile over 20 runs.
- Q: Exactly which terminal color theme formats must Rooty import? → A: Four: iTerm2
  `.itermcolors`, Windows Terminal JSON scheme, Base16 YAML, and Alacritty TOML.
- Q: Should the spec fix the complete list of app-wide notices with severity and
  dismissibility? → A: Yes — closed list; host-key changes aggregated into one notice listing
  all affected hosts; new notice types require a spec change.
- Q: Which SSH settings count as "host key checking off"? → A: `StrictHostKeyChecking
  no`/`off`; `UserKnownHostsFile` pointing only at `/dev/null` or `NUL`; or
  `KnownHostsCommand` set while `UserKnownHostsFile` is `/dev/null`/`NUL`. `accept-new` gets
  a lighter "new keys accepted automatically" label.
- Q: What happens to open terminal sessions after sleep/wake or a network change? → A: Each
  tab is checked; dead connections are marked "disconnected" within 15 s with a Reconnect
  action (Enter in the tab or a button); nothing reconnects automatically; live tabs
  continue.
- Q: Should metric collection change on battery or in OS low-power mode? → A: On battery
  the effective interval doubles ("reduced on battery"); in OS low-power/battery-saver mode
  collection pauses with an info label; a setting turns both off; normal behavior returns
  within one interval.
- Q: What happens to Rooty's data on uninstall, and can users reset it in-app? → A: A
  "Reset Rooty…" action deletes Rooty's own data after confirmation (saved passwords as a
  separate opt-in); uninstall also offers to remove the user's Rooty data where the
  installer can; `~/.ssh` is never touched.
- Q: What happens when an SSH config has more than 1,000 hosts? → A: Up to 5,000 supported;
  above 1,000, time targets may be at most 3× the 1,000-host values; metrics on for at most
  500 hosts at once; above 5,000, everything still loads with a "large config, may be slow"
  info label.
- Q: What happens to per-host data when an alias is renamed or removed? → A: Data stays tied
  to the alias; kept 30 days after the alias disappears and restored if it returns, then
  deleted; saved passwords never auto-deleted but listed as orphaned; a new alias can "Copy
  settings from…" a recently removed alias (never the password).
- Q: With one user logged in in several concurrent OS sessions, does each session get its
  own Rooty? → A: No — one instance per user account across all sessions; a launch from
  another session shows "Rooty is already running in another session of this account" and
  exits.
- Q: How should the per-tab memory limit be defined, given a full 100,000-line scrollback
  needs about 190 MB per tab with the chosen terminal design? → A: Measure ≤ 50 MB per tab
  at the default 10,000-line scrollback (80 columns); keep 100,000 lines as the maximum and
  show the approximate memory cost next to the scrollback setting.
- Q: When a host's SSH config sets no keep-alive checks, should Rooty add short ones so a
  connection that died during sleep is marked disconnected within 15 s, accepting that
  sessions then also end after outages of about 9 s or more? → A: Yes — short checks for
  hosts without their own keep-alive settings; 15 s guaranteed only for those hosts;
  user-set keep-alive values are never overridden and decide timing for their hosts.
- Q: Should Rooty offer a Flatpak package in v1? → A: Yes — an official Flatpak on Flathub,
  with access to the installed OpenSSH client, the real `~/.ssh`, the SSH agent and the
  credential store; it never self-updates (Flathub handles updates).
- Q: Since the AppImage has no install step, when should it register as the `rooty://` link
  handler? → A: Only if the user opts in — the welcome panel offers "Open rooty:// links
  with Rooty" (unchecked), changeable in settings, removed by Reset.
- Q: What counts as a "failed start" of a newly installed update? → A: A crash before the
  main window is shown and settings are loaded, or not reaching that point within 60 s of
  launch; a deliberate user quit does not count; two consecutive failures with no success in
  between trigger rollback.
- Q: When Rooty cannot save one of its own files during use (disk full, permission denied,
  folder removed), what should happen? → A: Keep running with in-memory state, old file
  stays intact, one warning notice naming the file and reason, retry on next change and
  every 5 minutes, notice cleared after a successful save; SSH config tag writes still
  follow FR-013a.
- Q: When connecting to a host with a saved secret but the system keychain is locked or
  unavailable, what should Rooty do? → A: Let the OS ask to unlock once for that connection;
  if cancelled, failed, or unavailable, fall back to Rooty's normal secret prompt; the saved
  entry is never changed or deleted.
- Q: If a dismissed notice's cause still exists when Rooty next starts, should the notice
  come back? → A: Yes — dismissals last until Rooty quits; a cause still present at the next
  start shows its notice again, once.
- Q: What should connection history record for sessions still open when Rooty crashes or the
  computer shuts down? → A: Record each session at start and update its duration at least
  every 5 minutes; at the next start, sessions without a recorded end are marked "ended
  unexpectedly" with the last recorded duration.
- Q: How should time-based rules behave if the computer clock jumps backwards? → A: Short
  timers (metric staleness, probe scheduling, 24 h debug limit) use elapsed running time;
  debug also reverts at start if its saved end time is past or more than 24 h ahead; long
  retention (90-day history, 30-day per-host data, 14-day logs) uses the calendar date and
  may run late but never deletes early.
- Q: If Flathub refuses to let the Rooty Flatpak run the installed `ssh`, what should v1 do?
  → A: Release v1 anyway; publish the same Flatpak in Rooty's own Flatpak repository and
  pursue the Flathub listing after release; never ship a Flatpak with a bundled SSH client.
- Q: When the OS switches between light and dark mode, how quickly must Rooty follow? → A:
  Within 1 second of the OS change.
- Q: How is the "find and start a session among 200 hosts in under 10 s" target checked? →
  A: Scripted keyboard run (open host switcher, type at most 4 characters, press Enter),
  timed until the new tab shows the remote prompt; 95th percentile like the other targets.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See all my SSH hosts at a glance (Priority: P1)

A developer or sysadmin who already maintains an SSH client config file opens Rooty and
immediately sees every host defined in that file, without importing or re-entering anything.
They can switch between a card view (one visual tile per host) and a compact list view, and
search/filter by name to find a host quickly.

**Why this priority**: This is the core value proposition — turning the existing SSH config
into a browsable inventory. Without it, nothing else in Rooty is usable.

**Independent Test**: Point Rooty at an SSH config with a known set of hosts; verify every
concrete host appears with its alias, target address, user, and port, and that toggling
card/list view and searching work.

**Acceptance Scenarios**:

1. **Given** a config file with 12 concrete `Host` entries and one `Host *` defaults block,
   **When** the user opens Rooty, **Then** exactly 12 hosts are shown and the wildcard block
   is not shown as a host, but its defaults are reflected in each host's effective settings.
2. **Given** the host overview is showing cards, **When** the user switches to list view,
   **Then** the same hosts are shown as rows and the choice is remembered on next launch.
3. **Given** 200 hosts are shown, **When** the user types part of an alias or hostname in
   the search box, **Then** only matching hosts remain visible as they type.
4. **Given** the config file is edited outside Rooty while it is open, **When** the file is
   saved, **Then** the host overview updates to reflect the change without a restart.
5. **Given** the config uses `Include` directives, **When** Rooty loads, **Then** hosts from
   included files are shown as well.

---

### User Story 2 - Connect to a host (Priority: P1)

From any host card or list row, the user starts an interactive SSH session to that host using
exactly the settings from their SSH config (user, port, identity file, jump hosts, etc.).

**Why this priority**: Rooty is described as an SSH client; browsing hosts without being able
to connect delivers only half the value.

**Independent Test**: Select a host that requires a jump host and a specific identity file;
start a session and verify a working shell on the target host is reached.

**Acceptance Scenarios**:

1. **Given** a host is shown, **When** the user activates "Connect", **Then** an interactive
   terminal session to that host opens in a new tab of Rooty's built-in terminal.
2. **Given** the host requires a key passphrase or password, **When** connecting, **Then** the
   user is prompted securely and the secret is not stored by Rooty unless the user opts in via
   the OS credential store.
3. **Given** a connection fails (unreachable, auth rejected, host key mismatch), **When** the
   attempt ends, **Then** the user sees a clear reason and no silent retry occurs.
4. **Given** the host key is unknown, **When** connecting for the first time, **Then** the user
   is shown the fingerprint and must explicitly accept it before the session proceeds; once
   accepted, the key is added to the user's known-hosts file and a later `ssh <alias>` from
   any terminal connects without asking again.
5. **Given** sessions to several hosts are open, **When** the user switches tabs, **Then**
   each session keeps running independently and the tab shows which host it belongs to.
6. **Given** a session's connection drops, **When** the disconnect is detected, **Then** the
   tab shows it as disconnected and offers a one-click reconnect.

---

### User Story 3 - Group hosts by tags or by domain (Priority: P2)

The user organizes a large host inventory by grouping it either by tags (e.g., "prod",
"staging", "db") or by domain hierarchy (e.g., `example.com` → `prod.example.com` →
`web1.prod.example.com`), and can collapse/expand groups.

**Why this priority**: Grouping makes Rooty useful beyond a handful of hosts, but the flat
overview (Story 1) already delivers value on its own.

**Independent Test**: With hosts spread across several domains and tags, switch grouping
mode and verify each host lands in the expected group(s).

**Acceptance Scenarios**:

1. **Given** hosts `web1.prod.example.com`, `web2.prod.example.com`, `db.stg.example.com`
   and `ci.other.org`, **When** grouping by domain, **Then** groups appear as `example.com`
   (with sub-groups `prod.example.com` and `stg.example.com`) and `other.org`.
2. **Given** a host whose target is an IP address or a single-label name, **When** grouping
   by domain, **Then** it appears in an "IP addresses" or "No domain" group respectively.
3. **Given** a host has tags "prod" and "web", **When** grouping by tags, **Then** it appears
   under both "prod" and "web"; hosts with no tags appear under "Untagged".
4. **Given** the user assigns or removes a tag on a host, **When** the change is saved,
   **Then** grouping updates immediately and the tag is written as a tag comment in the
   host's block in the SSH config file, so it persists and travels with the config.
6. **Given** the user has written tag comments by hand in the SSH config, **When** Rooty
   loads, **Then** those tags are shown exactly as if they had been added in Rooty.
7. **Given** Rooty writes a tag change, **When** the user compares the file before and after,
   **Then** only the tag comment lines of that host changed; all other content, comments,
   ordering, and formatting are preserved byte-for-byte, and a backup of the previous
   version exists.
5. **Given** grouping is active in card or list view, **When** the user collapses a group,
   **Then** its hosts are hidden and the collapsed state is remembered.

---

### User Story 4 - Glance at live server metrics (Priority: P2)

For hosts where metrics are enabled, each card/row shows a brief health summary (CPU usage,
memory usage, disk usage of the root filesystem, load average, uptime) refreshed on a
user-configurable interval, so the user can spot trouble without logging in.

**Why this priority**: A strong differentiator, but it depends on Stories 1–2 and is not
needed to use Rooty as a host launcher.

**Independent Test**: Enable metrics for one reachable Linux host with a 30-second interval;
verify values appear, refresh roughly every 30 seconds, and match values from running the
equivalent commands manually on the host.

**Acceptance Scenarios**:

1. **Given** metrics are enabled for a host with a 30 s interval, **When** 30 s pass,
   **Then** the displayed values refresh and show the time of last update.
2. **Given** a host becomes unreachable, **When** the next refresh fails, **Then** the card
   shows an "unreachable" state with the last known values marked as stale, and other hosts
   are unaffected.
3. **Given** a host requires interactive authentication (password, MFA), **When** metrics
   would be collected, **Then** Rooty does not prompt repeatedly in the background; the card
   shows "authentication required" until the user resolves it.
4. **Given** the user changes the global interval or overrides it for one host or group,
   **When** saved, **Then** the new interval takes effect from the next refresh.
5. **Given** a host's operating system does not support the metric collection, **When**
   collection runs, **Then** the card shows "metrics unavailable" rather than wrong values.
6. **Given** metrics are enabled for many hosts, **When** the user pauses metrics globally,
   **Then** all background collection stops until resumed.

---

### User Story 5 - Same experience on Windows, macOS and Linux (Priority: P3)

The user can install and run Rooty on any of the three desktop platforms and it finds their
SSH config in the platform's standard location, with consistent features.

**Why this priority**: A cross-cutting quality requirement; each story above is verified on
every platform rather than delivered as a separate slice.

**Independent Test**: Run the Story 1–4 acceptance tests on one machine of each platform.

**Acceptance Scenarios**:

1. **Given** Windows, **When** Rooty starts, **Then** it reads `%USERPROFILE%\.ssh\config`.
2. **Given** macOS or Linux, **When** Rooty starts, **Then** it reads `~/.ssh/config`.
3. **Given** the user prefers a different config file, **When** they set a custom path in
   settings, **Then** Rooty uses that file instead.

---

### Edge Cases

- Config file does not exist or is empty → an empty state explains where Rooty looked and how
  to add hosts or choose another file.
- Config file has syntax errors or unknown directives → valid hosts are still shown; problem
  lines are reported with file and line number; Rooty never crashes on bad input.
- `Host` lines with multiple aliases (`Host web web.prod`) → shown as one host with aliases.
- Wildcard/negated patterns (`Host *.prod !bastion.prod`) → treated as defaults, not as hosts.
- `Match` blocks → effective settings follow standard SSH evaluation where determinable;
  conditions that can only be evaluated at connect time are noted on the host.
- `Include` cycles or missing include files → reported, not followed infinitely.
- A user's `Include` pattern that could match Rooty's backup folder (e.g., `Include ~/.ssh/*`)
  → backups are in a hidden folder that standard glob patterns do not match, and Rooty
  ignores the folder when resolving includes.
- Config file (or an included file) is a symbolic link into a dotfiles repository → tag
  writes go to the real file; the link is preserved (FR-007b).
- Tag rename across several files where one becomes read-only mid-operation → changed files
  restored from backups unless edited externally in between; those are listed for manual
  review (FR-013b).
- Duplicate aliases across files → first definition wins (standard SSH behavior), duplicate
  flagged.
- Very large inventories (1,000+ hosts) → views stay responsive; metrics collection is
  throttled so it never runs more than a bounded number of concurrent collections.
- Tag edit on a host defined in a read-only or externally changed file → not written; user is
  told why (FR-013a).
- Tag comment with odd spacing, duplicate tags, or mixed case → normalized when read
  (trimmed, de-duplicated, case-insensitive matching).
- Many open terminal tabs (20+) → app stays responsive.
- Tray mode enabled on a Linux desktop without tray support → setting is unavailable there
  and closing the window quits, with an explanation in settings.
- New version fails to start twice after an update → previous version restored, release
  skipped, user informed (FR-028a).
- Update-signing key stolen → a backup-key-signed manifest revokes it; later updates signed
  only with the stolen key are rejected (FR-028c).
- Update downloaded while sessions are open → installed on next restart; sessions are never
  closed by an update.
- Metrics interval set too low → a minimum interval (10 s) is enforced.
- More metric hosts than fit in the interval → effective interval stretched with a notice
  (FR-023a).
- Host of an open tab renamed or removed from the config → session continues; tab marked
  "host no longer in config", reconnect disabled (FR-017h).
- `rooty://open/<alias>` link for an alias not in the config, or with extra parameters →
  rejected with a notice, no connection (FR-033a).
- Rooty crashes or the computer shuts down with sessions open → at next start those history
  entries are marked "ended unexpectedly" with their last recorded duration (FR-017i).
- Credential store locked when a saved secret is needed → one OS unlock request; if it is
  cancelled or fails, Rooty asks for the secret as if none were saved; the saved entry is
  kept (FR-017f).
- Disk full or Rooty's folder not writable while saving settings, tab layout, history, or
  keymap → Rooty keeps running, the old file stays intact, one warning notice, automatic
  retry; notice clears once a save succeeds (FR-035).
- Rooty's settings or keymap file is corrupt → kept aside as `.corrupt-<timestamp>`,
  defaults used, warning notice (FR-035).
- Laptop wakes from sleep with open tabs → dead connections marked "disconnected" within
  15 s with a Reconnect action; no automatic reconnect (FR-017j). Hosts with their own
  keep-alive settings follow those settings instead.
- Brief network outage (about 9 s or more) on a host without its own keep-alive settings →
  the session ends and the tab shows "disconnected" with Reconnect (FR-017j trade-off).
- Config with 6,000 hosts → loads completely with a "Large config" label; enabling metrics
  beyond 500 hosts is refused with an explanation (FR-018a, FR-037).
- Rooty launched while already running → the running window comes forward; the second
  launch exits without probing or writing files (FR-033).
- Host whose config turns off host-key checking → connects like `ssh` does, with a
  persistent "host key checking off" marker (FR-016c).
- Host key changed on a server with metrics enabled → "host key changed" warning, probes
  paused, no automatic retry (FR-016b).
- Jump-host chains where the jump host is down → metrics/connection report which hop failed.
- System sleep / network change → metrics pause and resume cleanly without a burst of
  errors.
- Flathub declines the Flatpak's access to the installed SSH client → v1 ships with the
  Flatpak in Rooty's own repository; AppImage, deb and rpm unaffected; no bundled SSH client
  (FR-026).
- Computer clock moves backwards → metric staleness, probe timing, and the 24-hour debug
  limit are unaffected (elapsed time); 90-day history, 30-day per-host data, and 14-day log
  cleanup use the calendar date and may run late, but never delete anything early
  (FR-017i, FR-022, FR-029, FR-038).

## Requirements *(mandatory)*

### Functional Requirements

**Host discovery**

- **FR-001**: System MUST read the user's SSH client config from the platform-standard
  location by default, and MUST allow the user to choose a different file.
- **FR-002**: System MUST follow `Include` directives (with glob patterns) and detect cycles.
- **FR-003**: System MUST show every concrete host alias as a host, and MUST NOT show
  wildcard/negated patterns as hosts.
- **FR-004**: System MUST display for each host its alias, effective target hostname, user,
  port, and whether it uses a jump host, applying defaults from matching wildcard blocks.
- **FR-005**: System MUST detect changes to the config file(s) and refresh the host overview
  within 5 seconds without restart.
- **FR-006**: System MUST tolerate malformed config content, show all valid hosts, and report
  problems with file name and line number.
- **FR-007**: System MUST NOT modify the SSH config file for any purpose other than tag
  changes (see FR-013). The only other user SSH files written are the known-hosts file
  (append accepted keys only, see FR-016a) and backups (FR-007a). Before each config write
  it MUST create a backup of the file; the write MUST be atomic (the file is never left
  half-written) and MUST preserve all other content, comments, ordering, and formatting.
- **FR-007a**: Backups MUST be stored in the folder `.rooty-backups` inside the user's SSH
  directory (`~/.ssh/.rooty-backups/`, `%USERPROFILE%\.ssh\.rooty-backups\` on Windows),
  never next to the edited file. Each backup name MUST identify the original file and the
  backup time. The newest 10 backups per config file MUST be kept and older ones deleted.
  The folder MUST be accessible only by the user (equivalent of mode 0700), and each backup
  MUST keep the original file's permissions. Rooty MUST NOT read files in this folder as SSH
  config, and the folder's location MUST be shown in settings.
- **FR-007b**: If a config file to be written is a symbolic link (or a chain of links),
  System MUST resolve it to the real target file and apply the backup and atomic-write rules
  of FR-007/FR-007a to that target, leaving every link unchanged. Conflict and read-only
  checks (FR-013a) MUST apply to the real target.

**Viewing and navigation**

- **FR-008**: Users MUST be able to switch between card view and list view; the choice MUST
  persist across restarts.
- **FR-008a**: List view MUST show by default these columns: status, alias, hostname, user,
  port, tags, and — when metrics are on for any visible host — CPU, memory, disk, load,
  uptime, and last updated. Users MUST be able to show, hide (except alias), reorder, and
  resize columns, and to save the current arrangement as a named column layout and switch
  between saved layouts; the active arrangement MUST persist across restarts. Activating a
  column header by mouse or keyboard MUST sort by that column (activating again reverses
  the order). The list MUST be exposed to screen readers as a table with column headers.
- **FR-009**: Users MUST be able to search hosts by alias, hostname, user, or tag with
  results updating as they type. Matching MUST be case-insensitive and fuzzy: the query is
  split on spaces, and every word MUST match at least one of those fields with its
  characters in order (not necessarily adjacent, e.g., "prd" matches `web-prod-01`).
  Results MUST be ranked: exact alias match, then alias prefix match, then other matches by
  closeness; among equal ranks, hosts connected to most recently come first. The search box
  filters hosts within the current grouping (empty groups hidden); the quick host switcher
  (FR-010a) shows a single ranked list using the same matching.
- **FR-010**: Users MUST be able to sort hosts by alias, hostname, or (when metrics are on)
  health status; in list view, also by any visible column (FR-008a). Health order, most urgent first: host key changed; unreachable; over
  threshold (highest usage % first); authentication required and host key not trusted;
  stale; OK (highest usage % first); metrics unavailable; metrics off. "Usage %" is the
  highest of CPU, memory, and disk. Ties are broken by alias, alphabetically.
- **FR-010a**: Every action MUST be operable by keyboard alone, with visible focus and
  documented shortcuts, including a quick host switcher that opens with one shortcut and
  connects to a host by typing part of its name. On Windows and Linux, every Rooty modifier
  shortcut MUST use Ctrl+Shift (optionally plus Alt), everywhere in the app, so that plain
  Ctrl+key combinations are never captured by Rooty and always reach the terminal; Ctrl+Tab /
  Ctrl+Shift+Tab for tab switching is the only exception. On macOS, shortcuts use Cmd and MUST
  NOT override standard system shortcuts (e.g., Cmd+M, Cmd+H). A focus-cycling shortcut
  (Ctrl+Shift+E; Cmd+Shift+E on macOS) MUST move focus through the main areas in order —
  notice area (when not empty, FR-034) → host overview → tab bar → active terminal — and a
  direct shortcut (Ctrl+Shift+1; Cmd+1) MUST focus the host overview. Both MUST work while a
  terminal has focus, so keyboard focus can never be trapped inside a terminal.
- **FR-010b**: All controls and host states (including metric states) MUST be exposed to the
  platform's screen reader and read when they receive focus. Background metric refreshes and
  host state changes MUST NOT trigger automatic announcements (app-wide notices, FR-034, are
  the only exception); instead, a status-summary shortcut (Ctrl+Shift+H; Cmd+Shift+H on macOS)
  MUST announce on demand the number of hosts in each state (e.g., "40 OK, 2 over threshold, 1
  unreachable, 1 host key changed") and name the hosts not OK (up to 10, then "and N more").
  The same summary MUST be shown as text in a status area that can be focused; the UI MUST
  honor the OS high-contrast and text-size settings and MUST NOT convey status by color alone.
  Contrast requirement (applies to all modes, accent colors, and built-in terminal themes):
  normal text at least 4.5:1 against its background, large text (≥ 18 pt, or ≥ 14 pt bold) at
  least 3:1, and non-text UI elements (focus rings, borders of controls, status indicators,
  metric bars) at least 3:1. All screens MUST remain usable at 200% OS text scaling with no
  clipped or overlapping text and no loss of function.
- **FR-010c**: All user-facing text MUST be externalized so it can be translated without
  code changes; v1 ships in English only. Dates, times, and numbers MUST be formatted
  according to the OS locale.
- **FR-010d**: For terminal tabs, the screen reader MUST announce the tab's host and
  connection state; MUST announce newly arrived output lines while the terminal has focus
  (with a setting to turn this off), at most one announcement per 500 ms with lines that
  arrive in between combined into it; when more than 20 lines arrive within 1 second it MUST
  stop reading output, announce "N lines of output" instead, and resume normal reading once
  no output has arrived for 1 second (skipped lines remain available to line review); and MUST let the user review the visible screen and
  scrollback line by line with keyboard commands. Cursor tracking and reading the character
  or word under the cursor are out of scope for v1.
- **FR-010e**: The whole application UI MUST provide light and dark modes. By default it
  MUST follow the OS appearance and switch within 1 second of the OS setting changing; a
  setting MUST allow forcing light or dark. Users MUST be able to choose an accent color
  from a predefined palette (default: the OS accent color where available); every palette
  color MUST meet the contrast requirement of FR-010b in both modes. When the OS
  high-contrast mode is on, it MUST take precedence over mode and accent choices. Status
  colors (OK, warning, error, key changed) MUST NOT be changed by the accent color.
- **FR-010f**: Users MUST be able to reassign the shortcut of any action from a Keyboard
  Shortcuts settings page. Assignments MUST be rejected with an explanation if they use a
  plain Ctrl+key (no Shift) on Windows/Linux or override a standard macOS system shortcut
  (FR-010a); duplicates MUST trigger a warning naming the other action. Each action and the
  whole keymap MUST be resettable to defaults. Users MUST be able to export their keymap to a
  file and import one; on import, entries that break these rules or name unknown actions
  MUST be skipped and listed, and the rest applied. Rooty MUST ship presets resembling the
  shortcuts of common terminals (at least Windows Terminal, GNOME Terminal, and iTerm2),
  adapted to these rules. The focus-cycling and host-overview shortcuts MUST always have a
  binding (they cannot be left unassigned).

**Grouping**

- **FR-011**: Users MUST be able to group hosts by: none, tags, or domain hierarchy.
- **FR-012**: Domain grouping MUST derive the registrable domain (e.g., `example.com`,
  `example.co.uk`) from the effective hostname and nest sub-domains beneath it; IP addresses
  and single-label names MUST be placed in dedicated groups. When the hostname's ending is
  not on the public suffix list (e.g., `.internal`, `.lan`, `.corp`, `.local`,
  `.home.arpa`), its last label MUST be treated as the suffix: names with three or more
  labels group under their last two labels (`web1.corp.internal` → `corp.internal`, with
  deeper sub-domains nested beneath), and two-label names group under their last label
  (`db.lan` and `nas.lan` → `lan`).
- **FR-013**: Users MUST be able to add, rename, and remove tags on hosts; a host MAY have
  multiple tags and appears in every matching tag group. Tags MUST be stored as a tag comment
  line (e.g., `#rooty:tags prod, web`) inside the host's block in the SSH config file — in
  whichever file (main or included) defines that host — so that standard SSH tools ignore
  them and they travel with the config. Hand-written tag comments MUST be recognized.
- **FR-013a**: If the file defining a host is read-only or changed on disk since it was last
  read, System MUST NOT overwrite it; it MUST reload and inform the user that the tag change
  was not saved.
- **FR-013b**: Renaming or deleting a tag (as opposed to removing it from one host) MUST
  apply to every host that has it, across all config files. Before writing, System MUST
  check every affected file (writable, unchanged since last read per FR-013a); if any check
  fails, nothing is changed and the user is told which file(s) blocked it. If a write still
  fails partway, System MUST restore from its backup (FR-007a) every file already changed in
  that operation whose current content still exactly matches what Rooty wrote, and report
  the failure. A file changed by anything else since Rooty wrote it MUST NOT be restored;
  System MUST list such files with their backup locations so the user can review them. A
  tag can therefore stay half-renamed only in files the user or another tool changed. Persisted
  state keyed by the tag (collapsed groups, metrics overrides) MUST follow the rename.
- **FR-013c**: When a host's defining `Host` line also contains wildcard or negated patterns
  (e.g., `Host web1 web2 *.prod`), its tag line MUST still be written in that block. Tags
  there MUST apply only to the concrete names on that line (shown as one host with aliases
  per FR-003), never to hosts matched by the wildcard patterns, even if those hosts are
  defined elsewhere. Before the first tag write to such a block, System MUST tell the user
  which names the tag will apply to and that wildcard matches are not affected.
- **FR-014**: Group collapsed/expanded state MUST persist across restarts.

**Connecting**

- **FR-015**: Users MUST be able to open an interactive SSH session to any host from its card
  or row, honoring all settings from the SSH config (identity files, agent, jump hosts,
  proxy commands, ports, ciphers, etc.).
- **FR-015a**: Rooty MUST use the OpenSSH client installed on the computer (version 8.4 or
  newer) for all connections and metric collection, found on the system path or at a path
  set by the user. If none is found or the version is older than 8.4, Rooty MUST still
  start and show hosts, MUST show a persistent banner naming the problem with install
  steps for the current OS and a link to the custom-path setting, MUST disable connect and
  metrics actions with an explanation, and MUST re-check automatically (at start, when the
  setting changes, and when the window regains focus) and re-enable them once a suitable
  client is found.
- **FR-016**: System MUST verify host keys against the known-hosts file(s) in effect for the
  host (per the SSH config, default `~/.ssh/known_hosts`) and require explicit user
  confirmation for unknown keys; changed keys MUST block the connection with a warning.
  These rules apply unless the host's own SSH config relaxes them (FR-016c).
- **FR-016a**: When the user accepts an unknown host key, System MUST append it to the
  user's known-hosts file in effect for that host, in standard format (honoring the config's
  hashing preference), so standard SSH tools trust it too. System MUST NOT remove or rewrite
  existing known-hosts entries. Background metric collection MUST NOT accept unknown keys (except as the host's
  own config allows, FR-016c);
  such hosts show "host key not trusted" until the user connects and accepts.
- **FR-016b**: When a host's key differs from the one recorded in the known-hosts file,
  System MUST show a distinct "host key changed" warning on the host's card/row, in the tray
  health indicator, and in any session attempt — visually and textually more prominent than
  other states and not conveyed by color alone. Probes for that host MUST pause (no retries)
  until the user resolves it. Because Rooty never removes known-hosts entries (FR-016a), the
  warning MUST explain the risk, show the old and new fingerprints when available, give the
  exact command to remove the old key, and offer a "check again" action; probes resume
  automatically when the known-hosts file changes or the user chooses "check again".
- **FR-016c**: When a host's effective SSH config disables or relaxes host-key checking,
  System MUST honor it for both sessions and metric collection, exactly as `ssh` would
  (FR-015) — no confirmation, warning, or pause beyond what `ssh` itself does. The host's
  card, list row, host details, and terminal tabs MUST show a persistent marker (text, not
  color alone), decided from the effective settings exactly as follows:
  - "host key checking off" — `StrictHostKeyChecking no` or `off`; or `UserKnownHostsFile`
    whose only entries are `/dev/null` or `NUL`; or `KnownHostsCommand` set while
    `UserKnownHostsFile` is `/dev/null` or `NUL`. Host details MUST explain the risk.
  - "new keys accepted automatically" — `StrictHostKeyChecking accept-new`. Unknown keys
    are accepted without asking, but changed keys still follow FR-016b.
  No other setting produces a marker.
- **FR-017**: System MUST NOT persist passwords or passphrases unless the user opts in, and
  then only in the operating system's secure credential store; saved secrets are used only
  for user-initiated sessions (see FR-023).
- **FR-017a**: Sessions MUST open in a built-in, tabbed terminal inside Rooty. The terminal
  MUST support full-screen terminal programs (e.g., editors, `top`), colors, resizing,
  copy/paste, and scrollback.
- **FR-017b**: Users MUST be able to run multiple concurrent sessions (including several to
  the same host), switch, close, and reconnect tabs; closing Rooty with open sessions MUST
  ask for confirmation.
- **FR-017c**: A setting MUST control what closing the main window does. Default: Rooty quits
  (after the open-sessions confirmation) and nothing keeps running. When "keep running in
  the system tray/menu bar" is enabled: closing the window leaves Rooty running with sessions
  and metrics active; the tray icon MUST show an overall health indicator (all OK / some
  hosts over threshold / some unreachable), offer reopening the window and quitting, and
  quitting from the tray follows the same open-sessions confirmation.
- **FR-017d**: System MUST remember the set and order of open terminal tabs (host only — no
  terminal content) when Rooty exits or crashes. On next start it MUST offer to reopen them;
  if accepted, each tab reconnects as a new session; hosts that no longer exist in the
  config are listed in the restore offer as skipped and are not reopened. Remote shell state and scrollback are not preserved.

**Metrics**

- **FR-017e**: The terminal MUST treat control sequences from the remote host as untrusted:
  - Clipboard write requests (OSC 52) MUST NOT change the local clipboard silently. The first
    request from a host MUST ask the user: "Allow once", "Deny", or "Always allow for this
    host". The per-host choice MUST persist and be changeable in settings.
  - Clipboard read requests MUST always be refused.
  - Window/tab title changes and hyperlinks MAY be applied; opening a hyperlink MUST require
    an explicit user action (e.g., Mod+click) and MUST show the full target URL first.
  - Sequences that report local state back into the session (e.g., window-title or color
    queries) and sequences that trigger local actions (desktop notifications, file
    transfer, launching applications) MUST be ignored by default. Ordinary terminal
    capability and cursor-position reports needed by programs such as vim and tmux remain
    allowed.
  - Pasting text that contains a line break or control characters MUST show a warning with
    a preview first, unless the remote program has enabled bracketed paste. The warning
    MUST offer "Paste", "Cancel", and "Don't ask again for this host"; the per-host choice
    MUST persist and be changeable in settings.
- **FR-017f**: When a password or key passphrase entered during an interactive login leads
  to a successful connection, System MUST offer to save it ("Save in system keychain?",
  default No). Settings MUST include a "Saved credentials" page listing each saved entry by
  host and type (password, or passphrase plus key file name) — never showing the secret —
  with "Remove" per entry and "Remove all". A host's details MUST show whether a secret is
  saved for it, with a "Remove" action. If the OS credential store is unavailable or locked,
  the save offer MUST NOT appear and the settings page MUST explain why; connecting still
  works by typing the secret. When a saved secret is needed but the credential store is
  locked, System MUST let the OS ask to unlock it at most once for that connection attempt;
  if unlocking is cancelled or fails, or the store is unavailable, System MUST fall back to
  its normal secret prompt for that session and MUST NOT change or delete the saved entry.
- **FR-017g**: Users MUST be able to set the terminal font family and size, cursor style
  (block, bar, underline; blinking or not), scrollback length (1,000–100,000 lines, default
  10,000; the setting MUST show the approximate memory each tab may use at the chosen
  length), and color theme. Rooty MUST ship 4–6 built-in themes, each with a light and a
  dark variant that follows the OS appearance. Users MUST be able to import custom color
  themes in exactly these formats: iTerm2 `.itermcolors`, Windows Terminal JSON color scheme,
  Base16 YAML, and Alacritty TOML (colors section only); invalid theme files MUST be rejected
  with a reason.
  Users MUST be able to define named appearance profiles (font, size, theme, cursor) and
  assign one to individual hosts; a host's profile applies to all its tabs, and hosts
  without one use the default profile. Built-in themes MUST meet the contrast requirement
  for text (FR-010b).
- **FR-017h**: When a config reload (FR-005) no longer contains the alias of an open tab's
  host (renamed or removed), the running session MUST continue unaffected. The tab MUST
  show a "host no longer in config" marker (text, not color alone), and its reconnect
  action MUST be disabled with an explanation. If a host with the same alias reappears, the
  marker MUST be removed and reconnect re-enabled. Such tabs are not restored on the next
  start (FR-017d).
- **FR-017i**: System MUST keep a local connection history: for each interactive session,
  the host alias, start time, duration, and how it ended (closed by user, remote
  disconnect, network lost, failed to connect with its failure category, or ended
  unexpectedly). Each session MUST be recorded when it starts; while it runs, its duration
  MUST be updated at least every 5 minutes. A session whose end was not recorded (Rooty
  crashed or the computer shut down) MUST be marked "ended unexpectedly" at the next start,
  with the last recorded duration. Entries older than 90 days MUST be deleted automatically. Host details MUST show that host's history,
  newest first. Users MUST be able to clear the history for one host or entirely from
  settings. The history MUST contain no terminal input/output or credentials, MUST NOT be
  included in logs or crash reports, and drives the "recently connected" ranking in FR-009.
- **FR-017j**: After the computer wakes from sleep or its network connection changes, System
  MUST determine for every open terminal tab whether its connection still works, and MUST
  mark each dead one "disconnected" (text, not color alone) within 15 seconds, with a
  Reconnect action available as a button and by pressing Enter in the tab. System MUST NOT
  reconnect automatically. Tabs whose connection still works continue unchanged. For hosts
  whose SSH config sets no keep-alive interval, Rooty MUST add short keep-alive checks to
  each session so a dead connection is detected within the 15 seconds; as a consequence,
  such sessions also end after a network outage of about 9 seconds or more (documented in
  the help). Keep-alive settings the user set in the SSH config MUST NOT be overridden; for
  those hosts, detection time follows the user's values and the 15-second bound does not
  apply (FR-015).
- **FR-018**: Users MUST be able to enable/disable metrics globally, per group, and per host.
  Metrics MUST be disabled by default.
- **FR-018a**: Metrics MUST be enabled for at most 500 hosts at once. An action that would
  exceed this (globally, per group, or per host) MUST be refused with an explanation naming
  the limit and how many hosts are currently enabled; nothing is partially applied.
- **FR-019**: When enabled, System MUST collect and display exactly this fixed set: CPU
  usage %, memory usage %, root filesystem usage %, load average (1 min), and uptime.
  User-defined metrics are out of scope for v1, but the set of metrics MUST be extensible so
  new metric types can be added later without changing how collection, scheduling, or display
  work for existing ones.
- **FR-019a**: When metrics are on for a host: its card MUST show CPU, memory, and disk
  usage % each as a small bar with its number, load (1 min) and uptime as text, the status
  label (FR-022), and the time since the last update ("updated 40 s ago"); its list row MUST
  show CPU, memory, and disk usage % as numbers plus the status label. All values, the last
  attempt time, and the last error reason MUST be available in the host's details. When
  metrics are off, cards and rows show no metric area.
- **FR-020**: Users MUST be able to set a global refresh interval (default 60 s, minimum
  10 s) and override it per group or per host.
- **FR-021**: Metric collection MUST be read-only on the remote host (no files written, no
  software installed) and MUST use only commands available on a standard installation.
- **FR-022**: System MUST show for each host the last update time and a clear state: OK,
  stale, unreachable, authentication required, host key not trusted, host key changed, or
  metrics unavailable. Values are stale when the last successful collection is older than
  twice the host's effective interval, measured as elapsed running time so that changes to
  the computer's clock do not affect it.
- **FR-023**: System MUST limit concurrent metric collections and MUST NOT trigger
  interactive authentication prompts during background collection. Background collection
  MUST authenticate only with keys or the SSH agent; it MUST NOT use passwords or
  passphrases saved in the OS credential store, which are reserved for interactive sessions.
- **FR-023a**: System MUST spread probes evenly across each interval (no bursts) and MUST
  NOT start a probe for a host while its previous probe is still running. When the enabled
  hosts cannot all be collected within their configured interval under the concurrency
  limit, System MUST automatically lengthen the effective interval to what is achievable,
  MUST show a non-blocking notice stating the configured and actual intervals, and MUST
  return to the configured interval once load allows. Staleness (FR-022) MUST be judged
  against the effective interval, so hosts are not marked stale only because of this
  stretching.
- **FR-024**: Users MUST be able to pause and resume all metric collection with one action.
- **FR-024a**: Unless the user turns power saving off in settings (default on): while the
  computer runs on battery, the effective metrics interval MUST be doubled (applied on top
  of any stretching from FR-023a, and used for the staleness rule) and the metrics display
  MUST show "reduced on battery"; while the OS low-power or battery-saver mode is on,
  collection MUST pause and the metrics display MUST show "paused: low-power mode" (a label,
  not a notice). Normal collection MUST resume within one configured interval after the
  computer is plugged in or leaves low-power mode. Desktops without a battery are
  unaffected.
- **FR-025**: System MUST visually highlight hosts whose CPU, memory, or disk usage exceeds
  its threshold. Each of the three metrics MUST have its own threshold (50–100%, default
  90%) set globally, and users MUST be able to override any of them per host from host
  details. A host is highlighted when any metric is above its effective threshold, and the
  highlight MUST name which metric(s) triggered it.

**Platform and settings**

- **FR-026**: System MUST run with the same feature set on: Windows 10 (version 1809 or
  later) and Windows 11 on x86_64; macOS 13 or later on Apple Silicon and Intel; Linux on
  x86_64 under both X11 and Wayland, on distributions released in 2022 or later. Each of
  these platform/processor combinations MUST have its own installable package and update
  artifact. On Linux, Rooty MUST be offered as an AppImage, deb, rpm, and an official
  Flatpak published on Flathub. The Flatpak MUST behave like the other packages: it uses the
  OpenSSH client installed on the computer (FR-015a), the user's real `~/.ssh` directory
  (config, includes, known-hosts, backups), the SSH agent, and the OS credential store, and
  it registers the `rooty://` link handler (FR-033a). If Flathub declines to list a Flatpak
  with the access this requires, v1 MUST still be released: the same Flatpak is published in
  Rooty's own Flatpak repository and the Flathub listing follows later; a Flatpak with its
  own bundled SSH client MUST NOT be shipped. ARM64 Windows and ARM64 Linux are out of scope
  for v1.
- **FR-027**: All Rooty preferences (view, grouping, intervals, thresholds) MUST persist in a
  per-user settings location and survive upgrades.
- **FR-028**: System MUST check for, download, and install new versions automatically in the
  background. Updates MUST be verified as authentic (signed by the Rooty publisher) before
  installing; an unverified update MUST be discarded. Installing MUST NOT interrupt open
  terminal sessions: the new version takes effect on the next restart, and the user is told
  an update is ready. Update failures or no network MUST NOT affect normal use. The update
  check MUST NOT send any data beyond what is needed to identify the current version and
  platform.
- **FR-028a**: After installing an update, System MUST keep the previous version until the
  new version has started successfully (main window shown and settings loaded). A start
  fails when the app crashes before that point or does not reach it within 60 seconds of
  launch; a deliberate quit by the user during start-up is not a failure. If the new
  version fails to start twice in a row (no successful start in between), System MUST
  automatically restore the previous version, mark that release as skipped (not offered again until a newer release exists),
  record the failure in the log, and tell the user on the next successful start. Settings
  written by the new version MUST remain readable by the restored version (FR-027).
- **FR-028b**: Automatic updates MUST be on by default and MUST be switchable off in
  settings. An administrator policy (a system-wide configuration file on macOS/Linux, a
  machine-wide registry value on Windows) MUST be able to turn updates off and lock the
  setting; settings then show it as "managed by your administrator". Copies installed via a
  Linux package manager (deb/rpm repositories) or from Flathub MUST NOT update themselves and
  MUST say that updates come from the package manager or Flathub. With updates off, no update check is
  made.
- **FR-028c**: Each Rooty release MUST contain two update-verification public keys: a
  current signing key and an offline backup key. An update manifest signed by the backup key
  MAY declare a new current key and revoke the old one; Rooty MUST store this change and
  from then on MUST reject any manifest or package signed only by a revoked key. Key
  changes MUST be logged. Every new release MUST ship with the then-valid current and
  backup keys.
- **FR-028d**: Every key-rotation message MUST carry a sequence number. Rooty MUST store the
  highest sequence number it has accepted and MUST reject any rotation whose number is not
  strictly higher, so old rotation messages cannot be replayed. If the backup key is lost or
  compromised, recovery is a manual reinstall of a release containing new keys; to announce
  it, the update channel MAY publish a "reinstall required" notice signed by the current key,
  which Rooty MUST show with the official download location and MUST NOT act on in any other
  way (no automatic download or install).
- **FR-029**: System MUST keep a local, size-limited rotating log of errors and key events
  (session connect/disconnect/failure, metric collection failures, config parse problems,
  config/known-hosts writes, updates), with a user-selectable debug level. Users MUST be able
  to open the log location from the app. The log MUST rotate at 2 MB per file and keep at
  most 5 files (10 MB total), deleting the oldest first; files older than 14 days MUST be
  deleted. Debug level MUST revert to normal automatically 24 hours after it was enabled
  (including across restarts), and the settings MUST show when it will revert. The 24 hours
  MUST be counted so that clock changes cannot extend it: at each start, debug level MUST
  revert if the saved end time is in the past or more than 24 hours in the future.
- **FR-030**: Logs and crash reports MUST NEVER contain passwords, passphrases, private key
  material, credential-store contents, terminal input/output, or connection history (FR-017i);
  hostnames and usernames MUST be omitted from crash reports.
- **FR-031**: System MUST offer opt-in anonymous crash reporting, off by default; the user is
  asked once (in the welcome panel, FR-032) and can change it in settings. When off, nothing
  is sent. When on, only crash data (app version, OS, stack trace, redacted per FR-030) is
  sent.
- **FR-032**: On first launch, System MUST show the host overview immediately (no blocking
  setup steps) together with a single dismissible welcome panel containing: the config file
  path that was found, or empty-state guidance if none was found; the crash-reporting choice
  (FR-031) with "off" preselected; for the AppImage only, the `rooty://` link-handler choice
  (FR-033a) unchecked; and three tips — the host switcher, focus cycling
  (FR-010a), and the close-to-tray option (FR-017c). The panel MUST be fully usable by
  keyboard and screen reader, MUST be shown only once, and MUST be reopenable from the Help
  menu. Dismissing it without choosing leaves crash reporting off.
- **FR-033**: At most one Rooty instance MUST run per user account, across all of that
  account's concurrent OS sessions (fast user switching, remote desktop, multiple graphical
  sessions). A second launch MUST NOT start probes or read/write settings, tab layout, or SSH
  config files; instead it MUST bring the running instance's window to the front (restoring it
  from the tray if hidden, FR-017c), pass on any host requested at launch so the running
  instance opens it as a new tab, and then exit. If the running instance does not respond
  within 5 seconds, the second launch MUST show an error explaining that Rooty appears to be
  running but not responding, and exit without touching any files. If the running instance is
  in a different OS session of the same account, the second launch MUST NOT bring that window
  forward or forward requested hosts; instead it MUST show, in its own session, "Rooty is
  already running in another session of this account" and exit without touching any files.
- **FR-033a**: Users MUST be able to request hosts at launch by command line
  (`rooty <alias> [<alias>…]` or `rooty --open <alias> [<alias>…]`) and by a
  `rooty://open/<alias>` link, for which Rooty MUST register as handler on every platform at
  install (distribution packages and Flatpak included). The AppImage, which has no install
  step, MUST instead offer "Open rooty:// links with Rooty" (unchecked by default) in the
  welcome panel (FR-032) and in settings; it registers only when the user checks it, and
  Reset (FR-036) removes the registration. Only aliases of concrete hosts in the current
  config are accepted; unknown aliases MUST produce a notice (FR-034) and no connection. A
  link MUST accept nothing but the alias (any other path, query, or parameter is rejected
  with a notice), MUST be treated as untrusted input, and MUST always show a confirmation
  naming the alias and its hostname before connecting; the confirmation MUST NOT offer
  "don't ask again". Command-line requests connect without confirmation. Requests reaching
  an already running instance follow FR-033.
- **FR-034**: All app-wide notices MUST appear in a single notice area at the top of the
  main window, ordered by severity (error, then warning, then info) and then newest first.
  The set of notices is closed; adding a type requires a spec change:

  | Notice | Severity | Dismissible | Source |
  |--------|----------|-------------|--------|
  | OpenSSH missing or too old | error | no — until resolved | FR-015a |
  | Host key changed (one notice listing all affected hosts) | error | no — until no host is affected | FR-016b |
  | Reinstall required | error | no — until a release with new keys is installed | FR-028d |
  | Metrics interval slowed down | warning | yes | FR-023a |
  | File reset because it was corrupt | warning | yes | FR-035 |
  | Files need review after a failed tag rename | warning | yes | FR-013b |
  | Could not save a Rooty file | warning | yes — cleared automatically once a save succeeds | FR-035 |
  | Update rolled back | warning | yes | FR-028a |
  | Update ready | info | yes | FR-028 |
  | Unknown alias or rejected link at launch | info | yes | FR-033a |

  Each notice MUST show its severity as text and icon (not color alone) and offer its
  relevant action (e.g., "Show details", "Restart now"). Dismissible notices reappear only
  if their cause occurs again; a dismissal lasts until Rooty quits, so a cause that still
  exists at the next start shows its notice again (once). Each notice MUST be announced once by the screen reader when
  it first appears, and again only when its content changes (e.g., another host added to the
  host-key notice); this is the only automatic announcement outside terminals (FR-010b). The
  notice area MUST be part of the focus cycle (FR-010a) whenever it is not empty.
- **FR-035**: Every file Rooty owns (settings, keymap, imported themes, connection history,
  tab layout, updater state) MUST record a schema version. On startup:
  - an unreadable or invalid file MUST be renamed to `<name>.corrupt-<timestamp>` and
    replaced by defaults, with a warning notice (FR-034) naming the file and the kept copy;
    Rooty MUST still start;
  - a file written by a newer schema version MUST be read for the parts this version
    understands and MUST NOT be overwritten; this version's changes MUST be saved to a
    separate version-specific file used only by this version, and the newer file is used
    again once the newer version returns;
  - a file from an older schema version MUST be upgraded automatically after a copy is kept
    as `<name>.pre-v<old>`.
  Writes to these files MUST be atomic (complete new file or unchanged old file). If a save
  fails during use (e.g., disk full, permission denied, folder removed), Rooty MUST keep
  running with its in-memory state, leave the previous file intact, show one "Could not save
  a Rooty file" warning notice (FR-034) naming the file and the reason, retry on the next
  change and every 5 minutes, and clear the notice once a save succeeds. Tag writes to SSH
  config files are not covered by this rule; they follow FR-013a.
- **FR-036**: Settings MUST offer "Reset Rooty…", which after a confirmation listing exactly
  what will be deleted removes all of Rooty's own data for the current user: settings,
  keymap, imported themes, connection history, tab layout, updater state, logs, and unsent
  crash reports; deleting saved passwords/passphrases from the OS credential store MUST be a
  separate, unchecked-by-default option. Rooty then restarts as on first launch (FR-032).
  Where the platform's uninstall process can act for the current user (at minimum the
  Windows installer), uninstalling MUST offer the same removal, unchecked by default; where
  it cannot (e.g., macOS drag-to-Trash, system package managers), the documentation MUST
  list the data locations and point to Reset. Neither Reset nor uninstall may modify or
  delete anything under `~/.ssh` — including tag comments, known-hosts entries, and Rooty's
  backups in `~/.ssh/.rooty-backups/`.
- **FR-037**: Configs of up to 5,000 concrete hosts are supported. Configs larger than
  5,000 hosts MUST still load completely, and the host overview MUST show the info label
  "Large config — Rooty may be slow" (a label, not a notice); no performance target applies
  above 5,000 hosts.
- **FR-038**: Rooty's per-host data (metrics on/off, threshold overrides, appearance
  profile, clipboard and paste choices, connection history, saved credentials) MUST be keyed
  by host alias. When an alias disappears from the config, its data MUST be kept for 30
  days and used again if the alias reappears within that time; after 30 days it MUST be
  deleted, except saved credentials, which MUST never be deleted automatically and MUST be
  listed as "orphaned" on the credential management page (FR-017f). Host details of any
  host MUST offer "Copy settings from…" listing aliases removed within the last 30 days;
  copying transfers all per-host data except saved credentials and connection history.
  System MUST NOT move per-host data between aliases automatically.

### Key Entities

- **SSH Config Source**: A config file (and its included files) Rooty reads; has path,
  last-read time, and parse problems.
- **Host**: A connectable entry derived from a concrete `Host` alias; has aliases, effective
  hostname, user, port, jump host chain, identity info, source file/line, tags, metrics
  setting.
- **Tag**: A user-defined label; a host has zero or more tags; a tag groups zero or more hosts.
- **Domain Group**: A derived grouping node (registrable domain or sub-domain) containing
  hosts and child domain groups; not user-editable.
- **Metrics Snapshot**: A point-in-time set of values for one host (CPU, memory, disk, load,
  uptime) with timestamp and collection state.
- **Metrics Setting**: Enabled flag and interval, defined globally and optionally overridden
  per group or host; the most specific setting wins.
- **Session**: An interactive connection to a host, shown as a terminal tab, with start time
  and status (connecting, connected, disconnected).
- **Clipboard Permission**: Per-host choices for remote clipboard writes (ask / always allow /
  deny; default ask) and for paste warnings (warn / don't ask; default warn).
- **Appearance Profile**: Named terminal appearance (font family, size, theme, cursor
  style); one default profile; zero or one profile assigned per host.
- **Theme**: Built-in or imported terminal color scheme with light and dark variants.
- **Connection Record**: One past interactive session — host alias, start time, duration,
  end reason (closed by user / remote disconnect / network lost / failed + category / ended
  unexpectedly);
  retained 90 days.
- **Tab Layout**: The remembered, ordered list of hosts with open tabs at last exit; used only
  to offer reconnecting on restart.

## Success Criteria *(mandatory)*

### Measurable Outcomes

All time-based outcomes below MUST hold on the **reference machine**: a mid-range laptop
about 5 years old — 4 CPU cores, 8 GB RAM, SSD storage, integrated graphics, 1080p display —
running each supported OS (FR-026).

- **SC-001**: A user with an existing SSH config sees all their hosts within 3 seconds of
  first launch, with zero manual import steps.
- **SC-002**: 100% of concrete hosts in a reference test config (including includes,
  wildcard defaults, multi-alias lines, and jump hosts) are shown with correct effective
  settings.
- **SC-003**: A user can locate and start a session to any host among 200 in under 10 seconds
  using search, measured as a scripted keyboard run: open the host switcher, type at most 4
  characters of the alias, press Enter; timed until the new tab shows the remote prompt of the
  reference test server.
- **SC-004**: Switching view mode or grouping mode completes in under 1 second for 1,000 hosts.
- **SC-005**: With metrics enabled for 50 hosts at a 30 s interval, displayed values are never
  older than 2 intervals for reachable hosts, and the app remains responsive.
- **SC-006**: Every connection or metrics failure shows a human-readable reason; no failure is
  silent.
- **SC-007**: All acceptance scenarios pass on every platform/processor combination listed in
  FR-026.
- **SC-008**: In usability testing, 90% of first-time users who already use SSH can connect to
  a host and enable metrics on it without documentation.
- **SC-009**: A user can find and connect to any host, switch tabs, change grouping, and
  enable metrics without using a mouse; every such flow is completable with a screen reader
  on each platform.
- **SC-010**: With 1,000 hosts, search results update within 50 ms of each keystroke and the
  quick host switcher shows results within 150 ms of being opened.
- **SC-011**: In a terminal tab, a typed character appears on screen within 16 ms of the
  keystroke, excluding network round-trip time; card and list views scroll at 60 frames per
  second or more with 1,000 hosts.
- **SC-012**: With 1,000 hosts and 10 open tabs, Rooty uses at most 200 MB of memory when
  idle; each tab adds at most 50 MB with a full scrollback at the default 10,000 lines and
  80 columns. Scrollback above the default is outside this target; its approximate memory
  cost is shown next to the setting (FR-017g).
- **SC-013**: With the window hidden in the tray and metrics on for 50 hosts at a 30 s
  interval, Rooty's average CPU use stays at or below 1% of one core.

- **SC-014**: For configs of 1,001–5,000 hosts, every time-based target in SC-001, SC-004,
  and SC-010 holds at no more than 3× its stated value (e.g., search ≤ 150 ms per
  keystroke at 5,000 hosts).

Measurement rule for SC-001, SC-003–SC-005, and SC-010–SC-014: each figure is the 95th
percentile over at least 20 runs on the reference machine, all release-gating.

## Assumptions

- Target users are developers and system administrators who already maintain an SSH client
  config file and are comfortable with SSH concepts.
- An OpenSSH client 8.4 or newer is installed (built into macOS and Windows 10 1809+/11 as
  an optional feature; a standard package on Linux); Rooty does not bundle one (FR-015a).
- Rooty reads the OpenSSH config format; other formats (PuTTY sessions, etc.) are out of scope
  for v1.
- Metrics are collected from Linux-based servers in v1; other remote OSes (BSD, Windows
  servers) show "metrics unavailable" until supported.
- Background metric collection only works for hosts that authenticate non-interactively (keys,
  SSH agent); hosts needing passwords or MFA show "authentication required".
- Domain grouping uses a public-suffix list to determine registrable domains.
- Rooty is a single-user local desktop app; no accounts, cloud sync, or team sharing in v1.
- File transfer (SFTP/SCP), port-forwarding management, and editing host definitions through a
  UI are out of scope for v1.
- User-defined/custom metrics (own commands, extra mount points) are out of scope for v1.
- Metrics are shown as current values only; historical charts and alerting/notifications are
  out of scope for v1.
