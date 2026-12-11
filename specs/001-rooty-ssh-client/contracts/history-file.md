# Contract: Connection History File

Implements FR-017i, FR-038. Owner: `rooty-settings`. Location: `<state dir>/history.toml`.
Entity: [data-model.md](../data-model.md) `ConnectionRecord`.

```toml
schema_version = 1

[[record]]
host = "web1"
started_at = "2026-12-11T09:00:00Z"
duration_secs = 3600
end = "user_closed"              # running | user_closed | remote_disconnect | network_lost |
                                 # failed | ended_unexpectedly

[[record]]
host = "db.stg"
started_at = "2026-12-11T09:05:00Z"
duration_secs = 0
end = "failed"
failure = "unreachable"          # only when end = "failed": unreachable | auth_rejected |
                                 # host_key_changed | host_key_rejected | ssh_missing | other

[orphaned]                        # FR-038: alias -> time it left the config
"old-host" = "2026-12-01T00:00:00Z"
```

Rules:
- A record with `end = "running"` is added when a session starts; `duration_secs` of running
  records is rewritten at least every 5 minutes; the final `end` is set when the session ends.
  The whole file is rewritten atomically (FR-035).
- At start-up, every `running` record becomes `ended_unexpectedly`, keeping its last
  `duration_secs` (crash or OS shutdown, FR-017i).
- Records older than 90 days (by calendar date) removed at start-up and daily; records dated
  in the future (clock moved back) are never removed early.
- Records of an alias in `[orphaned]` longer than 30 days are removed; the entry is dropped
  when the alias returns.
- Contains no terminal input/output, credentials, or hostnames beyond the alias. Never copied
  into logs or crash reports (FR-030). Deleted by Reset (FR-036).
- Invalid entries are skipped with a logged warning; an unreadable file follows FR-035.
