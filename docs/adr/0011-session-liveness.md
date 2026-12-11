# ADR 0011: Detect dead sessions with injected OpenSSH keep-alives

- **Status**: Accepted (spike T014, Linux, 2026-12-11)
- **Date**: 2026-12-11
- **Research**: [R23](../../specs/001-rooty-ssh-client/research.md)

## Context

After sleep or a network change, dead tabs must be marked "disconnected" within 15 s
(FR-017j) without overriding keep-alive settings the user chose.

## Decision

Only when the host's effective config (`ssh -G`) has `ServerAliveInterval 0`, Rooty adds
`-o ServerAliveInterval=3 -o ServerAliveCountMax=3`. The PTY exit marks the tab
disconnected. Hosts with their own keep-alive settings get nothing added.

## Spike results (T014)

Setup: sshd fixture (`tests/fixtures/sshd/up.sh`), interactive `ssh -tt` session to
`target`, outage simulated with `podman pause` (the server stops answering at the SSH
level while TCP stays up, as with a peer that vanished during sleep).

| Case | Result |
|------|--------|
| Server never comes back | `ssh` exited 11.8 s after the outage began (< 15 s target) |
| Outage 5 s, 8 s | Session survived |
| Outage 10 s | Ended or survived depending on where the outage fell between keep-alives (ended at +4.5 s phase) |
| Outage 11 s | Survived at one phase |
| Outage 12 s, 13 s, 15 s | Ended |
| `-o ServerAliveInterval=3` with config `ServerAliveInterval 60` | Command line wins (`ssh -G` shows 3) |

## Consequences

- Detection meets the 15 s bound (about 12 s worst case after the peer stops answering).
- Sessions on hosts without their own keep-alives end after outages of roughly 9–12 s,
  matching the spec's "about 9 seconds or more"; the help text should say so.
- Because `-o` overrides the user's config, the "only when unset" check is required, not
  optional — tests must cover a host with its own `ServerAliveInterval` (T074).
- Not yet observed: a real laptop suspend/resume on each OS (monotonic timers during
  suspend). That is checked by quickstart S6 step 11 on every platform before release.
