# ADR 0006: One notice area with ten kinds of notice

- **Status**: Accepted
- **Date**: 2026-12-11
- **Research**: [R31](../../specs/001-rooty-ssh-client/research.md)

## Context

Problems such as parse errors, save failures and update states need a single, accessible place to appear (FR-034).

## Decision

A notice registry with ten fixed kinds, ordered by severity then age; dismissal lasts until Rooty quits; a notice is announced again only when its content changes.

## Consequences

Consistent behaviour and screen-reader output; new kinds need a spec change.
