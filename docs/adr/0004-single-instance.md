# ADR 0004: One Rooty instance per user account

- **Status**: Proposed (spike T011 pending)
- **Date**: 2026-12-11
- **Research**: [R8, R18](../../specs/001-rooty-ssh-client/research.md)

## Context

A second launch must hand its request to the running instance across OS sessions (FR-033) and must not open other files.

## Decision

An exclusive lock plus `instance.json` in the state directory and a local socket (named pipe on Windows); the second process forwards a validated request and exits, or reports an error after 5 s.

## Consequences

Works across fast user switching and remote desktop; needs per-OS session detection, checked in spike T011.
