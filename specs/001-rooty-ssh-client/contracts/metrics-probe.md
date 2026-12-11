# Contract: Metrics Probe

Implements FR-016b, FR-016c, FR-019–FR-023. Owner: `rooty-metrics`. Entities:
[data-model.md](../data-model.md) `MetricKind`, `MetricsSnapshot`, `Host.host_key_policy`.

## Invocation

```text
ssh -T -o BatchMode=yes -o StrictHostKeyChecking=yes -o ConnectTimeout=10 \
    <alias> sh -s  < probe.sh
```

- Env: `SSH_ASKPASS` and `SSH_ASKPASS_REQUIRE` are **unset** (FR-023).
- `-o StrictHostKeyChecking=yes` is added **only** when `Host.host_key_policy` is `Strict`;
  for `AcceptNew` or `Off` (rules in FR-016c) it is omitted so the probe behaves exactly like
  `ssh`. With `AcceptNew`, a changed key still yields `HostKeyChanged`.
- Overall time-out: 15 s, then the process is killed → `Unreachable`.
- Concurrency: at most `max_concurrent_probes` (default 8) at once.

## Script requirements

- POSIX `sh`; only `uname`, `cat`, `df`, `sleep`, `awk` (all present on standard Linux).
- Read-only: no writes, no temp files, no installs (FR-021).
- Total run time ≈ 1 s (two `/proc/stat` samples 1 s apart).

## Output (stdout, UTF-8, one `key=value` per line)

```text
rooty_probe=1
os=Linux
cpu_pct=12.5
mem_pct=63.0
disk_root_pct=41
load_1m=0.42
uptime_secs=864000
```

| Key | Type | Source |
|-----|------|--------|
| `rooty_probe` | int | format version; must be `1` |
| `os` | string | `uname -s` |
| `unsupported` | `1` | present instead of metric keys when `os != Linux` |
| `cpu_pct` | float 0–100 | Δ(non-idle)/Δ(total) from `/proc/stat` |
| `mem_pct` | float 0–100 | `1 − MemAvailable/MemTotal` from `/proc/meminfo` |
| `disk_root_pct` | int 0–100 | `df -P /` Capacity column |
| `load_1m` | float ≥ 0 | first field of `/proc/loadavg` |
| `uptime_secs` | int ≥ 0 | first field of `/proc/uptime`, truncated |

Unknown keys are ignored (forward compatibility). A missing or malformed metric key makes
only that metric absent; a missing `rooty_probe=1` line means `Unavailable`.

## Exit / stderr → ProbeState

| Condition | State |
|-----------|-------|
| exit 0, `rooty_probe=1`, no `unsupported` | `Ok` |
| exit 0 with `unsupported=1`, or invalid output | `Unavailable` |
| exit 255, stderr contains `Permission denied` | `AuthRequired` |
| exit 255, stderr contains `REMOTE HOST IDENTIFICATION HAS CHANGED` | `HostKeyChanged` (probes paused for host, spec FR-016b) |
| exit 255, stderr contains `Host key verification failed` (no change warning) | `HostKeyUntrusted` |
| exit 255 otherwise, or time-out | `Unreachable` (stderr's last line kept as reason; jump-host failures name the failing hop) |
