# Contract: Single Instance & Launch Requests

Implements FR-033, FR-033a. Owner: `rooty-app` (`single_instance.rs`, `launch.rs`).
Mechanism: research R18.

## Files (per-user state dir)

| File | Purpose |
|------|---------|
| `instance.lock` | Exclusive file lock held for the life of the running instance |
| `instance.json` | `{ "schema_version": 1, "pid": 1234, "os_session": "<id>", "endpoint": "<socket path or pipe name>" }` written after the lock is taken |

## Second-launch procedure

1. Try the lock. Success → this is the running instance; continue normal start.
2. Lock held → read `instance.json` only (no other file is opened).
3. `os_session` ≠ own session ID → show "Rooty is already running in another session of this
   account", exit 0. Nothing is forwarded.
4. Otherwise connect to `endpoint`, send one request line, wait ≤ 5 s for the reply.
   No reply / error → show "Rooty appears to be running but is not responding", exit 1.

## Request (UTF-8 JSON, one line, ≤ 64 KiB)

```json
{ "v": 1, "kind": "activate", "source": "cli", "hosts": ["web1", "db.stg"] }
```

| Field | Values |
|-------|--------|
| `kind` | `activate` only |
| `source` | `cli` \| `link` \| `none` |
| `hosts` | 0–50 aliases, each 1–255 chars, no control characters; for `link`, exactly 1 |

## Reply

`{ "v": 1, "ok": true }`. The running instance brings its window forward (restoring from
the tray), then handles `hosts` exactly as if they were given at its own launch.

## Launch input forms

| Form | Parsed as | Confirmation |
|------|-----------|--------------|
| `rooty web1 db` / `rooty --open web1 db` | `source = cli` | none |
| `rooty rooty://open/web1` (Windows/Linux handler; AppImage only after opt-in, FR-033a) or macOS open-URL event | `source = link` | always: "Connect to web1 (web1.prod.example.com)?" — Connect / Cancel, no "don't ask again" |

Link validation: scheme `rooty`, host `open`, exactly one non-empty path segment
(percent-decoded alias), no query, no fragment, no user info, no port. Anything else, or an
alias that is not a concrete host in the current config, produces the "Unknown alias or
rejected link at launch" notice and no connection.

The socket/pipe accepts connections only from the same user (Unix socket file mode 0600 in
a 0700 directory; named pipe ACL limited to the user SID). The askpass channel
([askpass-helper.md](./askpass-helper.md)) is separate and never opened by a second launch.
