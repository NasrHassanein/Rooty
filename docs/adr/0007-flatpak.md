# ADR 0007: Flatpak runs the host's ssh

- **Status**: Accepted (spike T015, 2026-12-11), pending Flathub review of the permissions
- **Date**: 2026-12-11
- **Research**: [R27, R29](../../specs/001-rooty-ssh-client/research.md)

## Context

The Flatpak must use the computer's own OpenSSH, `~/.ssh`, agent and keyring (FR-026).

## Decision

Run `ssh` through `flatpak-spawn --host` with the finish-args listed in research R29 and an
askpass wrapper script. If Flathub refuses this access, v1 ships the same Flatpak from
Rooty's own signed repository; a bundled `ssh` is never shipped.

The spike adds four rules the command builder must follow inside the sandbox:

1. **Always `flatpak-spawn --host ssh`, never the sandbox `ssh`.** The Freedesktop 25.08
   runtime ships its own `/usr/bin/ssh`; a plain `ssh` lookup would silently use it.
2. **Pass environment explicitly.** `flatpak-spawn --host` does not pass the sandbox
   environment: `TERM`, `SSH_ASKPASS`, `SSH_ASKPASS_REQUIRE`, `ROOTY_ASKPASS_SOCKET`,
   `ROOTY_ASKPASS_TOKEN` and `SSH_AUTH_SOCK` overrides are each given as `--env=NAME=VALUE`.
3. **Resize via a host-side wrapper.** `flatpak-spawn` forwards SIGUSR1/SIGUSR2/SIGHUP but
   not SIGWINCH, and the host `ssh` is not in the PTY's foreground process group, so it never
   learns about a resize. Rooty starts
   `flatpak-spawn --host sh -c 'exec 3<&0; trap "kill -WINCH $pid" USR1; ssh "$@" <&3 & pid=$!; while :; do wait $pid; rc=$?; kill -0 $pid 2>/dev/null || exit $rc; done' rooty-ssh <ssh args>`
   and sends SIGUSR1 to the `flatpak-spawn` child after every PTY resize. (The PTY size
   itself is shared, so only the signal is missing.)
4. **Askpass wrapper on the host.** `~/.var/app/dev.rooty.Rooty/data/askpass.sh` contains
   `exec flatpak run --command=rooty dev.rooty.Rooty --askpass "$@"`; host `ssh` runs it and
   the answer comes from inside the sandbox.

`/.flatpak-info` reliably marks the sandbox. The host `XDG_SESSION_ID` is not visible to
host commands started by `flatpak-spawn` (empty), but the sandbox itself sees the session ID
in its own environment, so single-instance detection (R18) can use the sandbox value.

## Spike evidence (Fedora 44 host, OpenSSH 10.2p1, runtime org.freedesktop.Platform 25.08)

Probe: `spikes/flatpak/dev.rooty.Spike.yml` (term and askpass probes, R29 finish-args).

| Check | Result |
|-------|--------|
| Host `ssh -V` from the sandbox | `OpenSSH_10.2p1` (host), not the runtime's |
| Login to the key-only fixture through a sandbox PTY | prompt `ROOTY-PROMPT>`, remote `tty` = `/dev/pts/0` |
| `TERM` without / with `--env=TERM=…` | empty / `xterm-256color` |
| Resize 80x24 → 100x30, plain | remote still `24 80` (SIGWINCH not forwarded) |
| Resize with the USR1 wrapper | remote `30 100` |
| Password-only fixture via the askpass wrapper | prompt reached the sandboxed helper, login OK (`whoami` → `rooty`) |

## Open

- Flathub reviewers must accept `--talk-name=org.freedesktop.Flatpak`; fallback is Rooty's
  own repository (R29). Contact Flathub before Story 1 ships.
- Flathub builds offline: the real manifest needs `flatpak-cargo-generator` sources instead
  of the spike's `--share=network` build.

## Consequences

Same behaviour as other packages, with a sandbox-only branch in the shared command builder
(the four rules above) covered by unit tests of the generated command line.
