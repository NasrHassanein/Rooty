//! Tags on hosts (data-model.md `Tag.name`, `Tag.key`; FR-013).

use crate::host::Host;

/// A tag: display name plus the lower-case key used for equality, grouping and persisted
/// keys (`tag:<key>`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Tag {
    /// As first written.
    pub name: String,
    /// Lower-case name.
    pub key: String,
}

impl Tag {
    /// A tag from its display name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            key: key_of(name),
        }
    }
}

/// The key of a tag name: its lower-case form.
#[must_use]
pub fn key_of(name: &str) -> String {
    name.to_lowercase()
}

/// Every tag used by `hosts`, once per key, with the spelling seen first in `hosts` order.
#[must_use]
pub fn all_tags<'a>(hosts: impl IntoIterator<Item = &'a Host>) -> Vec<Tag> {
    let mut out: Vec<Tag> = Vec::new();
    for t in hosts.into_iter().flat_map(|h| &h.tags) {
        if !out.iter().any(|x| x.key == t.key) {
            out.push(t.clone());
        }
    }
    out
}

/// Persisted key of a tag group (`tag:<key>`), used for collapsed groups and metrics
/// overrides.
#[must_use]
pub fn persisted_key(key: &str) -> String {
    format!("tag:{key}")
}

/// Renames (or, with `to = None`, drops) the persisted key of tag `from` in `keys`, keeping
/// the order and not creating duplicates (FR-013b).
pub fn rename_persisted(keys: &mut Vec<String>, from: &str, to: Option<&str>) {
    let old = persisted_key(&key_of(from));
    let new = to.map(|t| persisted_key(&key_of(t)));
    let mut out: Vec<String> = Vec::with_capacity(keys.len());
    for k in keys.drain(..) {
        let k = if k == old {
            match &new {
                Some(n) => n.clone(),
                None => continue,
            }
        } else {
            k
        };
        if !out.contains(&k) {
            out.push(k);
        }
    }
    *keys = out;
}
