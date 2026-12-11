//! Terminal tabs as data (FR-017b, FR-017d, FR-017h, FR-017j, FR-016c): order, the active
//! tab, titles and text markers, close and quit confirmation, config reloads, and the layout
//! saved for the restore offer. The views draw this; sessions live in the tab views.

use std::time::SystemTime;

use rooty_settings::history::RecordId;
use rooty_settings::tab_layout::{OpenTab, TabLayout};
use rooty_sshconfig::HostKeyPolicy;
use rooty_terminal::core::session::{Session, SessionId, State};

/// Longest remote title shown in a tab.
pub const MAX_TITLE_CHARS: usize = 60;

/// One tab.
#[derive(Debug, Clone)]
pub struct Tab {
    /// Its session state.
    pub session: Session,
    /// Title set by the remote program (OSC 0/2), already cleaned.
    pub remote_title: Option<String>,
    /// The history record of the current connection attempt.
    pub record: Option<RecordId>,
}

impl Tab {
    /// The tab's title: the alias, then the remote title if any.
    #[must_use]
    pub fn title(&self) -> String {
        match &self.remote_title {
            Some(t) if !t.is_empty() && t != &self.session.host => {
                let short: String = t.chars().take(MAX_TITLE_CHARS).collect();
                format!("{} — {short}", self.session.host)
            }
            _ => self.session.host.clone(),
        }
    }
}

/// What closing a tab does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Close {
    /// Ask first ("Close the session to web1?").
    Confirm,
    /// Closed.
    Closed,
    /// No such tab.
    Unknown,
}

/// The open tabs.
#[derive(Debug, Default)]
pub struct Tabs {
    open: Vec<Tab>,
    active: Option<SessionId>,
    next_id: u64,
}

impl Tabs {
    /// Opens a tab for `host` after the last one and makes it active.
    pub fn open(
        &mut self,
        host: &str,
        policy: HostKeyPolicy,
        host_in_config: bool,
        now: SystemTime,
    ) -> SessionId {
        self.next_id += 1;
        let id = SessionId(self.next_id);
        let mut session = Session::new(id, host, policy, now);
        session.set_host_in_config(host_in_config);
        self.open.push(Tab {
            session,
            remote_title: None,
            record: None,
        });
        self.active = Some(id);
        id
    }

    /// The tabs in order.
    #[must_use]
    pub fn tabs(&self) -> &[Tab] {
        &self.open
    }

    /// Number of tabs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.open.len()
    }

    /// Whether no tab is open.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    /// A tab by id.
    #[must_use]
    pub fn get(&self, id: SessionId) -> Option<&Tab> {
        self.open.iter().find(|t| t.session.id == id)
    }

    /// A tab by id, to change.
    pub fn get_mut(&mut self, id: SessionId) -> Option<&mut Tab> {
        self.open.iter_mut().find(|t| t.session.id == id)
    }

    fn index(&self, id: SessionId) -> Option<usize> {
        self.open.iter().position(|t| t.session.id == id)
    }

    /// The active tab's id.
    #[must_use]
    pub fn active(&self) -> Option<SessionId> {
        self.active
    }

    /// Makes a tab active.
    pub fn activate(&mut self, id: SessionId) {
        if self.index(id).is_some() {
            self.active = Some(id);
        }
    }

    /// Activates the tab at `index` (0-based; Mod+1…Mod+9, where 9 is the last tab).
    pub fn activate_index(&mut self, index: usize) {
        if let Some(t) = self.open.get(index) {
            self.active = Some(t.session.id);
        }
    }

    /// Next (`forward`) or previous tab, wrapping around.
    pub fn cycle(&mut self, forward: bool) {
        let (Some(id), n) = (self.active, self.open.len()) else {
            return;
        };
        if let Some(i) = self.index(id) {
            let j = if forward {
                (i + 1) % n
            } else {
                (i + n - 1) % n
            };
            self.active = Some(self.open[j].session.id);
        }
    }

    /// Moves a tab to position `to` (drag or keyboard reorder).
    pub fn move_tab(&mut self, id: SessionId, to: usize) {
        if let Some(i) = self.index(id) {
            let tab = self.open.remove(i);
            let to = to.min(self.open.len());
            self.open.insert(to, tab);
        }
    }

    /// The user asked to close a tab: live sessions need confirmation first.
    pub fn request_close(&mut self, id: SessionId) -> Close {
        match self.get(id) {
            None => Close::Unknown,
            Some(t) if t.session.close_needs_confirmation() => Close::Confirm,
            Some(_) => {
                self.remove(id);
                Close::Closed
            }
        }
    }

    /// Removes a tab (after confirmation, or when it was not needed). The tab to the right
    /// (else the left) becomes active.
    pub fn remove(&mut self, id: SessionId) -> Option<Tab> {
        let i = self.index(id)?;
        let tab = self.open.remove(i);
        if self.active == Some(id) {
            self.active = self
                .open
                .get(i)
                .or_else(|| i.checked_sub(1).and_then(|j| self.open.get(j)))
                .map(|t| t.session.id);
        }
        Some(tab)
    }

    /// Sessions that quitting would cut (connected or connecting): ask when not zero.
    #[must_use]
    pub fn live_sessions(&self) -> usize {
        self.open
            .iter()
            .filter(|t| !matches!(t.session.state, State::Disconnected { .. }))
            .count()
    }

    /// The config was read again: tabs learn whether their alias is still there (FR-017h).
    pub fn config_reloaded(&mut self, in_config: &dyn Fn(&str) -> bool) {
        for t in &mut self.open {
            t.session.set_host_in_config(in_config(&t.session.host));
        }
    }

    /// The layout to save (FR-017d).
    #[must_use]
    pub fn layout(&self, now: SystemTime) -> TabLayout {
        let open: Vec<OpenTab> = self
            .open
            .iter()
            .map(|t| OpenTab {
                host: t.session.host.clone(),
                host_in_config: t.session.host_in_config,
            })
            .collect();
        let active = self.active.and_then(|id| self.index(id)).unwrap_or(0);
        TabLayout::from_open(&open, active, now)
    }

    /// Fluent ids of a tab's text markers.
    #[must_use]
    pub fn markers(&self, id: SessionId) -> Vec<&'static str> {
        self.get(id).map_or_else(Vec::new, |t| t.session.markers())
    }
}
