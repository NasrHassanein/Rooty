# ADR 0003: Self-updates with signed manifests and automatic rollback

- **Status**: Proposed (spike T016 pending)
- **Date**: 2026-12-11
- **Research**: [R13, R30](../../specs/001-rooty-ssh-client/research.md)

## Context

Direct-download builds update themselves (FR-028) and must roll back after two failed starts (FR-028a); distro, Flatpak and admin-managed copies never self-update (FR-028b).

## Decision

Minisign-signed manifest and artifact hashes; Windows uses a launcher stub (`Rooty.exe`) and `app-<version>` folders; macOS and AppImage use an early guard in `main` with a 60 s start watchdog.

## Consequences

Rollback works even if the new build hangs or crashes. Key rotation uses a strictly increasing sequence (FR-028d).
