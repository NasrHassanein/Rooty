//! Release-gate performance harness (T159, spec "Measurement rule": the 95th percentile of
//! at least 20 runs, all release-gating).
//!
//! It measures what can be timed without a window: reading and resolving a config
//! (SC-001, the part before drawing), regrouping and re-sorting (SC-004), and search per
//! keystroke (SC-010), each at 1,000 hosts, and again at 5,000 hosts against three times the
//! target (SC-014). Figures that need the running app are listed as not measured; see
//! `tests/perf/README.md`.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use rooty_inventory::Inventory;
use rooty_inventory::grouping::group;
use rooty_inventory::search::SearchIndex;
use rooty_inventory::sort::{SortInputs, sort_hosts};
use rooty_settings::settings::{Grouping, SortKey};
use rooty_sshconfig::ConfigSet;
use rooty_sshconfig::include::LoadOptions;

/// Runs per figure; the rule asks for at least 20.
const RUNS: usize = 20;

/// Typed one character at a time.
const QUERY: &str = "web-p";

struct Target {
    name: &'static str,
    spec: &'static str,
    limit: Duration,
}

const LOAD: Target = Target {
    name: "read and resolve the config",
    spec: "SC-001 (before drawing)",
    limit: Duration::from_secs(3),
};
const REGROUP: Target = Target {
    name: "regroup and re-sort",
    spec: "SC-004",
    limit: Duration::from_secs(1),
};
const SEARCH: Target = Target {
    name: "search, per keystroke",
    spec: "SC-010",
    limit: Duration::from_millis(50),
};

/// A config of `n` hosts across several domains, tags and a wildcard default.
fn config_text(n: usize) -> String {
    let mut out = String::from("Host *\n  ServerAliveInterval 30\n\n");
    for i in 0..n {
        let role = ["web", "db", "cache", "batch"][i % 4];
        let domain = format!("site{}.example.com", i % 40);
        // Writing to a String cannot fail.
        let _ = writeln!(out, "Host {role}-prod-{i}");
        let _ = writeln!(out, "  HostName {role}{i}.{domain}\n  User deploy");
        if i % 3 != 0 {
            let _ = writeln!(out, "  #rooty:tags {role},zone{}", i % 7);
        }
        out.push('\n');
    }
    out
}

fn percentile95(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    let rank = (samples.len() * 95).div_ceil(100).max(1);
    samples[rank - 1]
}

fn time(mut f: impl FnMut()) -> Duration {
    let start = Instant::now();
    f();
    start.elapsed()
}

fn runs(mut f: impl FnMut()) -> Duration {
    percentile95((0..RUNS).map(|_| time(&mut f)).collect())
}

struct Row {
    hosts: usize,
    target: &'static Target,
    p95: Duration,
    limit: Duration,
}

impl Row {
    fn passed(&self) -> bool {
        self.p95 <= self.limit
    }
}

fn measure(hosts: usize, factor: u32, dir: &Path) -> std::io::Result<Vec<Row>> {
    let path = dir.join(format!("config-{hosts}"));
    fs::write(&path, config_text(hosts))?;
    let options = LoadOptions {
        root: path,
        ssh_dir: dir.to_owned(),
        home: dir.to_owned(),
    };
    let mut rows = Vec::new();

    let load = runs(|| {
        let set = ConfigSet::load(&options);
        std::hint::black_box(Inventory::from_config(&set));
    });
    rows.push(Row {
        hosts,
        target: &LOAD,
        p95: load,
        limit: LOAD.limit * factor,
    });

    let set = ConfigSet::load(&options);
    let inventory = Inventory::from_config(&set);
    let shown: Vec<&_> = inventory.hosts.iter().collect();
    let regroup = runs(|| {
        for mode in [Grouping::Tags, Grouping::Domain] {
            std::hint::black_box(group(&inventory, &shown, mode));
        }
        let mut order: Vec<usize> = (0..inventory.hosts.len()).collect();
        sort_hosts(
            &inventory.hosts,
            &mut order,
            SortKey::Hostname,
            false,
            &SortInputs::none(),
        );
        std::hint::black_box(order);
    });
    rows.push(Row {
        hosts,
        target: &REGROUP,
        p95: regroup,
        limit: REGROUP.limit * factor,
    });

    // The slowest keystroke of the query, with the index already built.
    let mut index = SearchIndex::new(&inventory.hosts);
    let worst = (1..=QUERY.len())
        .map(|n| {
            runs(|| {
                std::hint::black_box(index.search(&QUERY[..n], |_| None));
            })
        })
        .max()
        .unwrap_or_default();
    rows.push(Row {
        hosts,
        target: &SEARCH,
        p95: worst,
        limit: SEARCH.limit * factor,
    });
    Ok(rows)
}

fn scratch_dir() -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("rooty-perf-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn measure_all() -> std::io::Result<Vec<Row>> {
    let dir = scratch_dir()?;
    let rows = measure(1_000, 1, &dir).and_then(|mut rows| {
        rows.extend(measure(5_000, 3, &dir)?);
        Ok(rows)
    });
    let _ = fs::remove_dir_all(&dir);
    rows
}

/// `cargo xtask perf`: prints the table and fails if any figure misses its limit.
pub fn run() -> ExitCode {
    let rows = match measure_all() {
        Ok(rows) => rows,
        Err(e) => {
            eprintln!("cannot run the harness: {e}");
            return ExitCode::FAILURE;
        }
    };

    println!("p95 over {RUNS} runs (a debug build is slower; use --release for the gate)\n");
    println!(
        "{:<28} {:<24} {:>6} {:>10} {:>10}  result",
        "figure", "spec", "hosts", "p95", "limit"
    );
    for r in &rows {
        println!(
            "{:<28} {:<24} {:>6} {:>8.1}ms {:>8.1}ms  {}",
            r.target.name,
            r.target.spec,
            r.hosts,
            r.p95.as_secs_f64() * 1000.0,
            r.limit.as_secs_f64() * 1000.0,
            if r.passed() { "ok" } else { "FAILED" },
        );
    }
    println!(
        "\nnot measured here (they need the running app): SC-001 first window, SC-003, SC-005, \
         SC-011, SC-012, SC-013 and the switcher time in SC-010 — see tests/perf/README.md"
    );
    if rows.iter().all(Row::passed) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
