//! T057: search per keystroke and grouping switch at 1,000 and 5,000 hosts
//! (SC-004, SC-010, SC-014; target < 10 ms per keystroke at 1,000 hosts).
#![allow(missing_docs, clippy::unwrap_used)]

use std::fmt::Write as _;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use rooty_inventory::Inventory;
use rooty_inventory::search::SearchIndex;
use rooty_inventory::sort::{SortInputs, sort_hosts};
use rooty_settings::settings::SortKey;
use rooty_sshconfig::ConfigSet;
use rooty_sshconfig::include::LoadOptions;

fn inventory(n: usize) -> Inventory {
    let envs = ["prod", "staging", "dev", "qa"];
    let roles = ["web", "db", "api", "cache", "queue", "worker"];
    let mut text = String::new();
    for i in 1..=n {
        let (env, role) = (envs[i % 4], roles[i % 6]);
        let _ = write!(
            text,
            "Host {role}-{env}-{i:04}\n    #rooty:tags {env}, {role}\n    HostName {role}{i:04}.{env}.example.com\n"
        );
    }
    text.push_str("Host *\n    User deploy\n");
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config"), text).unwrap();
    let set = ConfigSet::load(&LoadOptions {
        root: dir.path().join("config"),
        ssh_dir: dir.path().into(),
        home: dir.path().into(),
    });
    Inventory::from_config(&set)
}

fn bench(c: &mut Criterion) {
    for n in [1_000, 5_000] {
        let inv = inventory(n);
        let mut index = SearchIndex::new(&inv.hosts);
        c.bench_with_input(BenchmarkId::new("search_keystroke", n), &n, |b, _| {
            b.iter(|| index.search("wb prd 12", |_| None));
        });
        c.bench_with_input(BenchmarkId::new("sort_by_hostname", n), &n, |b, _| {
            b.iter(|| {
                let mut order: Vec<usize> = (0..inv.hosts.len()).collect();
                sort_hosts(
                    &inv.hosts,
                    &mut order,
                    SortKey::Hostname,
                    false,
                    &SortInputs::none(),
                );
                order
            });
        });
        c.bench_with_input(BenchmarkId::new("build_inventory", n), &n, |b, &n| {
            b.iter(|| inventory(n));
        });
    }
}

criterion_group!(benches, bench);
criterion_main!(benches);
