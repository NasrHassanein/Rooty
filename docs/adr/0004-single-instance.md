# ADR 0004: One Rooty instance per user account

- **Status**: Accepted (spike T011, 2026-12-11) with one change (socket path)
- **Date**: 2026-12-11
- **Research**: [R8, R18](../../specs/001-rooty-ssh-client/research.md)

## Context

A second launch must hand its request to the running instance across OS sessions (FR-033) and must not open other files.

## Decision

An exclusive lock plus `instance.json` in the state directory and a local socket (named pipe on Windows); the second process forwards a validated request and exits, or reports an error after 5 s.

## Consequences

Works across fast user switching and remote desktop; needs per-OS session detection, checked in spike T011.

## Spike evidence (T011)

Probes `spikes/src/bin/instance_probe.rs` and `askpass_probe.rs`, run on Ubuntu 24.04,
macOS 15, Windows Server 2022 and 2025 and on Fedora 44.

**Single instance.** `File::try_lock` decides the primary on every platform; a second
launch forwards `open-host web1` over the local socket and gets `ack` in under 1 ms; a
launch reporting a different session ID refuses. Session IDs read: Linux `XDG_SESSION_ID`
(`unknown` on CI runners, which have no logind session — treat a missing ID as "same
session"), macOS audit session ID via `getaudit_addr` (e.g. `100003`), Windows
`ProcessIdToSessionId` (e.g. `2`). A real second login session (fast user switching, RDP)
was not available on runners: manual check in quickstart.

**Change: socket path length.** A Unix socket path is limited to 108 bytes (104 on macOS);
a long state-directory path failed with "local socket name length exceeds capacity of
sun_path". The socket moves to `$XDG_RUNTIME_DIR/rooty/instance.sock` on Linux and
`$TMPDIR/rooty-<uid>/instance.sock` on macOS (both per-user, mode 0700); the lock and
`instance.json` stay in the state directory.

**`SSH_ASKPASS` (R8).** OpenSSH asked the askpass program for host-key confirmation and for
passwords on every platform when `SSH_ASKPASS_REQUIRE=force` is set:

| Platform | ssh | Host-key prompt | Password login via askpass |
|----------|-----|-----------------|----------------------------|
| Windows 2022 / 2025 | `OpenSSH_for_Windows_9.5p2` (System32) and Git's 10.6p2 | yes | yes (`whoami` OK, local sshd) |
| macOS 15 | OpenSSH 9.9p2 | yes | not tested (no sshd); same code path |
| Ubuntu 24.04 / Fedora 44 | distro OpenSSH / 10.2p1 | yes | yes on Fedora against the `pwonly` fixture, also from inside the Flatpak (ADR 0007) |

The askpass program is a native `.exe` on Windows; `.cmd` wrappers were not needed.
