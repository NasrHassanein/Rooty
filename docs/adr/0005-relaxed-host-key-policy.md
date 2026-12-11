# ADR 0005: Respect relaxed host-key settings without prompting

- **Status**: Accepted
- **Date**: 2026-12-11
- **Research**: [R1](../../specs/001-rooty-ssh-client/research.md)

## Context

Some users set `StrictHostKeyChecking no`/`accept-new` or `UserKnownHostsFile /dev/null` on purpose (FR-016c).

## Decision

Rooty derives each host's policy from its effective settings, never adds prompts the user turned off, and shows a text marker on the card, tab and details.

## Consequences

The user's config stays the authority; the risk is visible rather than overridden.
