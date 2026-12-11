//! Focus cycling between the main areas (FR-010a; contracts/keyboard-shortcuts.md
//! `workspace::CycleFocus`, `hosts::Focus`).
//!
//! Order: notice area (only when it has notices) → host overview → tab bar (only when tabs
//! are open) → active terminal (only when one is open) → back to the start. Both actions work
//! while a terminal has focus, so focus is never trapped there.

/// A main area of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    /// The notice area at the top.
    Notices,
    /// The host cards or list.
    Overview,
    /// The session tab bar.
    TabBar,
    /// The active terminal.
    Terminal,
}

/// Which areas can take focus right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Available {
    /// The notice area has at least one visible notice.
    pub notices: bool,
    /// At least one session tab is open (the tab bar and a terminal exist).
    pub tabs: bool,
}

impl Available {
    fn has(self, area: Area) -> bool {
        match area {
            Area::Notices => self.notices,
            Area::Overview => true,
            Area::TabBar | Area::Terminal => self.tabs,
        }
    }
}

const ORDER: [Area; 4] = [Area::Notices, Area::Overview, Area::TabBar, Area::Terminal];

/// `workspace::CycleFocus`: the area after `current` in the cycle, skipping areas that are
/// not available. With nothing focused, starts at the first available area.
#[must_use]
pub fn cycle(current: Option<Area>, available: Available) -> Area {
    let start = current
        .and_then(|c| ORDER.iter().position(|a| *a == c))
        .map_or(0, |i| i + 1);
    (0..ORDER.len())
        .map(|step| ORDER[(start + step) % ORDER.len()])
        .find(|a| available.has(*a))
        .unwrap_or(Area::Overview)
}

/// `hosts::Focus`: always the host overview.
#[must_use]
pub const fn focus_hosts() -> Area {
    Area::Overview
}
