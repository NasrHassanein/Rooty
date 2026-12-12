//! Grouped overview rows (FR-011, FR-014; data-model.md `ViewState.collapsed_groups`): the
//! groups flattened into headers and host entries, laid out in card rows, and keyboard
//! movement over them. The GPUI parts are in [`crate::views::group_header`].

use std::collections::HashMap;
use std::ops::Range;

use rooty_inventory::grouping::{GroupKey, GroupNode};
use rooty_inventory::view_state::ViewState;

use crate::i18n::I18n;

/// A group header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderRow {
    /// The group.
    pub key: GroupKey,
    /// Tag name or domain; empty when the label comes from `key.label_id()`.
    pub label: String,
    /// Hosts in the group and its sub-groups.
    pub count: usize,
    /// Nesting level (0 = top).
    pub depth: usize,
    /// Its hosts are hidden.
    pub collapsed: bool,
}

impl HeaderRow {
    /// The text shown: the tag or domain, or the localized name of a special group.
    #[must_use]
    pub fn title(&self, i18n: &I18n) -> String {
        self.key
            .label_id()
            .map_or_else(|| self.label.clone(), |id| i18n.tr(id, &[]))
    }

    /// What a screen reader says: name, host count and state.
    #[must_use]
    pub fn spoken(&self, i18n: &I18n) -> String {
        i18n.tr_text(
            if self.collapsed {
                "group-header-collapsed"
            } else {
                "group-header-expanded"
            },
            &[
                ("name", self.title(i18n)),
                ("count", self.count.to_string()),
            ],
        )
    }
}

/// One entry of the overview in display order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A group header.
    Header(HeaderRow),
    /// A host (index into the visible hosts). With tag grouping a host may appear in
    /// several groups.
    Host {
        /// Index into the visible hosts.
        visible: usize,
        /// Nesting level of its group (0 without grouping).
        depth: usize,
    },
}

/// Flattens `groups` (empty = no grouping: every visible host in order). `visible_ids` are
/// the visible hosts' ids in display order. Collapsed groups show only their header.
#[must_use]
pub fn entries(groups: &[GroupNode], visible_ids: &[&str], view: &ViewState) -> Vec<Entry> {
    if groups.is_empty() {
        return (0..visible_ids.len())
            .map(|visible| Entry::Host { visible, depth: 0 })
            .collect();
    }
    let index: HashMap<&str, usize> = visible_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, i))
        .collect();
    let mut out = Vec::new();
    for g in groups {
        push_group(g, 0, &index, view, &mut out);
    }
    out
}

fn push_group(
    g: &GroupNode,
    depth: usize,
    index: &HashMap<&str, usize>,
    view: &ViewState,
    out: &mut Vec<Entry>,
) {
    let collapsed = view.is_collapsed(&g.key);
    out.push(Entry::Header(HeaderRow {
        key: g.key.clone(),
        label: g.label.clone(),
        count: g.host_count(),
        depth,
        collapsed,
    }));
    if collapsed {
        return;
    }
    out.extend(
        g.hosts
            .iter()
            .filter_map(|id| index.get(id.as_str()))
            .map(|&visible| Entry::Host {
                visible,
                depth: depth + 1,
            }),
    );
    for c in &g.children {
        push_group(c, depth + 1, index, view, out);
    }
}

/// One drawn row of the card view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// The header at this entry index.
    Header(usize),
    /// Host entries drawn side by side.
    Cards(Range<usize>),
}

/// Lays entries out in card rows of at most `per_row` cards; each header gets its own row
/// and starts a new card row.
#[must_use]
pub fn layout(entries: &[Entry], per_row: usize) -> Vec<Item> {
    let per_row = per_row.max(1);
    let mut items = Vec::new();
    let mut run: Option<usize> = None;
    let flush = |items: &mut Vec<Item>, start: usize, end: usize| {
        let mut s = start;
        while s < end {
            let e = (s + per_row).min(end);
            items.push(Item::Cards(s..e));
            s = e;
        }
    };
    for (i, e) in entries.iter().enumerate() {
        match e {
            Entry::Header(_) => {
                if let Some(start) = run.take() {
                    flush(&mut items, start, i);
                }
                items.push(Item::Header(i));
            }
            Entry::Host { .. } => {
                run.get_or_insert(i);
            }
        }
    }
    if let Some(start) = run {
        flush(&mut items, start, entries.len());
    }
    items
}

/// The item that draws entry `entry`.
#[must_use]
pub fn item_of(items: &[Item], entry: usize) -> Option<usize> {
    items.iter().position(|it| match it {
        Item::Header(i) => *i == entry,
        Item::Cards(r) => r.contains(&entry),
    })
}

/// A movement key in the card view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    /// Previous entry.
    Left,
    /// Next entry.
    Right,
    /// Same column in the row above (or the header above).
    Up,
    /// Same column in the row below (or the header below).
    Down,
    /// First entry.
    Home,
    /// Last entry.
    End,
}

/// The entry selected after `nav` from `selected`.
#[must_use]
pub fn navigate(items: &[Item], count: usize, selected: usize, nav: Nav) -> usize {
    if count == 0 {
        return 0;
    }
    let selected = selected.min(count - 1);
    match nav {
        Nav::Left => selected.saturating_sub(1),
        Nav::Right => (selected + 1).min(count - 1),
        Nav::Home => 0,
        Nav::End => count - 1,
        Nav::Up | Nav::Down => {
            let Some(at) = item_of(items, selected) else {
                return selected;
            };
            let column = match &items[at] {
                Item::Cards(r) => selected - r.start,
                Item::Header(_) => 0,
            };
            let target = if nav == Nav::Up {
                at.checked_sub(1)
            } else {
                Some(at + 1).filter(|t| *t < items.len())
            };
            match target.map(|t| &items[t]) {
                Some(Item::Header(i)) => *i,
                Some(Item::Cards(r)) => (r.start + column).min(r.end - 1),
                None => selected,
            }
        }
    }
}
