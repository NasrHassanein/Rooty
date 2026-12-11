//! Every named action and its default shortcuts (contracts/keyboard-shortcuts.md).
//!
//! The GPUI shell turns these into actions and key bindings; the command palette and the
//! Keyboard Shortcuts settings page list them. Titles are Fluent ids `action-<id>`, with `::`
//! and `_` written as `-`.

/// Default shortcuts for one action. `None` means no shortcut (menu or palette only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionDef {
    /// Action id, for example `hosts::Focus`.
    pub id: &'static str,
    /// macOS shortcut.
    pub macos: Option<&'static str>,
    /// Windows and Linux shortcut.
    pub other: Option<&'static str>,
}

const fn def(id: &'static str, macos: &'static str, other: &'static str) -> ActionDef {
    ActionDef {
        id,
        macos: Some(macos),
        other: Some(other),
    }
}

const fn menu_only(id: &'static str) -> ActionDef {
    ActionDef {
        id,
        macos: None,
        other: None,
    }
}

/// All actions with a global shortcut or a menu entry, in palette order.
pub const ACTIONS: &[ActionDef] = &[
    def("host_switcher::Toggle", "Cmd+K", "Ctrl+Shift+K"),
    def("command_palette::Toggle", "Cmd+Shift+P", "Ctrl+Shift+P"),
    def("hosts::Focus", "Cmd+1", "Ctrl+Shift+1"),
    def("workspace::CycleFocus", "Cmd+Shift+E", "Ctrl+Shift+E"),
    def("metrics::AnnounceSummary", "Cmd+Shift+H", "Ctrl+Shift+H"),
    def("hosts::Search", "Cmd+F", "Ctrl+Shift+F"),
    def("hosts::ToggleView", "Cmd+L", "Ctrl+Shift+L"),
    def("hosts::CycleGrouping", "Cmd+G", "Ctrl+Shift+G"),
    def("hosts::EditTags", "Cmd+Shift+T", "Ctrl+Shift+T"),
    def("hosts::ToggleMetrics", "Cmd+Shift+M", "Ctrl+Shift+M"),
    def(
        "metrics::TogglePause",
        "Cmd+Option+Shift+M",
        "Ctrl+Shift+Alt+M",
    ),
    def("tabs::Next", "Ctrl+Tab", "Ctrl+Tab"),
    def("tabs::Prev", "Ctrl+Shift+Tab", "Ctrl+Shift+Tab"),
    def("tabs::Close", "Cmd+W", "Ctrl+Shift+W"),
    def("tabs::Reconnect", "Cmd+R", "Ctrl+Shift+R"),
    def("terminal::Copy", "Cmd+C", "Ctrl+Shift+C"),
    def("terminal::Paste", "Cmd+V", "Ctrl+Shift+V"),
    def("terminal::ReviewMode", "Cmd+Shift+U", "Ctrl+Shift+U"),
    def("app::Settings", "Cmd+,", "Ctrl+Shift+,"),
    def("app::Quit", "Cmd+Q", "Ctrl+Shift+Q"),
    menu_only("app::ShowWelcome"),
    menu_only("app::OpenLogFolder"),
];

/// Actions that must always keep a shortcut (FR-010a).
pub const MUST_STAY_BOUND: &[&str] = &["workspace::CycleFocus", "hosts::Focus"];

impl ActionDef {
    /// The default shortcut on this OS.
    #[must_use]
    pub const fn shortcut(&self, macos: bool) -> Option<&'static str> {
        if macos { self.macos } else { self.other }
    }

    /// Fluent id of the action's title.
    #[must_use]
    pub fn title_id(&self) -> String {
        format!(
            "action-{}",
            self.id.replace("::", "-").replace('_', "-").to_lowercase()
        )
    }
}

/// Looks up an action by id.
#[must_use]
pub fn find(id: &str) -> Option<&'static ActionDef> {
    ACTIONS.iter().find(|a| a.id == id)
}
