# ADR 0007: Flatpak runs the host's ssh

- **Status**: Proposed (spike T015 pending)
- **Date**: 2026-12-11
- **Research**: [R27, R29](../../specs/001-rooty-ssh-client/research.md)

## Context

The Flatpak must use the computer's own OpenSSH, `~/.ssh`, agent and keyring (FR-026).

## Decision

Run `ssh` through `flatpak-spawn --host` with the finish-args listed in research R29 and an askpass wrapper script. If Flathub refuses this access, v1 ships the same Flatpak from Rooty's own signed repository; a bundled `ssh` is never shipped.

## Consequences

Same behaviour as other packages; depends on Flathub review (open risk R29).
