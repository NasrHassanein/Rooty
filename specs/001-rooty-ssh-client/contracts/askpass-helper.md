# Contract: Askpass Helper Mode

Implements FR-017 (opt-in saved secrets for interactive sessions only). Owner: `rooty-ssh`.

## How it is invoked

For every interactive session (so Rooty can both answer from the keyring and offer to save a
newly typed secret, spec FR-017f), Rooty launches `ssh` with:

| Env var | Value |
|---------|-------|
| `SSH_ASKPASS` | absolute path of the Rooty executable |
| `SSH_ASKPASS_REQUIRE` | `prefer` |
| `ROOTY_ASKPASS_TOKEN` | random 256-bit per-session token, hex (valid only while that session is connecting) |
| `ROOTY_ASKPASS_SOCKET` | path of a per-session local socket / named pipe owned by the running Rooty instance |
| `DISPLAY` | set to a dummy value on Linux if unset (OpenSSH requirement) |

Flatpak: `ssh` runs on the host via `flatpak-spawn --host`, so `SSH_ASKPASS` is a wrapper
script and the socket lives in the shared `$XDG_RUNTIME_DIR/app/dev.rooty.Rooty/` (research R29).

`ssh` then runs `<rooty> "<prompt text>"`.

## Helper behaviour (Rooty started with `ROOTY_ASKPASS_TOKEN` set)

1. Do not start the UI.
2. Connect to `ROOTY_ASKPASS_SOCKET`, send `{token, prompt}` (JSON, one line).
3. The running Rooty validates the token (bound to one session; revoked once it connects or ends), classifies the
   prompt (`password` / `passphrase for key '<path>'`), looks up the keyring entry. If the
   store is locked, the OS may ask to unlock it — at most once per connection attempt; a
   cancelled or failed unlock, or an unavailable store, counts as a miss and the entry is
   never modified (FR-017f).
4. On keyring hit: helper prints the secret + `\n` to stdout, exit 0.
   On miss for a password/passphrase prompt: Rooty shows its own secure prompt dialog for
   that session; the typed secret is returned the same way and held in memory (never on
   disk) until the session connects, then Rooty offers to save it (FR-017f) and discards it.
   Unknown prompt type (e.g. host-key confirmation, OTP), cancelled dialog, or invalid
   token: exit 1 → `ssh` falls back to the terminal prompt.
5. The secret is never written to logs or disk.

Probes never set these variables (FR-023). A second Rooty launch (FR-033) never creates an
askpass socket or token; it only uses the single-instance channel
([single-instance.md](./single-instance.md)). Helper mode is detected before the
single-instance check, so `ssh` invoking the Rooty binary as askpass is never treated as a
second launch.
