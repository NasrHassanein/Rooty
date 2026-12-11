# ADR 0012: GPUI crates and minimum Rust version

- **Status**: Proposed (found in the Phase 1 spikes, 2026-12-11) — needs the owner's approval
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
4. Tokio appears only for the WebAssembly target (`gpui-pre-reqwest`); desktop targets stay
   Tokio-free, so the ban in `deny.toml` holds.

## Decision (proposed)

- Use `gpui-component =0.13.0`, `gpui = { package = "gpui-pre", version = "=0.3.16" }`
  and `gpui_platform = { package = "gpui-pre-platform", version = "=0.3.16",
  features = ["wayland", "x11"] }`, upgraded together.
- Raise the MSRV to **1.92** (workspace `rust-version`, `rust-toolchain.toml`, `clippy.toml`,
  CI), and re-check it whenever the GPUI pins move. `notify` and `tray-icon` can then use
  their current releases.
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
