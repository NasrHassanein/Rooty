//! Grouping hosts by tag or by domain (FR-011, FR-012; data-model.md `GroupNode.key`,
//! `GroupNode.label`, `GroupNode.children`, `GroupNode.hosts`).
//!
//! Groups are derived from the hosts currently shown and are never saved; only the keys of
//! collapsed groups are (FR-014), in the form returned by [`GroupKey::persisted`].

use std::collections::BTreeMap;
use std::net::IpAddr;

use rooty_settings::settings::Grouping;

use crate::host::{Host, Inventory};
use crate::tag::all_tags;

/// Which group a node is.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GroupKey {
    /// Hosts with this tag key.
    Tag(String),
    /// Hosts without tags.
    Untagged,
    /// A registrable domain or one of its sub-domains (fully qualified, lower case).
    Domain(String),
    /// Hosts whose name is an IP address.
    IpAddresses,
    /// Hosts whose name has a single label.
    NoDomain,
}

impl GroupKey {
    /// The saved form: `tag:<key>`, `untagged`, `domain:<fqdn>`, `ip` or `nodomain`.
    #[must_use]
    pub fn persisted(&self) -> String {
        match self {
            Self::Tag(k) => format!("tag:{k}"),
            Self::Untagged => "untagged".to_owned(),
            Self::Domain(d) => format!("domain:{d}"),
            Self::IpAddresses => "ip".to_owned(),
            Self::NoDomain => "nodomain".to_owned(),
        }
    }

    /// Reads the saved form.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        if let Some(k) = s.strip_prefix("tag:") {
            return Some(Self::Tag(k.to_owned()));
        }
        if let Some(d) = s.strip_prefix("domain:") {
            return Some(Self::Domain(d.to_owned()));
        }
        match s {
            "untagged" => Some(Self::Untagged),
            "ip" => Some(Self::IpAddresses),
            "nodomain" => Some(Self::NoDomain),
            _ => None,
        }
    }

    /// Fluent id of the label of a group with no name of its own.
    #[must_use]
    pub fn label_id(&self) -> Option<&'static str> {
        match self {
            Self::Untagged => Some("group-untagged"),
            Self::IpAddresses => Some("group-ip-addresses"),
            Self::NoDomain => Some("group-no-domain"),
            Self::Tag(_) | Self::Domain(_) => None,
        }
    }
}

/// One group, possibly with sub-groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupNode {
    /// Identity.
    pub key: GroupKey,
    /// Tag name or domain; empty for groups named by [`GroupKey::label_id`].
    pub label: String,
    /// Sub-domains (domain grouping only), alphabetical.
    pub children: Vec<GroupNode>,
    /// Host ids directly in this group, in the order shown.
    pub hosts: Vec<String>,
}

impl GroupNode {
    fn new(key: GroupKey, label: String) -> Self {
        Self {
            key,
            label,
            children: Vec::new(),
            hosts: Vec::new(),
        }
    }

    /// Hosts in this group and all sub-groups.
    #[must_use]
    pub fn host_count(&self) -> usize {
        self.hosts.len() + self.children.iter().map(Self::host_count).sum::<usize>()
    }
}

/// Where a host name goes in domain grouping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainPlace {
    /// Nested domain path: registrable domain first, down to the parent of the host's own
    /// label.
    Domain(Vec<String>),
    /// An IPv4 or IPv6 address.
    IpAddress,
    /// A single-label name.
    NoDomain,
}

/// Private-use endings that the spec treats as unlisted although the Public Suffix List
/// has them (FR-012 names `.home.arpa`).
const PRIVATE_SUFFIXES: [&str; 1] = ["home.arpa"];

/// Where `hostname` goes (FR-012). The registrable domain comes from the Public Suffix
/// List; for an ending not on the list the last label is the suffix, so names with three
/// or more labels group under their last two labels and two-label names under their last.
#[must_use]
pub fn domain_place(hostname: &str) -> DomainPlace {
    let trimmed = hostname.trim().trim_end_matches('.');
    let bare = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);
    let no_zone = bare.split_once('%').map_or(bare, |(a, _)| a);
    if no_zone.parse::<IpAddr>().is_ok() {
        return DomainPlace::IpAddress;
    }
    let name = trimmed.to_lowercase();
    let labels: Vec<&str> = name.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|l| l.is_empty()) {
        return DomainPlace::NoDomain;
    }
    let private = PRIVATE_SUFFIXES
        .iter()
        .any(|p| name.ends_with(&format!(".{p}")));
    let known = !private && psl::suffix(name.as_bytes()).is_some_and(|s| s.is_known());
    let registrable_labels = if known {
        psl::domain_str(&name).map_or(labels.len(), |d| d.split('.').count())
    } else if labels.len() >= 3 {
        2
    } else {
        1
    };
    // From the registrable domain down to the parent of the host's own label.
    let deepest = (labels.len() - 1).max(registrable_labels);
    let path = (registrable_labels..=deepest)
        .map(|n| labels[labels.len() - n..].join("."))
        .collect();
    DomainPlace::Domain(path)
}

/// The persisted keys of every group `host` belongs to, most specific first: its domain
/// groups from the deepest sub-domain up to the registrable domain (or `ip` / `nodomain`),
/// then its tag groups in tag order. Settings that follow groups (metrics) resolve in this
/// order (data-model.md `MetricsSetting`).
#[must_use]
pub fn host_group_keys(host: &Host) -> Vec<String> {
    let mut keys: Vec<String> = match domain_place(&host.effective.hostname) {
        DomainPlace::Domain(path) => path
            .into_iter()
            .rev()
            .map(|d| GroupKey::Domain(d).persisted())
            .collect(),
        DomainPlace::IpAddress => vec![GroupKey::IpAddresses.persisted()],
        DomainPlace::NoDomain => vec![GroupKey::NoDomain.persisted()],
    };
    keys.extend(
        host.tags
            .iter()
            .map(|t| GroupKey::Tag(t.key.clone()).persisted()),
    );
    keys
}

/// Groups `shown` (hosts of `inventory`, in display order). Tag labels use the spelling
/// first seen in config order. Empty groups are left out. [`Grouping::None`] gives no
/// groups.
#[must_use]
pub fn group(inventory: &Inventory, shown: &[&Host], mode: Grouping) -> Vec<GroupNode> {
    match mode {
        Grouping::None => Vec::new(),
        Grouping::Tags => by_tag(inventory, shown),
        Grouping::Domain => by_domain(shown),
    }
}

fn by_tag(inventory: &Inventory, shown: &[&Host]) -> Vec<GroupNode> {
    let mut tags = all_tags(&inventory.hosts);
    tags.sort_by(|a, b| a.key.cmp(&b.key));
    let mut groups: Vec<GroupNode> = tags
        .into_iter()
        .map(|t| GroupNode::new(GroupKey::Tag(t.key), t.name))
        .collect();
    let mut untagged = GroupNode::new(GroupKey::Untagged, String::new());
    for h in shown {
        if h.tags.is_empty() {
            untagged.hosts.push(h.id.clone());
        }
        for t in &h.tags {
            if let Some(g) = groups
                .iter_mut()
                .find(|g| matches!(&g.key, GroupKey::Tag(k) if *k == t.key))
            {
                g.hosts.push(h.id.clone());
            }
        }
    }
    groups.push(untagged);
    groups.retain(|g| !g.hosts.is_empty());
    groups
}

/// A domain tree under construction, keyed by fqdn so children come out alphabetical.
#[derive(Default)]
struct Tree {
    hosts: Vec<String>,
    children: BTreeMap<String, Tree>,
}

impl Tree {
    fn insert(&mut self, path: &[String], id: &str) {
        match path.split_first() {
            None => self.hosts.push(id.to_owned()),
            Some((first, rest)) => self
                .children
                .entry(first.clone())
                .or_default()
                .insert(rest, id),
        }
    }

    fn into_nodes(self) -> Vec<GroupNode> {
        self.children
            .into_iter()
            .map(|(fqdn, Self { hosts, children })| GroupNode {
                key: GroupKey::Domain(fqdn.clone()),
                label: fqdn,
                hosts,
                children: Self {
                    hosts: Vec::new(),
                    children,
                }
                .into_nodes(),
            })
            .collect()
    }
}

fn by_domain(shown: &[&Host]) -> Vec<GroupNode> {
    let mut tree = Tree::default();
    let mut ip = GroupNode::new(GroupKey::IpAddresses, String::new());
    let mut none = GroupNode::new(GroupKey::NoDomain, String::new());
    for h in shown {
        match domain_place(&h.effective.hostname) {
            DomainPlace::Domain(path) => tree.insert(&path, &h.id),
            DomainPlace::IpAddress => ip.hosts.push(h.id.clone()),
            DomainPlace::NoDomain => none.hosts.push(h.id.clone()),
        }
    }
    let mut out = tree.into_nodes();
    out.extend([ip, none].into_iter().filter(|g| !g.hosts.is_empty()));
    out
}
