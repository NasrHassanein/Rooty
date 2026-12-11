# ADR 0008: Accessibility through GPUI's AccessKit integration

- **Status**: Accepted with gaps (spike T009, 2026-12-11); screen-reader listening test open
- **Date**: 2026-12-11
- **Research**: [R5](../../specs/001-rooty-ssh-client/research.md)

## Context

FR-010b requires the app to be usable with VoiceOver, Narrator/NVDA and Orca: the host list
as a table with column headers (FR-008a), one-time announcement of notices (FR-034) and of
the status summary, throttled terminal announcements (FR-010d), and 200% text scaling.

## Decision

Use the AccessKit integration that ships in GPUI (`gpui-pre` 0.3.16, see ADR 0012) and the
accessibility roles of `gpui-component` 0.13 (`DataTable`, `Input`, `Button`,
`LiveRegion`). No fork is needed. Rooty must:

- implement `TableDelegate::cell_label` and `row_label` (not only `cell_text`): without them
  cells are announced empty on all three platforms;
- give every accessible `div` a stable `.id(...)` (nodes without an ID are dropped);
- use `LiveRegion` (assertive for notices) for FR-034 and the status summary, and a
  throttled `LiveRegion` for terminal output (FR-010d);
- give the terminal element `Role::Terminal` with a label naming the host.

## Spike evidence

Probe `spikes/src/bin/ui_probe.rs` (search field, button, 3×3 host table, terminal region,
notice set 2 s after start), trees dumped by the OS accessibility APIs on GitHub runners:
UI Automation (Windows Server 2022/2025), AX API (macOS 15, `AXIsProcessTrusted` = true on
the runner), AT-SPI under Xvfb (Ubuntu 24.04).

| Element | Windows (UIA) | macOS (AX) | Linux (AT-SPI) |
|---------|---------------|------------|----------------|
| Search field | Edit "Search hosts" | AXTextField "Search hosts" | entry "Search hosts" |
| Button | Button "Connect" | AXButton "Connect" | push button "Connect" |
| Table | DataGrid; rows named "web1, web1.prod.example.com"; cells named | AXTable; AXRow/AXCell named | table; table row/cell named |
| Column headers | header row exposed as DataItems "Name/Host/Tags" (not HeaderItem) | header row as AXCells (no `AXColumnHeaderUIElements`) | `column header` role "Name/Host/Tags" |
| Table counts | Grid/Table pattern not found by the managed client | `AXRows` empty | Table interface rows/cols = -1 |
| Terminal | Document "Terminal web1" | AXTextArea "Terminal web1" | terminal "Terminal web1" |
| Notice (live region) | StatusBar "Connection to web1 lost" | AXApplicationStatus with value | status bar "Connection to web1 lost" |
| 200% scale (`rem` ×2) | same tree | same tree | same tree |

On macOS the tree is built only after an assistive client first asks (AccessKit's lazy
activation); a client that reads once immediately sees an empty group.

## Gaps (to fix in `gpui-component` upstream or a local patch before Story 1 ships)

1. Column headers are not exposed as headers on Windows and macOS, and the table does not
   report row/column counts or the Table/Grid pattern on any platform. Screen readers can
   still read row by row (rows and cells are named), but "row 2 of 3, column Host" style
   navigation (FR-008a) needs this. Plan: contribute header/count properties to
   `gpui-component`'s table (AccessKit already has `row_count`, `column_count`,
   `row_index`, `column_index`, `Role::ColumnHeader`).
2. Not verified: what VoiceOver, Narrator/NVDA and Orca actually *speak* (the live-region
   announcement, throttling, focus order). This needs a person with each screen reader —
   quickstart S-a11y — and stays open.

## Consequences

The R5 risk is reduced from "framework may lack accessibility" to two concrete table gaps
plus a listening test. No change of UI framework.
