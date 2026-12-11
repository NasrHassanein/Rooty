# ADR 0002: Terminal: alacritty_terminal + portable-pty in a GPUI element

- **Status**: Accepted (spike T010, 2026-12-11); typing latency and the GPUI element are measured in Story 1
- **Date**: 2026-12-11
- **Research**: [R4](../../specs/001-rooty-ssh-client/research.md)

## Context

Sessions run in built-in tabs that must echo keys within 16 ms (SC-011), support ConPTY on Windows, and work with screen readers (FR-010d).

## Decision

Use `alacritty_terminal` for terminal state and `portable-pty` for the PTY, drawn by a custom GPUI element in `rooty-terminal::view`.

## Consequences

Mature VT handling and cross-platform PTYs; the element and accessibility layer are ours to build. The T010 spike must confirm ConPTY behaviour and latency before Phase 2.

## Spike evidence (T010)

Probe `spikes/src/bin/term_probe.rs`: `portable-pty` 0.9 PTY → `alacritty_terminal` 0.26
`Term` → grid dump. Run on Ubuntu 24.04, macOS 15, Windows Server 2022/2025 runners,
Fedora 44, and inside the Flatpak (ADR 0007).

| Check | Result |
|-------|--------|
| SGR colours, typed input, echo | correct on all platforms (`RED` cell has `fg=Red`) |
| Resize 80x24 → 100x30 reaches the program (`stty size`, ssh `window-change`) | Linux, macOS, Linux→OpenSSH container: `30 100`; Flatpak: needs the wrapper in ADR 0007 |
| Windows ConPTY: `cmd.exe`, `powershell.exe`, `ssh.exe` | works **only after** answering the terminal's queries (below) |
| `ssh` to github.com and to the OpenSSH container inside the PTY | prompt, `tty` = `/dev/pts/0`, clean exit codes |

Rules for `rooty-terminal`:

1. **Write terminal replies back to the PTY.** ConPTY sends a cursor-position request
   (`ESC[6n`) at start and forwards no output until it is answered; with a no-op event
   listener every Windows session stalled after 4 bytes. The `EventListener` must forward
   `Event::PtyWrite` to the PTY writer (also needed for device-attribute queries on all
   platforms).
2. **Always set the working directory** on `CommandBuilder`: `portable-pty` otherwise
   starts in the home folder, which broke a relative `-F` path in the spike.
3. Set `TERM=xterm-256color` explicitly (and pass it through `--env` in the Flatpak).

Open (Phase 2 / Story 1):

- On Windows, `ssh.exe` inside ConPTY called the askpass helper for the password (three
  prompts logged, the right answer returned) but the server refused the login, while the
  same helper and password worked without ConPTY. Reproduce and fix in the Windows
  integration test before Story 1 ships (suspect: askpass output/encoding when the helper
  inherits the pseudo console).
- Key-echo latency (SC-011, 16 ms) and the GPUI rendering element are not part of the
  spike.
