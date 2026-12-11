# ADR 0003: Self-updates with signed manifests and automatic rollback

- **Status**: Accepted (spike T016, 2026-12-11)
- **Date**: 2026-12-11
- **Research**: [R13, R30](../../specs/001-rooty-ssh-client/research.md)

## Context

Direct-download builds update themselves (FR-028) and must roll back after two failed starts (FR-028a); distro, Flatpak and admin-managed copies never self-update (FR-028b).

## Decision

Minisign-signed manifest and artifact hashes; Windows uses a launcher stub (`Rooty.exe`) and `app-<version>` folders; macOS and AppImage use an early guard in `main` with a 60 s start watchdog.

## Consequences

Rollback works even if the new build hangs or crashes. Key rotation uses a strictly increasing sequence (FR-028d).

## Spike evidence (T016)

Probe `spikes/src/bin/watchdog_probe.rs`, run on Ubuntu 24.04, macOS 15, Windows Server
2022 and 2025 runners and locally on Fedora 44 (4 s timeout instead of 60 s):

| Experiment | All five platforms |
|------------|--------------------|
| Launcher layout: new build hangs (killed at the timeout), then crashes; launcher switches back to `app-1`, which reaches the success marker | passed: "running app-1 after 2 failed starts" |
| Guard layout, new build hangs: watchdog thread fires while the main thread is blocked, 2nd failure renames `current`→`failed`, `previous`→`current`, relaunches | passed, restored build reached the marker |
| Guard layout, new build crashes (abort) | passed, restored on the 2nd failed start |
| Rename the file / folder of a running executable | allowed on all five, incl. Windows |

Notes for the implementation:

- A watchdog **thread** inside the hung process is enough to restore and relaunch: it does
  not depend on the main (UI) thread.
- Windows allowed renaming the folder of a running EXE on both runner images, so the
  launcher is still required only because a running EXE cannot be *overwritten or deleted*;
  keep the launcher design (R13) rather than relying on rename semantics.
- Real code signing, notarisation and the 60 s timeout are not covered by the spike.
