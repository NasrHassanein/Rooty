//! The main window: notice area, host overview, tab bar, terminal, and the command palette
//! overlay. Handles the workspace-wide actions (focus cycling, palette, quit).

use std::time::SystemTime;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, Styled as _, Subscription, Window,
    WindowAppearance, div, prelude::*,
};
use gpui_component::ActiveTheme as _;

use crate::actions::{ACTIONS, gpui_actions as act};
use crate::app_state::AppState;
use crate::command_palette::Entry;
use crate::focus::{self, Area, Available};
use crate::notices::NoticeKind;
use crate::os_appearance::OsExtras;
use crate::theme::OsAppearance;
use crate::views::command_palette::{PaletteEvent, PaletteView};
use crate::views::{notice_area, theme};

/// Focus handles of the main areas.
struct AreaFocus {
    notices: FocusHandle,
    overview: FocusHandle,
    tab_bar: FocusHandle,
    terminal: FocusHandle,
}

/// The main window's root view.
pub struct RootView {
    state: AppState,
    os: OsAppearance,
    focus: AreaFocus,
    palette: Option<(Entity<PaletteView>, Subscription)>,
    _appearance: Subscription,
}

/// Whether the OS reports a dark appearance.
#[must_use]
pub fn is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

impl RootView {
    /// Builds the view, applies the theme and focuses the host overview.
    pub fn new(
        state: AppState,
        os: OsAppearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = AreaFocus {
            notices: cx.focus_handle(),
            overview: cx.focus_handle(),
            tab_bar: cx.focus_handle(),
            terminal: cx.focus_handle(),
        };
        theme::apply(state.theme.tokens(), cx);
        let appearance = cx.observe_window_appearance(window, |this: &mut Self, window, cx| {
            let os = OsAppearance {
                dark: is_dark(window.appearance()),
                ..this.os
            };
            this.set_os_appearance(os, cx);
        });
        window.focus(&focus.overview, cx);
        Self {
            state,
            os,
            focus,
            palette: None,
            _appearance: appearance,
        }
    }

    /// The OS appearance changed (dark mode, accent or high contrast): re-theme now.
    pub fn set_os_appearance(&mut self, os: OsAppearance, cx: &mut Context<Self>) {
        self.os = os;
        if self.state.theme.os_changed(os) {
            theme::apply(self.state.theme.tokens(), cx);
            cx.notify();
        }
    }

    /// The OS accent or contrast changed (from [`crate::os_appearance`]).
    pub fn set_os_extras(&mut self, extras: OsExtras, cx: &mut Context<Self>) {
        let os = OsAppearance {
            accent: extras.accent,
            high_contrast: extras.high_contrast,
            ..self.os
        };
        self.set_os_appearance(os, cx);
    }

    /// Application state.
    #[must_use]
    pub fn state(&self) -> &AppState {
        &self.state
    }

    fn available(&self) -> Available {
        Available {
            notices: !self.state.notices.is_empty(),
            tabs: false,
        }
    }

    fn focused_area(&self, window: &Window, cx: &gpui::App) -> Option<Area> {
        let f = &self.focus;
        [
            (Area::Notices, &f.notices),
            (Area::Overview, &f.overview),
            (Area::TabBar, &f.tab_bar),
            (Area::Terminal, &f.terminal),
        ]
        .into_iter()
        .find(|(_, h)| h.contains_focused(window, cx))
        .map(|(a, _)| a)
    }

    fn focus_area(&self, area: Area, window: &mut Window, cx: &mut Context<Self>) {
        let handle = match area {
            Area::Notices => &self.focus.notices,
            Area::Overview => &self.focus.overview,
            Area::TabBar => &self.focus.tab_bar,
            Area::Terminal => &self.focus.terminal,
        };
        window.focus(handle, cx);
    }

    fn cycle_focus(
        &mut self,
        _: &act::workspace::CycleFocus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = focus::cycle(self.focused_area(window, cx), self.available());
        self.focus_area(next, window, cx);
    }

    fn focus_hosts(&mut self, _: &act::hosts::Focus, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_area(focus::focus_hosts(), window, cx);
    }

    fn toggle_palette(
        &mut self,
        _: &act::command_palette::Toggle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.palette.take().is_some() {
            self.focus_area(Area::Overview, window, cx);
            cx.notify();
            return;
        }
        let entries = self.palette_entries();
        let view = cx.new(|cx| PaletteView::new(entries, &self.state.i18n, window, cx));
        let sub = cx.subscribe_in(&view, window, |this: &mut Self, _, event: &PaletteEvent, window, cx| {
            this.palette = None;
            this.focus_area(Area::Overview, window, cx);
            if let PaletteEvent::Run(id) = event {
                match cx.build_action(id, None) {
                    Ok(action) => window.dispatch_action(action, cx),
                    Err(e) => tracing::error!(action = id, error = %e, "palette action not registered"),
                }
            }
            cx.notify();
        });
        self.palette = Some((view, sub));
        cx.notify();
    }

    fn palette_entries(&self) -> Vec<Entry> {
        let macos = cfg!(target_os = "macos");
        ACTIONS
            .iter()
            .filter(|a| a.id != "command_palette::Toggle")
            .map(|a| Entry {
                action: a.id,
                title: self.state.i18n.tr(&a.title_id(), &[]),
                shortcut: a.shortcut(macos).map(str::to_owned),
                available: matches!(a.id, "hosts::Focus" | "workspace::CycleFocus" | "app::Quit"),
            })
            .collect()
    }

    fn dismiss_notice(&mut self, kind: NoticeKind, window: &mut Window, cx: &mut Context<Self>) {
        let was_focused = self.focus.notices.contains_focused(window, cx);
        self.state.notices.dismiss(kind);
        if was_focused && self.state.notices.is_empty() {
            self.focus_area(Area::Overview, window, cx);
        }
        cx.notify();
    }

    /// Raises a notice now (used by background events).
    pub fn raise(
        &mut self,
        kind: NoticeKind,
        content: crate::notices::NoticeContent,
        cx: &mut Context<Self>,
    ) {
        self.state.notices.raise(kind, content, SystemTime::now());
        cx.notify();
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let i18n = &self.state.i18n;
        let notices = notice_area::render(
            &self.state.notices,
            i18n,
            &self.focus.notices,
            Self::dismiss_notice,
            window,
            cx,
        );
        let overview = div()
            .id("overview")
            .track_focus(&self.focus.overview)
            .role(Role::Region)
            .aria_label(SharedString::from(i18n.tr("overview-region", &[])))
            .flex_1()
            .p_4()
            .child(SharedString::from(i18n.tr("overview-loading", &[])));
        let tab_bar = div()
            .id("tab-bar")
            .track_focus(&self.focus.tab_bar)
            .role(Role::TabList)
            .aria_label(SharedString::from(i18n.tr("tab-bar-region", &[])));
        let terminal = div().id("terminal-area").track_focus(&self.focus.terminal);
        let mut root = div()
            .id("rooty-root")
            .key_context("Workspace")
            .on_action(cx.listener(Self::cycle_focus))
            .on_action(cx.listener(Self::focus_hosts))
            .on_action(cx.listener(Self::toggle_palette))
            .on_action(|_: &act::app::Quit, _, cx| cx.quit())
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .children(notices)
            .child(overview)
            .child(tab_bar)
            .child(terminal);
        if let Some((palette, _)) = &self.palette {
            root = root.child(
                div()
                    .absolute()
                    .top_8()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(palette.clone()),
            );
        }
        root
    }
}
