//! Per-host settings when an alias leaves the SSH config (FR-038, research R28).
//!
//! Per-host tables in `settings.toml` are marked `orphaned_since` when their alias is no
//! longer in the config. The mark is cleared if the alias returns, and entries orphaned for
//! more than [`ORPHAN_DAYS`] calendar days are deleted. Entries with a mark in the future
//! are kept (research R34). Saved credentials and connection history are not handled here:
//! credentials are never swept, and history has its own sweep (`history::History`).

use std::collections::BTreeSet;
use std::time::SystemTime;

use rooty_fsutil::time::{parse_rfc3339, rfc3339};

use crate::settings::AppSettings;

pub use crate::history::ORPHAN_DAYS;

const DAY_SECS: u64 = 86_400;

fn day(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / DAY_SECS)
}

/// Marks entries whose alias left the config and clears the mark on aliases that returned.
/// Returns whether anything changed.
pub fn sync(settings: &mut AppSettings, in_config: &dyn Fn(&str) -> bool, now: SystemTime) -> bool {
    let stamp = rfc3339(now);
    let mut changed = false;
    for (alias, h) in &mut settings.metrics.hosts {
        changed |= update_mark(&mut h.orphaned_since, in_config(alias), &stamp);
    }
    for (alias, h) in &mut settings.terminal.hosts {
        changed |= update_mark(&mut h.orphaned_since, in_config(alias), &stamp);
    }
    changed
}

fn update_mark(mark: &mut Option<String>, present: bool, stamp: &str) -> bool {
    match (present, mark.is_some()) {
        (true, true) => {
            *mark = None;
            true
        }
        (false, false) => {
            *mark = Some(stamp.to_owned());
            true
        }
        _ => false,
    }
}

fn expired(mark: Option<&str>, today: u64) -> bool {
    mark.and_then(parse_rfc3339)
        .is_some_and(|t| today.saturating_sub(day(t)) > ORPHAN_DAYS)
}

/// Deletes entries orphaned for more than [`ORPHAN_DAYS`] days. Returns whether anything
/// was removed.
pub fn sweep(settings: &mut AppSettings, now: SystemTime) -> bool {
    let today = day(now);
    let before = settings.metrics.hosts.len() + settings.terminal.hosts.len();
    settings
        .metrics
        .hosts
        .retain(|_, h| !expired(h.orphaned_since.as_deref(), today));
    settings
        .terminal
        .hosts
        .retain(|_, h| !expired(h.orphaned_since.as_deref(), today));
    settings.metrics.hosts.len() + settings.terminal.hosts.len() != before
}

/// Aliases removed from the config within the last [`ORPHAN_DAYS`] days that still have
/// per-host settings, sorted. `extra` adds aliases known from elsewhere (history).
#[must_use]
pub fn recently_removed(
    settings: &AppSettings,
    extra: &[String],
    in_config: &dyn Fn(&str) -> bool,
    now: SystemTime,
) -> Vec<String> {
    let today = day(now);
    let marked = settings
        .metrics
        .hosts
        .iter()
        .map(|(a, h)| (a, h.orphaned_since.as_deref()))
        .chain(
            settings
                .terminal
                .hosts
                .iter()
                .map(|(a, h)| (a, h.orphaned_since.as_deref())),
        )
        .filter(|(_, m)| m.is_some() && !expired(*m, today))
        .map(|(a, _)| a.clone());
    let all: BTreeSet<String> = marked
        .chain(extra.iter().cloned())
        .filter(|a| !in_config(a))
        .collect();
    all.into_iter().collect()
}

/// "Copy settings from…": copies every per-host setting of `from` onto `to` (metrics
/// overrides, threshold overrides, appearance profile, clipboard and paste choices).
/// Connection history and saved credentials are never copied. The source is left alone and
/// expires on its own. Returns whether `from` had anything to copy.
pub fn copy_settings(settings: &mut AppSettings, from: &str, to: &str) -> bool {
    let mut copied = false;
    if let Some(m) = settings.metrics.hosts.get(from).cloned() {
        let mut m = m;
        m.orphaned_since = None;
        settings.metrics.hosts.insert(to.to_owned(), m);
        copied = true;
    }
    if let Some(t) = settings.terminal.hosts.get(from).cloned() {
        let mut t = t;
        t.orphaned_since = None;
        settings.terminal.hosts.insert(to.to_owned(), t);
        copied = true;
    }
    copied
}
