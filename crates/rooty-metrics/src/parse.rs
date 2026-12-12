//! Probe output parsing (contracts/metrics-probe.md): one `key=value` per line.

use std::collections::BTreeMap;

use crate::registry::{Fields, MetricKind, REGISTRY};

/// What a probe printed.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parsed {
    /// `uname -s` of the remote host.
    pub os: Option<String>,
    /// The host is not Linux: no metrics (`unsupported=1`).
    pub unsupported: bool,
    /// Metrics that were present and valid.
    pub values: BTreeMap<MetricKind, f64>,
}

/// Parses probe output. `None` when the `rooty_probe=1` line is missing: the output is not a
/// probe's at all. Unknown keys are ignored and a malformed metric only drops that metric.
#[must_use]
pub fn parse(stdout: &str) -> Option<Parsed> {
    let mut fields = Fields::new();
    for line in stdout.lines() {
        if let Some((k, v)) = line.trim().split_once('=') {
            // The first occurrence wins.
            fields.entry(k.trim()).or_insert(v);
        }
    }
    if fields.get("rooty_probe").map(|v| v.trim()) != Some("1") {
        return None;
    }
    let unsupported = fields.get("unsupported").map(|v| v.trim()) == Some("1");
    let values = if unsupported {
        BTreeMap::new()
    } else {
        REGISTRY
            .iter()
            .filter_map(|k| k.parse(&fields).map(|v| (*k, v)))
            .collect()
    };
    Some(Parsed {
        os: fields.get("os").map(|v| v.trim().to_owned()),
        unsupported,
        values,
    })
}
