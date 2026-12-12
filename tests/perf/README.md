# Performance gate

`cargo xtask perf` (run it with `--release`) times, at 1,000 hosts and again at 5,000 hosts
against three times the target (SC-014), the 95th percentile of 20 runs of:

| Figure | Spec | Limit at 1,000 hosts |
|--------|------|----------------------|
| Read and resolve the config | SC-001, before drawing | 3 s |
| Regroup (tags, domain) and re-sort | SC-004 | 1 s |
| Search, slowest keystroke | SC-010 | 50 ms |

It exits non-zero if any figure misses its limit.

## Not measured yet

These need the running app and a reference machine, and nothing here measures them:

- SC-001 time to the first window, SC-004 including drawing, and the quick switcher's 150 ms
  in SC-010.
- **SC-003**: the scripted keyboard run (open the switcher, type at most four characters,
  press Enter, time until the new tab shows `ROOTY-PROMPT>` from the reference test server;
  research R35).
- SC-005 (value freshness), SC-011 (16 ms typed-character latency, 60 fps scrolling),
  SC-012 (memory), SC-013 (idle CPU in the tray).

Until they exist, the release gate cannot be called passed (T159 stays open).
