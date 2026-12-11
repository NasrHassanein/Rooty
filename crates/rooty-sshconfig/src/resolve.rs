//! Effective settings for one alias, by OpenSSH's "first obtained value wins" rule, and the
//! host-key policy they imply (data-model.md `Host.effective`; FR-004, FR-016c).

use std::collections::HashMap;

use crate::include::{Block, BlockKind, ConfigSet, LineRef};
use crate::parser::LineKind;
use crate::pattern::{host_patterns_match, is_wildcard, pattern_list_match};

/// Settings Rooty shows and uses.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EffectiveSettings {
    /// Target host name (`HostName`, `%h` expanded); the alias when unset.
    pub hostname: String,
    /// `User`; `None` means the OS user.
    pub user: Option<String>,
    /// `Port` (default 22).
    pub port: u16,
    /// `ProxyJump` hops.
    pub proxy_jump: Vec<String>,
    /// A `ProxyCommand` is set.
    pub proxy_command: bool,
    /// Every `IdentityFile`, in order.
    pub identity_files: Vec<String>,
    /// `StrictHostKeyChecking`, lower case.
    pub strict_host_key_checking: Option<String>,
    /// `UserKnownHostsFile` entries.
    pub user_known_hosts_files: Vec<String>,
    /// `KnownHostsCommand`.
    pub known_hosts_command: Option<String>,
    /// `ServerAliveInterval` in seconds.
    pub server_alive_interval: Option<u32>,
}

/// How the host's own config treats host keys (FR-016c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKeyPolicy {
    /// OpenSSH default: unknown keys are asked about, changed keys refused.
    Strict,
    /// "New keys accepted automatically".
    AcceptNew,
    /// "Host key checking off".
    Off,
}

/// Result of [`ConfigSet::resolve`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// The settings.
    pub effective: EffectiveSettings,
    /// A `Match` block could apply; some settings are decided at connect time.
    pub match_dependent: bool,
    /// Where each value came from: lower-case keyword and line.
    pub origins: Vec<(String, LineRef)>,
}

impl Resolved {
    /// The host-key policy of these settings.
    #[must_use]
    pub fn host_key_policy(&self) -> HostKeyPolicy {
        host_key_policy(&self.effective)
    }
}

/// Derives the policy exactly as FR-016c lists; no other setting gives a marker.
#[must_use]
pub fn host_key_policy(e: &EffectiveSettings) -> HostKeyPolicy {
    let null_only = !e.user_known_hosts_files.is_empty()
        && e.user_known_hosts_files
            .iter()
            .all(|f| f == "/dev/null" || f.eq_ignore_ascii_case("NUL"));
    let shkc = e.strict_host_key_checking.as_deref();
    // FR-016c also lists `KnownHostsCommand` with `UserKnownHostsFile /dev/null`; the
    // "/dev/null only" rule already covers it.
    if matches!(shkc, Some("no" | "off")) || null_only {
        HostKeyPolicy::Off
    } else if shkc == Some("accept-new") {
        HostKeyPolicy::AcceptNew
    } else {
        HostKeyPolicy::Strict
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Applies {
    No,
    Yes,
    Maybe,
}

/// Whether a `Match` line can apply, deciding only `all`, `host` and `originalhost`.
fn match_applies(criteria: &[String], alias: &str, hostname: &str) -> Applies {
    let mut maybe = false;
    let mut i = 0;
    while i < criteria.len() {
        let word = criteria[i].to_lowercase();
        let (negated, name) = word
            .strip_prefix('!')
            .map_or((false, word.as_str()), |n| (true, n));
        i += 1;
        let decided = match name {
            "all" => Some(true),
            "canonical" | "final" => None,
            _ => {
                let Some(arg) = criteria.get(i) else {
                    return Applies::No;
                };
                i += 1;
                match name {
                    "host" => Some(pattern_list_match(arg, hostname)),
                    "originalhost" => Some(pattern_list_match(arg, alias)),
                    _ => None,
                }
            }
        };
        match decided {
            Some(v) if v == negated => return Applies::No,
            Some(_) => {}
            None => maybe = true,
        }
    }
    if maybe { Applies::Maybe } else { Applies::Yes }
}

impl ConfigSet {
    fn block_applies(&self, block: &Block, alias: &str, hostname: &str) -> Applies {
        let own = match &block.kind {
            BlockKind::Global => Applies::Yes,
            BlockKind::Host { patterns } => {
                if host_patterns_match(patterns, alias) {
                    Applies::Yes
                } else {
                    Applies::No
                }
            }
            BlockKind::Match { criteria } => match_applies(criteria, alias, hostname),
        };
        match (own, block.guard) {
            (Applies::No, _) | (_, None) => own,
            (_, Some(g)) => match (own, self.block_applies(&self.blocks[g], alias, hostname)) {
                (_, Applies::No) => Applies::No,
                (Applies::Yes, Applies::Yes) => Applies::Yes,
                _ => Applies::Maybe,
            },
        }
    }

    /// Effective settings for `alias`. `Match` blocks that can only be decided at connect
    /// time are not applied; they set `match_dependent`. To resolve many aliases, build a
    /// [`Resolver`] once.
    #[must_use]
    pub fn resolve(&self, alias: &str) -> Resolved {
        Resolver::new(self).resolve(alias)
    }
}

/// Resolves many aliases against one [`ConfigSet`]. `Host` blocks whose patterns are all
/// plain names are indexed by name, so each alias visits only the blocks that can apply
/// (otherwise resolving every host of a large config is quadratic).
#[derive(Debug)]
pub struct Resolver<'a> {
    set: &'a ConfigSet,
    by_name: HashMap<String, Vec<usize>>,
    always_checked: Vec<usize>,
}

impl<'a> Resolver<'a> {
    /// Indexes `set`.
    #[must_use]
    pub fn new(set: &'a ConfigSet) -> Self {
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        let mut always_checked = Vec::new();
        for (i, block) in set.blocks.iter().enumerate() {
            match &block.kind {
                BlockKind::Host { patterns } if !patterns.iter().any(|p| is_wildcard(p)) => {
                    for p in patterns {
                        let list = by_name.entry(p.to_lowercase()).or_default();
                        if list.last() != Some(&i) {
                            list.push(i);
                        }
                    }
                }
                _ => always_checked.push(i),
            }
        }
        Self {
            set,
            by_name,
            always_checked,
        }
    }

    /// Blocks that can apply to `alias`, in config order.
    fn candidates(&self, alias: &str) -> Vec<usize> {
        let named = self
            .by_name
            .get(&alias.to_lowercase())
            .map_or(&[][..], Vec::as_slice);
        let mut out = Vec::with_capacity(named.len() + self.always_checked.len());
        out.extend_from_slice(named);
        out.extend_from_slice(&self.always_checked);
        out.sort_unstable();
        out
    }

    /// Same as [`ConfigSet::resolve`].
    #[must_use]
    pub fn resolve(&self, alias: &str) -> Resolved {
        let set = self.set;
        let mut e = EffectiveSettings {
            port: 22,
            ..EffectiveSettings::default()
        };
        let mut hostname: Option<String> = None;
        let mut port: Option<u16> = None;
        let mut proxy_set = false;
        let mut origins: Vec<(String, LineRef)> = Vec::new();
        let mut match_dependent = false;
        for i in self.candidates(alias) {
            let block = &set.blocks[i];
            let current = hostname.clone().unwrap_or_else(|| alias.to_owned());
            match set.block_applies(block, alias, &current) {
                Applies::No => continue,
                Applies::Maybe => {
                    match_dependent = true;
                    continue;
                }
                Applies::Yes => {}
            }
            for &r in &block.lines {
                let LineKind::Directive(d) = &set.line(r).kind else {
                    continue;
                };
                let Some(first) = d.args.first() else {
                    continue;
                };
                let mut taken = true;
                match d.key.as_str() {
                    "hostname" if hostname.is_none() => {
                        hostname = Some(expand_hostname(first, alias));
                    }
                    "user" if e.user.is_none() => e.user = Some(first.clone()),
                    "port" if port.is_none() => match first.parse::<u16>() {
                        Ok(p) if p != 0 => port = Some(p),
                        _ => taken = false,
                    },
                    "proxyjump" if !proxy_set => {
                        proxy_set = true;
                        if !first.eq_ignore_ascii_case("none") {
                            e.proxy_jump = first
                                .split(',')
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned)
                                .collect();
                        }
                    }
                    "proxycommand" if !proxy_set => {
                        proxy_set = true;
                        e.proxy_command = !first.eq_ignore_ascii_case("none");
                    }
                    "identityfile" => e.identity_files.extend(d.args.iter().cloned()),
                    "stricthostkeychecking" if e.strict_host_key_checking.is_none() => {
                        e.strict_host_key_checking = Some(first.to_lowercase());
                    }
                    "userknownhostsfile" if e.user_known_hosts_files.is_empty() => {
                        e.user_known_hosts_files.clone_from(&d.args);
                    }
                    "knownhostscommand" if e.known_hosts_command.is_none() => {
                        e.known_hosts_command =
                            (!first.eq_ignore_ascii_case("none")).then(|| d.args.join(" "));
                    }
                    "serveraliveinterval" if e.server_alive_interval.is_none() => {
                        e.server_alive_interval = first.parse().ok();
                        taken = e.server_alive_interval.is_some();
                    }
                    _ => taken = false,
                }
                if taken
                    && (d.key != "identityfile"
                        || !origins.iter().any(|(k, _)| k == "identityfile"))
                {
                    origins.push((d.key.clone(), r));
                }
            }
        }
        e.hostname = hostname.unwrap_or_else(|| alias.to_owned());
        e.port = port.unwrap_or(22);
        Resolved {
            effective: e,
            match_dependent,
            origins,
        }
    }
}

/// Expands `%h` (the alias) and `%%` in a `HostName` value.
#[must_use]
pub fn expand_hostname(value: &str, alias: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            match chars.next() {
                Some('h') => out.push_str(alias),
                Some(o) => {
                    out.push('%');
                    if o != '%' {
                        out.push(o);
                    }
                }
                None => out.push('%'),
            }
        } else {
            out.push(c);
        }
    }
    out
}
