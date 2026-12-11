# ADR 0012: GPUI crates and minimum Rust version

- **Status**: Accepted (owner approved 2026-12-11)
- **Date**: 2026-12-11
- **Research**: [R5](../../specs/001-rooty-ssh-client/research.md); plan "Technical Context"

## Context

The plan pins `gpui = 0.3.0` and `gpui-component = 0.13.0` with MSRV 1.90. The spikes found:

1. `gpui-component` 0.13.0 does not depend on `gpui` 0.3.0. It depends on **`gpui-pre`
   =0.3.16** (renamed to `gpui` in its manifest), a snapshot of Zed's GPUI
   (`zed@344bcda`) published on crates.io by gpui-component's maintainer, not by Zed. Two
   different GPUI crates cannot share types, so the planned pair does not compile together.
2. A GPUI app also needs the platform crate (`gpui-pre-platform` =0.3.16, features
   `wayland`, `x11`) for `application()`; the Linux features are required for AT-SPI
   (`accesskit_unix`).
3. GPUI "makes no guarantees about a minimum supported Rust version and tracks the latest
   stable". With Rust 1.90 the dependency tree fails to resolve: `oo7` 0.6.0 needs 1.92,
   `notify` 9 / `notify-types` 2.3 need 1.91 (spike workflow, `cargo +1.90 check`).
   The first spike run reported 1.92 as enough, but that job piped `cargo` through `tail`
   and hid the failure. The MSRV probe workflow (`.github/workflows/msrv.yml`, 2026-12-11)
   checked 1.93–1.100: only **1.100** builds; 1.93–1.99 fail in `gpui-pre-macros`
   (`str::trim_prefix`, still unstable before 1.100) and `gpui-pre-util` (`<[T]>::as_array`,
   1.93).
4. Tokio appears only for the WebAssembly target (`gpui-pre-reqwest`); desktop targets stay
   Tokio-free, so the ban in `deny.toml` holds.

## Decision

- Use `gpui-component =0.13.0`, `gpui = { package = "gpui-pre", version = "=0.3.16" }`
  and `gpui_platform = { package = "gpui-pre-platform", version = "=0.3.16",
  features = ["wayland", "x11"] }`, upgraded together.
- Raise the MSRV to **1.100** (owner approved 2026-12-11, replacing the 1.92 first
  decided here; workspace `rust-version`, `rust-toolchain.toml`, `clippy.toml`,
  CI), and re-check it whenever the GPUI pins move. `notify` and `tray-icon` can then use
  their current releases. Cost: building Rooty needs the current stable Rust, so
  distribution-packaged Rust may be too old; builders use `rustup` (pinned in
  `rust-toolchain.toml`).
  The Flatpak build uses the `rust-stable` SDK extension, which must carry 1.100 or newer;
  check this when the app's Flatpak manifest is written (T015 follow-up).
- Supply-chain note: `gpui-pre` is a single-maintainer re-publication of Zed's
  Apache-2.0 code. Mitigations: exact pins, `Cargo.lock` committed, `cargo deny` sources
  limited to crates.io, review of the diff on each bump.

## Alternatives

- `gpui` 0.3.0 (published by Zed) **without** `gpui-component`: removes the
  single-maintainer snapshot but means building table, input, dialogs, tabs and their
  accessibility from scratch (Constitution IV: reuse before build). Rejected unless the
  snapshot becomes unmaintained.
- Pin an older `gpui-component` that used Zed's `gpui`: older releases lack the
  accessibility roles found in the T009 spike.
