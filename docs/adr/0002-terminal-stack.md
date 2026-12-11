# ADR 0002: Terminal: alacritty_terminal + portable-pty in a GPUI element

- **Status**: Proposed (spike T010 pending)
- **Date**: 2026-12-11
- **Research**: [R4](../../specs/001-rooty-ssh-client/research.md)

## Context

Sessions run in built-in tabs that must echo keys within 16 ms (SC-011), support ConPTY on Windows, and work with screen readers (FR-010d).

## Decision

Use `alacritty_terminal` for terminal state and `portable-pty` for the PTY, drawn by a custom GPUI element in `rooty-terminal::view`.

## Consequences

Mature VT handling and cross-platform PTYs; the element and accessibility layer are ours to build. The T010 spike must confirm ConPTY behaviour and latency before Phase 2.
