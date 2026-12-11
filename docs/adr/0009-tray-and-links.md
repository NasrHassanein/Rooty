# ADR 0009: Tray icon and `rooty://` links

- **Status**: Accepted (spike T012, 2026-12-11); desktop tray hosts checked by hand
- **Date**: 2026-12-11
- **Research**: [R12, R26](../../specs/001-rooty-ssh-client/research.md)

## Decision

- **Tray**: `tray-icon` 0.26 with `default-features = false, features = ["ksni"]`. On Linux
  the `ksni` backend talks StatusNotifierItem over D-Bus on its own thread (async-io, no
  Tokio, no GTK main loop), so it coexists with GPUI's event loop. On Windows and macOS the
  icon is created on GPUI's main thread inside `Application::run`.
- **Links**: Windows registers `HKCU\Software\Classes\rooty` (per user, no admin) with
  `"<Rooty.exe>" "%1"`; Linux packages ship a `.desktop` file with
  `MimeType=x-scheme-handler/rooty;` and `Exec=… %u`; macOS declares `CFBundleURLTypes` in
  `Info.plist`. On Windows and Linux the link arrives as a command-line argument and goes
  through single instance (ADR 0004); on macOS it arrives through GPUI's
  `Application::on_open_urls`.

## Spike evidence

Probe `spikes/src/bin/tray_probe.rs`; scripts `spikes/ci/links-*.{sh,ps1}`.

| Platform | Tray icon built | Link `rooty://open/web1?tab=new` delivered |
|----------|-----------------|---------------------------------------------|
| Windows Server 2022/2025 | yes, menu attached (screenshot) | as argv, after `Start-Process rooty://…` |
| macOS 15 | yes (menu bar, `LSUIElement` app) | via `on_open_urls`, after `open rooty://…` with an ad-hoc-signed bundle registered by `lsregister` |
| Ubuntu 24.04 (Xvfb) | yes (no StatusNotifier host on the runner) | as argv, after `xdg-mime default` + `gio open` |

## Open

- Visible tray on GNOME (needs the AppIndicator extension) and KDE, and the "no
  StatusNotifier host" fallback message: manual check (quickstart).
- AppImage opt-in registration writes the same `.desktop` file to
  `~/.local/share/applications` when the user enables it; not exercised by the spike.
