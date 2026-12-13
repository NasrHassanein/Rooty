# Changelog

All notable changes to Rooty are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Cargo workspace, pinned dependencies, lint and formatting configuration, CI, licence
  policy, test fixtures, and architecture decision records (Phase 1 setup).
- SSH config reading and tagging, host overview (cards, list, groups, search, switcher).
- Terminal sessions through OpenSSH, host-key handling, askpass and saved secrets.
- Opt-in metrics with thresholds and notices.
- Settings, keyboard shortcuts, themes, tray rules, update verification and rollback,
  crash and reset handling, and per-host data retention with "Copy settings from…".
- Crash reports keep only an allow-list of fields and frame text.
- Settings files over 8 MiB are set aside unread; a link-opening policy allows only http and https.
- Packaging skeletons for Linux, macOS, Windows and Flatpak, and a headless performance
  harness (`cargo xtask perf`).

### Known gaps

- No release is available: signing keys, certificates and store accounts are not set up.
- The automatic updater is built and tested but not started by the app.
- The tray icon is not drawn, and crash reports are stored but never sent.
