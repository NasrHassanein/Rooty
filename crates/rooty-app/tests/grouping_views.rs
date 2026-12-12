//! T112: group headers (flattening, collapse persistence, card layout, keyboard movement)
//! and the tag editor (validation, mixed-block warning) (FR-011, FR-013, FR-013b, FR-013c,
//! FR-014).
#![allow(clippy::unwrap_used)]

use rooty_app::group_header::{Entry, Item, Nav, entries, layout, navigate};
use rooty_app::tag_editor::{AddError, TagEditor};
use rooty_inventory::Inventory;
use rooty_inventory::grouping::{GroupKey, group};
use rooty_inventory::tag::all_tags;
use rooty_inventory::view_state::ViewState;
use rooty_settings::settings::{Grouping, ViewSettings};
use rooty_sshconfig::ConfigSet;
use rooty_sshconfig::include::LoadOptions;
use rooty_sshconfig::tags::TagNameError;

const CONFIG: &str = "\
Host a
  #rooty:tags web, prod
  HostName a.prod.example.com
Host b
  #rooty:tags Web
  HostName b.example.com
Host c
  HostName 10.0.0.1
Host m1 m2 *.lan
  HostName m1
";

fn inventory(text: &str) -> Inventory {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config"), text).unwrap();
    Inventory::from_config(&ConfigSet::load(&LoadOptions {
        root: dir.path().join("config"),
        ssh_dir: dir.path().to_owned(),
        home: dir.path().to_owned(),
    }))
}

fn view() -> ViewState {
    ViewState::from_settings(&ViewSettings::default())
}

fn flat(inv: &Inventory, mode: Grouping, view: &ViewState) -> Vec<Entry> {
    let shown: Vec<_> = inv.hosts.iter().collect();
    let ids: Vec<&str> = shown.iter().map(|h| h.id.as_str()).collect();
    entries(&group(inv, &shown, mode), &ids, view)
}

/// Compact form: `#label:count` for headers (`-` when collapsed), host index otherwise.
fn describe(es: &[Entry]) -> Vec<String> {
    es.iter()
        .map(|e| match e {
            Entry::Header(h) => format!(
                "{}{}:{}@{}",
                if h.collapsed { "-" } else { "#" },
                h.key.persisted(),
                h.count,
                h.depth
            ),
            Entry::Host { visible, depth } => format!("{visible}@{depth}"),
        })
        .collect()
}

#[test]
fn no_grouping_lists_every_host() {
    let inv = inventory(CONFIG);
    assert_eq!(
        describe(&flat(&inv, Grouping::None, &view())),
        ["0@0", "1@0", "2@0", "3@0"]
    );
}

#[test]
fn tag_groups_repeat_hosts_and_collapse() {
    let inv = inventory(CONFIG);
    let mut v = view();
    assert_eq!(
        describe(&flat(&inv, Grouping::Tags, &v)),
        [
            "#tag:prod:1@0",
            "0@1",
            "#tag:web:2@0",
            "0@1",
            "1@1",
            "#untagged:2@0",
            "2@1",
            "3@1"
        ]
    );
    assert!(v.toggle_group(&GroupKey::Tag("web".into())));
    assert_eq!(
        describe(&flat(&inv, Grouping::Tags, &v)),
        [
            "#tag:prod:1@0",
            "0@1",
            "-tag:web:2@0",
            "#untagged:2@0",
            "2@1",
            "3@1"
        ]
    );
}

#[test]
fn domain_groups_nest_and_collapse_with_their_children() {
    let inv = inventory(CONFIG);
    let mut v = view();
    assert_eq!(
        describe(&flat(&inv, Grouping::Domain, &v)),
        [
            "#domain:example.com:2@0",
            "1@1",
            "#domain:prod.example.com:1@1",
            "0@2",
            "#ip:1@0",
            "2@1",
            "#nodomain:1@0",
            "3@1"
        ]
    );
    v.toggle_group(&GroupKey::Domain("example.com".into()));
    assert_eq!(
        describe(&flat(&inv, Grouping::Domain, &v))[..2],
        ["-domain:example.com:2@0", "#ip:1@0"]
    );
}

#[test]
fn collapsed_groups_survive_a_restart_and_follow_tag_renames() {
    let mut v = view();
    v.toggle_group(&GroupKey::Tag("web".into()));
    v.toggle_group(&GroupKey::IpAddresses);
    let mut saved = ViewSettings::default();
    v.to_settings(&mut saved);
    let mut restored = ViewState::from_settings(&saved);
    assert!(restored.is_collapsed(&GroupKey::Tag("web".into())));
    assert!(restored.is_collapsed(&GroupKey::IpAddresses));
    restored.rename_tag("Web", Some("Frontend"));
    assert!(restored.is_collapsed(&GroupKey::Tag("frontend".into())));
    assert!(!restored.is_collapsed(&GroupKey::Tag("web".into())));
    restored.rename_tag("frontend", None);
    assert!(!restored.is_collapsed(&GroupKey::Tag("frontend".into())));
    assert!(restored.is_collapsed(&GroupKey::IpAddresses));
    assert!(
        !restored.toggle_group(&GroupKey::IpAddresses),
        "expanded again"
    );
}

#[test]
fn card_rows_break_at_headers_and_wrap() {
    let inv = inventory(CONFIG);
    let es = flat(&inv, Grouping::Tags, &view());
    let items = layout(&es, 1);
    assert_eq!(
        items,
        [
            Item::Header(0),
            Item::Cards(1..2),
            Item::Header(2),
            Item::Cards(3..4),
            Item::Cards(4..5),
            Item::Header(5),
            Item::Cards(6..7),
            Item::Cards(7..8),
        ]
    );
    assert_eq!(
        layout(&es, 4)[3..],
        [Item::Cards(3..5), Item::Header(5), Item::Cards(6..8)]
    );
}

#[test]
fn keyboard_moves_through_headers_and_columns() {
    let inv = inventory(CONFIG);
    let es = flat(&inv, Grouping::Tags, &view());
    let items = layout(&es, 4);
    let n = es.len();
    assert_eq!(navigate(&items, n, 4, Nav::Down), 5, "to the next header");
    assert_eq!(navigate(&items, n, 5, Nav::Down), 6);
    assert_eq!(navigate(&items, n, 7, Nav::Up), 5);
    assert_eq!(navigate(&items, n, 2, Nav::Down), 3);
    assert_eq!(navigate(&items, n, 6, Nav::Left), 5);
    assert_eq!(navigate(&items, n, 7, Nav::Right), 7);
    assert_eq!(navigate(&items, n, 3, Nav::End), 7);
    assert_eq!(navigate(&items, n, 3, Nav::Home), 0);
    let plain = flat(&inv, Grouping::None, &view());
    let rows = layout(&plain, 2);
    assert_eq!(navigate(&rows, 4, 1, Nav::Down), 3);
    assert_eq!(navigate(&rows, 4, 3, Nav::Down), 3);
}

#[test]
fn tag_editor_validates_and_reuses_known_spellings() {
    let inv = inventory(CONFIG);
    let known = all_tags(&inv.hosts);
    let mut e = TagEditor::new(inv.get("c").unwrap(), known);
    assert!(!e.changed());
    assert_eq!(e.add("  "), Err(AddError::Name(TagNameError::Empty)));
    assert_eq!(
        e.add(&"x".repeat(65)),
        Err(AddError::Name(TagNameError::TooLong))
    );
    e.add("WEB, db").unwrap();
    assert_eq!(
        e.tags,
        ["web", "db"],
        "known tags keep their config spelling"
    );
    assert_eq!(e.add("DB"), Err(AddError::Duplicate));
    assert_eq!(e.add("x, x"), Err(AddError::Duplicate));
    assert_eq!(e.tags, ["web", "db"], "nothing added on error");
    assert!(e.changed());
    assert_eq!(e.suggestions(""), ["prod"]);
    assert_eq!(e.suggestions("q"), Vec::<String>::new());
    e.remove(0);
    e.remove(9);
    assert_eq!(e.tags, ["db"]);
    assert_eq!(AddError::Duplicate.message_id(), "tag-error-duplicate");
}

#[test]
fn mixed_blocks_warn_before_their_first_tag() {
    let inv = inventory(CONFIG);
    let e = TagEditor::new(inv.get("m1").unwrap(), Vec::new());
    assert_eq!(e.mixed_block_warning().as_deref(), Some("m1, m2"));
    assert_eq!(
        TagEditor::new(inv.get("a").unwrap(), Vec::new()).mixed_block_warning(),
        None
    );
    let tagged = inventory("Host m1 *.lan\n  #rooty:tags x\n");
    assert_eq!(
        TagEditor::new(tagged.get("m1").unwrap(), Vec::new()).mixed_block_warning(),
        None,
        "only before the first tag write"
    );
}
