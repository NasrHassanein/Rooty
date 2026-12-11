# ADR 0001: Use the installed OpenSSH client for every connection

- **Status**: Accepted
- **Date**: 2026-12-11
- **Research**: [R1, R6](../../specs/001-rooty-ssh-client/research.md)

## Context

Rooty must honour every option in the user's SSH config, their agents and known-hosts files exactly as `ssh` does (FR-015).

## Decision

Every session, metrics probe and `ssh -G` lookup runs the system `ssh` (OpenSSH 8.4 or newer). Rooty never bundles or reimplements SSH.

## Consequences

Config fidelity and host-key handling come for free; Rooty depends on the user having OpenSSH 8.4+ and shows a banner otherwise (FR-015a). Password prompts go through an askpass helper (ADR 0004, R8).
