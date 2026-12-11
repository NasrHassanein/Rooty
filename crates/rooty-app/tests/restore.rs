//! Tab restore (FR-017d): the layout survives a restart; the offer lists hosts to reopen and
//! those skipped because they left the config; "never" means no offer.
#![allow(clippy::unwrap_used)]

use std::time::SystemTime;

use rooty_app::i18n::I18n;
use rooty_app::restore::{LayoutStore, offer, offer_lines};
use rooty_settings::settings::RestoreTabs;
use rooty_settings::tab_layout::{OpenTab, TabLayout};

fn open(hosts: &[&str]) -> Vec<OpenTab> {
    hosts
        .iter()
        .map(|h| OpenTab {
            host: (*h).into(),
            host_in_config: true,
        })
        .collect()
}

#[test]
fn the_layout_survives_a_restart() {
    let d = tempfile::tempdir().unwrap();
    let now = SystemTime::now();
    let (store, empty) = LayoutStore::load(d.path(), now);
    assert_eq!(empty.tabs, Vec::<String>::new());
    store.save(&TabLayout::from_open(
        &open(&["web1", "db1", "old"]),
        1,
        now,
    ));
    let (_, back) = LayoutStore::load(d.path(), now);
    assert_eq!(back.tabs, ["web1", "db1", "old"]);
    assert_eq!(back.active_index, 1);
}

#[test]
fn the_offer_lists_reopened_and_skipped_hosts() {
    let i = I18n::new(Some("en-US")).unwrap();
    let layout = TabLayout::from_open(&open(&["web1", "old", "db1"]), 0, SystemTime::now());
    let plan = offer(&layout, RestoreTabs::Ask, &|h| h != "old").unwrap();
    assert_eq!(plan.reopen, ["web1", "db1"]);
    assert_eq!(
        offer_lines(&plan, &i),
        [
            "Connect to these 2 hosts again: web1, db1.",
            "Not reopened because they are no longer in your SSH config: old.",
        ]
    );
    assert_eq!(offer(&layout, RestoreTabs::Never, &|_| true), None);
    let none = TabLayout::from_open(&[], 0, SystemTime::now());
    assert_eq!(offer(&none, RestoreTabs::Ask, &|_| true), None);
}
