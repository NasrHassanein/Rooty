//! Connection history (FR-017i, FR-038; contracts/history-file.md; research R33, R34).
//! `history.toml` in the state folder holds one record per session start, with no terminal
//! content, credentials or host names beyond the alias. This module is the in-memory model;
//! saving goes through [`crate::Store`] like every other file (FR-035).

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rooty_fsutil::time::{parse_rfc3339, rfc3339};
use toml::{Table, Value};

/// File name in the state folder.
pub const FILE_NAME: &str = "history.toml";
/// Supported `schema_version`.
pub const SCHEMA_VERSION: u32 = 1;
/// Records are kept this many calendar days.
pub const KEEP_DAYS: u64 = 90;
/// Records of an alias gone from the config are removed after this many days (FR-038).
pub const ORPHAN_DAYS: u64 = 30;
/// Running records' durations are rewritten at least this often.
pub const RUNNING_UPDATE: Duration = Duration::from_mins(5);

/// Why a connection failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Failure {
    /// Host unreachable (DNS, refused, timeout, failing jump hop).
    Unreachable,
    /// Authentication rejected.
    AuthRejected,
    /// The host key changed (FR-016).
    HostKeyChanged,
    /// The user declined an unknown key.
    HostKeyRejected,
    /// No suitable `ssh` (FR-015a).
    SshMissing,
    /// Anything else.
    Other,
}

/// How a session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EndReason {
    /// Still open.
    Running,
    /// The user closed the tab or logged out.
    UserClosed,
    /// The server closed the connection.
    RemoteDisconnect,
    /// Keep-alive timeout or network error.
    NetworkLost,
    /// Never connected.
    Failed(Failure),
    /// Rooty or the computer stopped while it ran (found at the next start).
    EndedUnexpectedly,
}

impl EndReason {
    /// Fluent id of the short text for this reason.
    #[must_use]
    pub fn message_id(self) -> &'static str {
        match self {
            Self::Running => "end-running",
            Self::UserClosed => "end-user-closed",
            Self::RemoteDisconnect => "end-remote-disconnect",
            Self::NetworkLost => "end-network-lost",
            Self::EndedUnexpectedly => "end-ended-unexpectedly",
            Self::Failed(Failure::Unreachable) => "failure-unreachable",
            Self::Failed(Failure::AuthRejected) => "failure-auth-rejected",
            Self::Failed(Failure::HostKeyChanged) => "failure-host-key-changed",
            Self::Failed(Failure::HostKeyRejected) => "failure-host-key-rejected",
            Self::Failed(Failure::SshMissing) => "failure-ssh-missing",
            Self::Failed(Failure::Other) => "failure-other",
        }
    }
}

impl Failure {
    const ALL: [(Self, &'static str); 6] = [
        (Self::Unreachable, "unreachable"),
        (Self::AuthRejected, "auth_rejected"),
        (Self::HostKeyChanged, "host_key_changed"),
        (Self::HostKeyRejected, "host_key_rejected"),
        (Self::SshMissing, "ssh_missing"),
        (Self::Other, "other"),
    ];

    /// The file value.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(f, _)| *f == self)
            .map_or("other", |(_, s)| s)
    }

    /// Parses a file value.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == s).map(|(f, _)| *f)
    }
}

impl EndReason {
    /// The file value of `end`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::UserClosed => "user_closed",
            Self::RemoteDisconnect => "remote_disconnect",
            Self::NetworkLost => "network_lost",
            Self::Failed(_) => "failed",
            Self::EndedUnexpectedly => "ended_unexpectedly",
        }
    }

    fn parse(end: &str, failure: Option<&str>) -> Option<Self> {
        Some(match end {
            "running" => Self::Running,
            "user_closed" => Self::UserClosed,
            "remote_disconnect" => Self::RemoteDisconnect,
            "network_lost" => Self::NetworkLost,
            "failed" => Self::Failed(failure.and_then(Failure::parse).unwrap_or(Failure::Other)),
            "ended_unexpectedly" => Self::EndedUnexpectedly,
            _ => return None,
        })
    }
}

/// One session start (data-model.md `ConnectionRecord`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Host alias at connect time.
    pub host: String,
    /// When it started (whole seconds).
    pub started_at: SystemTime,
    /// How long it lasted; 0 when it failed.
    pub duration_secs: u64,
    /// How it ended.
    pub end: EndReason,
}

/// Identifies a record written by [`History::start`] while the app runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RecordId(u64);

/// The history.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    records: Vec<(RecordId, Record)>,
    /// Alias → when it left the config (FR-038).
    orphaned: BTreeMap<String, SystemTime>,
    next_id: u64,
}

/// Whole days since 1970 (UTC calendar date).
fn day(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400)
}

fn whole_seconds(t: SystemTime) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

impl History {
    /// Reads a loaded table (without `schema_version`). Invalid entries are skipped; their
    /// descriptions are returned for the log.
    #[must_use]
    pub fn from_table(table: &Table) -> (Self, Vec<String>) {
        let mut me = Self::default();
        let mut warnings = Vec::new();
        let records = table
            .get("record")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for (i, r) in records.iter().enumerate() {
            match Self::read_record(r) {
                Some(rec) => {
                    me.push(rec);
                }
                None => warnings.push(format!(
                    "history record {} is invalid and was skipped",
                    i + 1
                )),
            }
        }
        if let Some(orphans) = table.get("orphaned").and_then(Value::as_table) {
            for (alias, v) in orphans {
                match v.as_str().and_then(parse_rfc3339) {
                    Some(t) => {
                        me.orphaned.insert(alias.clone(), t);
                    }
                    None => {
                        warnings.push("an orphaned-host entry is invalid and was skipped".into());
                    }
                }
            }
        }
        (me, warnings)
    }

    fn read_record(v: &Value) -> Option<Record> {
        let t = v.as_table()?;
        let host = t
            .get("host")?
            .as_str()
            .filter(|h| !h.is_empty())?
            .to_owned();
        let started_at = parse_rfc3339(t.get("started_at")?.as_str()?)?;
        let duration_secs = u64::try_from(t.get("duration_secs")?.as_integer()?).ok()?;
        let end = EndReason::parse(
            t.get("end")?.as_str()?,
            t.get("failure").and_then(Value::as_str),
        )?;
        Some(Record {
            host,
            started_at,
            duration_secs,
            end,
        })
    }

    /// The table to save (without `schema_version`).
    #[must_use]
    pub fn to_table(&self) -> Table {
        let mut table = Table::new();
        let records: Vec<Value> = self
            .records
            .iter()
            .map(|(_, r)| {
                let mut t = Table::new();
                t.insert("host".into(), r.host.clone().into());
                t.insert("started_at".into(), rfc3339(r.started_at).into());
                t.insert(
                    "duration_secs".into(),
                    i64::try_from(r.duration_secs).unwrap_or(i64::MAX).into(),
                );
                t.insert("end".into(), r.end.as_str().into());
                if let EndReason::Failed(f) = r.end {
                    t.insert("failure".into(), f.as_str().into());
                }
                Value::Table(t)
            })
            .collect();
        if !records.is_empty() {
            table.insert("record".into(), Value::Array(records));
        }
        if !self.orphaned.is_empty() {
            let o: Table = self
                .orphaned
                .iter()
                .map(|(a, t)| (a.clone(), Value::from(rfc3339(*t))))
                .collect();
            table.insert("orphaned".into(), Value::Table(o));
        }
        table
    }

    fn push(&mut self, record: Record) -> RecordId {
        let id = RecordId(self.next_id);
        self.next_id += 1;
        self.records.push((id, record));
        id
    }

    /// All records, oldest first.
    pub fn records(&self) -> impl Iterator<Item = &Record> {
        self.records.iter().map(|(_, r)| r)
    }

    /// One host's records, newest first.
    #[must_use]
    pub fn for_host(&self, alias: &str) -> Vec<&Record> {
        let mut v: Vec<&Record> = self.records().filter(|r| r.host == alias).collect();
        v.sort_by_key(|r| std::cmp::Reverse(r.started_at));
        v
    }

    /// Most recent start per alias (search ranking, FR-009).
    #[must_use]
    pub fn last_connected(&self) -> HashMap<String, SystemTime> {
        let mut out: HashMap<String, SystemTime> = HashMap::new();
        for r in self.records() {
            let e = out.entry(r.host.clone()).or_insert(r.started_at);
            *e = (*e).max(r.started_at);
        }
        out
    }

    /// When an alias left the config, if it has.
    #[must_use]
    pub fn orphaned_since(&self, alias: &str) -> Option<SystemTime> {
        self.orphaned.get(alias).copied()
    }

    /// A session started: adds a `running` record.
    pub fn start(&mut self, host: &str, now: SystemTime) -> RecordId {
        self.push(Record {
            host: host.to_owned(),
            started_at: whole_seconds(now),
            duration_secs: 0,
            end: EndReason::Running,
        })
    }

    fn elapsed(r: &Record, now: SystemTime) -> u64 {
        now.duration_since(r.started_at).map_or(0, |d| d.as_secs())
    }

    /// Rewrites the duration of every running record (call at least every
    /// [`RUNNING_UPDATE`]). Returns whether anything changed.
    pub fn update_running(&mut self, now: SystemTime) -> bool {
        let mut changed = false;
        for (_, r) in &mut self.records {
            if r.end == EndReason::Running {
                let d = Self::elapsed(r, now);
                changed |= d != r.duration_secs;
                r.duration_secs = d;
            }
        }
        changed
    }

    /// A session ended. Failed connections keep a duration of 0. Returns `false` if the
    /// record is gone (cleared meanwhile).
    pub fn end(&mut self, id: RecordId, reason: EndReason, now: SystemTime) -> bool {
        let Some((_, r)) = self.records.iter_mut().find(|(i, _)| *i == id) else {
            return false;
        };
        r.duration_secs = if matches!(reason, EndReason::Failed(_)) {
            0
        } else {
            Self::elapsed(r, now)
        };
        r.end = reason;
        true
    }

    /// At start-up: records still `running` were left by a crash or shutdown and become
    /// `ended_unexpectedly`, keeping their last duration. Returns how many changed.
    pub fn recover(&mut self) -> usize {
        let mut n = 0;
        for (_, r) in &mut self.records {
            if r.end == EndReason::Running {
                r.end = EndReason::EndedUnexpectedly;
                n += 1;
            }
        }
        n
    }

    /// Notes which aliases are in the config: aliases with records that are missing become
    /// orphaned (from `now`), returning aliases stop being orphaned (FR-038).
    pub fn sync_orphans(&mut self, in_config: &dyn Fn(&str) -> bool, now: SystemTime) -> bool {
        let before = self.orphaned.clone();
        self.orphaned.retain(|alias, _| !in_config(alias));
        for (_, r) in &self.records {
            if !in_config(&r.host) {
                self.orphaned
                    .entry(r.host.clone())
                    .or_insert_with(|| whole_seconds(now));
            }
        }
        self.orphaned != before
    }

    /// Removes records older than [`KEEP_DAYS`] calendar days and those of aliases orphaned
    /// for more than [`ORPHAN_DAYS`]. Running records and future-dated ones are kept
    /// (research R34). Returns whether anything was removed.
    pub fn prune(&mut self, now: SystemTime) -> bool {
        let today = day(now);
        let expired: Vec<String> = self
            .orphaned
            .iter()
            .filter(|(_, since)| today.saturating_sub(day(**since)) > ORPHAN_DAYS)
            .map(|(a, _)| a.clone())
            .collect();
        let before = self.records.len();
        self.records.retain(|(_, r)| {
            r.end == EndReason::Running
                || (today.saturating_sub(day(r.started_at)) <= KEEP_DAYS
                    && !expired.contains(&r.host))
        });
        for a in &expired {
            self.orphaned.remove(a);
        }
        self.records.len() != before || !expired.is_empty()
    }

    /// Clears one host's records (running ones stay, so their end is still recorded).
    pub fn clear_host(&mut self, alias: &str) {
        self.records
            .retain(|(_, r)| r.host != alias || r.end == EndReason::Running);
        self.orphaned.remove(alias);
    }

    /// Clears everything except running records.
    pub fn clear_all(&mut self) {
        self.records.retain(|(_, r)| r.end == EndReason::Running);
        self.orphaned.clear();
    }
}
