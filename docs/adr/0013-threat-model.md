# ADR 0013: Threat model

- **Status**: Draft for reviewer sign-off (T162). Written from the design documents and a
  check of the code on 2026-12-12. The reviewer-owned checklist
  [`checklists/security.md`](../../specs/001-rooty-ssh-client/checklists/security.md) has
  **not** been ticked; this ADR answers its Threat Model section (CHK001–CHK004) and lists
  what the code does and does not do today.
- **Date**: 2026-12-12
- **Numbering**: the task list calls this `0012-threat-model`, but 0012 is already the GPUI
  stack ADR, so this is 0013.

## Assets

SSH config and included files, backups, known-hosts, OS keyring secrets, typed secrets in
memory, the askpass channel, terminal I/O and clipboard, settings and tab layout, logs,
crash reports, and the update channel with its signing keys.

## Attackers considered

| Attacker | Can do | Defence |
|----------|--------|---------|
| Malicious or compromised remote server | Send hostile terminal output, hostile probe output, change its host key | The terminal emulator handles the sequences (clipboard write is limited to copy and has a per-host setting); probe output is capped and parsed numerically; host keys are checked by OpenSSH and a changed key is a hard stop with a clear marker |
| Network attacker | Intercept or alter traffic to hosts and to the update server | SSH is OpenSSH's job. Updates use HTTPS only plus a minisign signature and an artifact SHA-256, so TLS alone is not trusted |
| Compromised update host | Serve a malicious manifest or artifact | Manifest signature (current key; rotation only with the backup key and a higher sequence), version must increase, artifact hash and signature are checked before staging; a failed start rolls back |
| Other local users | Read or write Rooty's files and sockets, race the askpass channel | Config folders created 0700, askpass and single-instance endpoints 0600 inside a 0700 folder, per-session 256-bit one-time askpass token |
| Malicious config content | `ProxyCommand`, `Match exec`, odd `Include`s | See "SSH config trust" below |

## Out of scope

- A fully compromised local account, or malware running with the user's privileges. It can
  already read the keyring, the config and the terminal.
- Compromise of the OS keyring, of OpenSSH itself, or of the minisign private keys.
- Denial of service by a user's own large config (a label is shown for very large configs).

## Trust boundaries

1. Remote host to terminal and probe output (untrusted bytes).
2. Update host to Rooty (untrusted until verified).
3. Rooty to the `ssh` child and the askpass helper (token-guarded local channel).
4. Rooty to the OS keyring (the OS enforces access).
5. Rooty to the user's SSH files (the user's data; written atomically, symlink-aware).

## SSH config trust

The user's own config is trusted as user intent: `ProxyCommand` and `Match exec` run
because the user wrote them, exactly as with plain `ssh`. Rooty never runs them itself
and never adds options. Probes run with the same config but without askpass, so they
cannot read saved secrets and cannot prompt (FR-023).

## What the code does today

Checked in the source on 2026-12-12:

- **Askpass**: per-session token, 0600 endpoint in a 0700 folder; `SSH_ASKPASS` and
  `SSH_ASKPASS_REQUIRE` are removed from probe commands (`rooty-ssh/src/command.rs`).
- **Probe output**: capped at 16 KiB per stream and drained (`rooty-metrics/src/probe.rs`).
- **Terminal clipboard**: the emulator accepts OSC 52 for copy only. The per-host clipboard
  and paste-warning settings exist with defaults Ask and Warn; that the terminal view
  enforces them end to end has not been checked here.
- **Files**: backups and runtime folders 0700; writes are atomic.
- **Updates**: verification order and rollback are covered by `update_contract`,
  `update_rollback` and `launcher` tests with signed fixtures.
- **Per-host data**: saved credentials are never deleted automatically and are listed as
  orphaned (FR-038, T158).

## Known gaps (to resolve or accept before release)

1. **Secrets in memory are only partly zeroed.** The askpass path (keyring lookup, broker,
   prompt reply, wire text, save offer) holds secrets in a `Zeroizing<String>`
   (`keyring::Secret`) that is wiped on drop. The text box in the password dialog and the
   value read from it are GPUI strings the app cannot wipe, and the keyring crate and
   `ssh` keep their own copies (CHK006).
2. **Crash reports are filtered by an allow-list, but it is only tested with samples.** A
   report has five fixed fields. Every stack frame must be Rust path syntax of at most 200
   characters or it becomes `<dropped>`; the source location must be a plain `crates/…`
   path; the version must be plain. On top of that the home folder, user name, host names
   and IPv4 addresses are removed. IPv6 addresses are not looked for, but the frame
   allow-list would drop any frame holding one. Reports are capped at 5 and 64 frames and
   never uploaded because upload is not wired (CHK025).
3. **The updater is not wired to a schedule or to real release keys**, so the update path
   is verified in tests only.
4. **Reviewed by the author, not yet by a second person** (CHK014, CHK015, CHK018,
   CHK019, CHK022). Findings:
   - *Jump hosts and certificates (CHK014, CHK015).* Rooty never reads or writes
     known-hosts entries (research R1). `ssh` checks every hop, including `ProxyJump`
     hops, and `@cert-authority` and `@revoked` lines. Rooty only reads the failure text
     (`host_keys.rs`). A changed or unknown key on a middle hop therefore stops the session
     or probe with `ssh`'s own message; the text may name the middle host, and Rooty shows
     it as an unreachable hop or a host-key failure. Accepted: delegated to OpenSSH.
   - *Check-then-write on the config (CHK018).* The hash check and the atomic rename are
     separate steps, so another program's edit inside that gap is overwritten. The backup
     taken just before the write keeps the older content, so nothing is lost for good. The
     rename replaces a symlink swapped in at the target rather than following it. An
     attacker who can write to `~/.ssh` is out of scope (see Attackers). Accepted.
   - *Settings files (CHK019).* Files over 8 MiB are set aside as corrupt and never read.
     Parse failures also set the file aside (FR-035). Other numeric fields are not
     range-checked everywhere; that is not reviewed.
   - *Hyperlinks (CHK022).* `hyperlink_openable` allows only `http` and `https`. The
     terminal view does not open links yet, so the policy is tested but not used by any
     UI. Whoever wires link opening must call it after showing the full target.
5. **Windows and macOS code paths** (named pipe permissions, Keychain, Credential Manager)
   were compiled and tested in CI only, never run by a person.
