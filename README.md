# Rooty

Rooty is a desktop SSH client for Windows, macOS and Linux. It reads your existing
`~/.ssh/config`, shows every host as a card or list grouped by tags or domain, opens
sessions in built-in terminal tabs through your installed OpenSSH client, and can show
lightweight, opt-in server metrics.

> Status: early development. The specification, plan and task list live in
> [`specs/001-rooty-ssh-client/`](specs/001-rooty-ssh-client/).

## Requirements

- Rust 1.100 or newer (the pinned toolchain is in `rust-toolchain.toml`)
- OpenSSH client 8.4 or newer on `PATH`
- Linux only: GPUI build libraries — run `script/linux-deps.sh` (Debian/Ubuntu or Fedora)
- For integration tests: `podman` or `docker`

## Build and run

```sh
cargo build --workspace
cargo run -p rooty-app            # starts the app (binary name: rooty)
```

## Test

```sh
cargo test --workspace                        # unit and contract tests
tests/fixtures/sshd/up.sh                     # start the disposable OpenSSH containers
cargo test --workspace -- --ignored           # integration tests against them
tests/fixtures/sshd/down.sh
cargo xtask help                              # developer tasks (performance harness: T159)
```

CI runs formatting, clippy with `-D warnings`, tests on all three OSes, `cargo deny`,
and a changed-code coverage gate of 80% (see `.github/workflows/ci.yml`).

## Layout

| Path | Contents |
|------|----------|
| `crates/rooty-fsutil` | Atomic writes, symlinks, hashes, backups |
| `crates/rooty-sshconfig` | Lossless SSH config parser and tag writer |
| `crates/rooty-inventory` | Hosts, tags, grouping, search, sort |
| `crates/rooty-ssh` | OpenSSH discovery, commands, host keys, askpass, credentials |
| `crates/rooty-metrics` | Probes, states, scheduler, thresholds |
| `crates/rooty-settings` | Rooty-owned files and settings |
| `crates/rooty-terminal` | PTY sessions and the terminal element |
| `crates/rooty-launcher` | Windows launcher stub with update rollback |
| `crates/rooty-app` | The application (GPUI) |
| `xtask` | Developer tasks |
| `docs/adr` | Architecture decision records |
| `tests/fixtures` | Test configs, OpenSSH containers, themes, keymaps, update fixtures |

## Licence

Apache-2.0.
