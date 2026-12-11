# ADR 0010: Shortcuts on non-US layouts, and OS appearance

- **Status**: Accepted with a Linux work item (spike T013, 2026-12-11)
- **Date**: 2026-12-11
- **Research**: [R19, R21](../../specs/001-rooty-ssh-client/research.md)

## Context

Shortcuts such as Ctrl+Shift+1 must work on AZERTY and QWERTZ layouts (FR-010f), and the
light/dark switch must follow the OS within 1 s (FR-010e).

## Findings

GPUI reports the **character a key produces**, not its physical position, and Shift is
folded into that character for non-letters. Injected Ctrl+Shift+<physical key>:

| Physical key | US | French AZERTY | German QWERTZ |
|--------------|----|---------------|---------------|
| digit 1 | `ctrl-!` | `ctrl-1` | `ctrl-!` |
| Q position | `ctrl-shift-q` | `ctrl-shift-a` | `ctrl-shift-q` |
| top-row Y key (Windows test) | `ctrl-shift-y` | `ctrl-shift-y` | `ctrl-shift-z` |
| bottom-row Z key (Linux test) | `ctrl-shift-z` | `ctrl-shift-w` | `ctrl-shift-y` |
| comma / M-row key | `ctrl-<` | `ctrl-.` | `ctrl-;` |

So a binding written as `ctrl-shift-1` never matches as written — not even on US.

GPUI has a fix on two platforms: `KeyBinding::load(.., use_key_equivalents = true, ..)`
maps a binding through the current layout's keyboard mapper.

| Binding `ctrl-shift-1` | Windows 2022 / 2025 | macOS | Linux |
|------------------------|---------------------|-------|-------|
| plain `KeyBinding::new` | never fired | (layout injection not possible on runner) | never fired |
| `load(.., use_key_equivalents = true)` | **fired on US, AZERTY and QWERTZ** | expected (Zed's own mechanism); manual check | never fired (no Linux mapper in GPUI) |

`App::on_keyboard_layout_change` fired on every switch on Windows and Linux.

## Decision

- All keymap entries are loaded with `use_key_equivalents = true` and reloaded on
  `on_keyboard_layout_change`.
- **Linux work item**: Rooty supplies its own key-equivalent table for Linux, built with
  xkbcommon (already in GPUI's dependency tree) for the active layout: for each binding
  with Shift + a digit or symbol key, it adds the keystroke the layout actually produces
  (e.g. `ctrl-!` on US/QWERTZ, `ctrl-1` on AZERTY). Unit-tested against the us/fr/de
  keymaps. R21's "matched on the physical key" assumption is withdrawn.
- Letter shortcuts follow the character (Ctrl+Shift+A is the key labelled A), which is the
  expected behaviour on every platform.

## Appearance (FR-010e)

GPUI's window-appearance observer fired on every OS switch, measured from the moment the
setting was changed:

| Platform | How the switch was made | Light → dark seen by GPUI |
|----------|-------------------------|---------------------------|
| Windows Server 2022 | `AppsUseLightTheme` + `WM_SETTINGCHANGE` | 39 ms |
| Windows Server 2025 | same | 43 ms |
| macOS 15 | System Events `dark mode` via osascript | 597 ms (includes osascript) |
| Linux | not measurable on the runner (no settings portal) | manual check (quickstart S6) |

All within the 1 s target. Accent colour and high contrast are read by Rooty's own module
(R19); the runners reported Windows `AccentColor` and high-contrast flags, and no macOS
values (defaults unset), so the fallbacks in R19 are needed.
