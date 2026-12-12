//! The main window: notice area, host overview, session tabs, and the command palette
//! overlay. Handles the workspace-wide actions (focus cycling, palette, quit).

mod launch_requests;
mod metrics_runtime;
mod reset_flow;
mod restore_offer;
mod sessions;
mod tag_edits;

use std::path::PathBuf;
use std::time::{Instant, SystemTime};

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, WindowAppearance,
    div, prelude::*,
};
use gpui_component::ActiveTheme as _;

use crate::actions::{ACTIONS, gpui_actions as act};
use crate::app_state::AppState;
use crate::command_palette::Entry;
use crate::config_watch::{self, ConfigWatcher};
use crate::focus::{self, Area, Available};
use crate::link_registration::{self, Locations, XdgMime};
use crate::notices::NoticeKind;
use crate::os_appearance::OsExtras;
use crate::theme::OsAppearance;
use crate::views::command_palette::{PaletteEvent, PaletteView};
use crate::views::host_switcher::{HostSwitcherView, SwitcherEvent};
use crate::views::overview::{OverviewEvent, OverviewSetup, OverviewView};
use crate::views::tabs::TabsView;
use crate::views::welcome::{WelcomeEvent, WelcomeView};
use crate::views::{notice_area, theme};
use crate::welcome::{self, ConfigLine, Welcome};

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
    switcher: Option<(Entity<HostSwitcherView>, Subscription)>,
    welcome: Option<(Entity<WelcomeView>, Subscription)>,
    overview: Entity<OverviewView>,
    tabs: Entity<TabsView>,
    /// Session services, once `ssh` was found.
    services: Option<std::rc::Rc<crate::sessions::Services>>,
    /// Built-in and imported terminal themes.
    themes: rooty_settings::themes::Library,
    /// The overview is shown instead of the active terminal.
    showing_hosts: bool,
    /// Where the tab layout is saved.
    layout_store: crate::restore::LayoutStore,
    /// Last run's layout until the restore offer was shown.
    saved_layout: Option<rooty_settings::tab_layout::TabLayout>,
    /// Quitting: closing tabs must not overwrite the saved layout.
    quitting: bool,
    /// The settings sheet's content while it exists.
    settings_sheet: Option<(Entity<crate::views::settings::SettingsView>, Subscription)>,
    home: PathBuf,
    watcher: Option<ConfigWatcher>,
    config_changed: async_channel::Sender<()>,
    load_generation: u64,
    /// Live metrics: what to probe, and what each host last answered.
    metrics: crate::metrics_hub::MetricsHub,
    /// The metrics clock starts here.
    metrics_epoch: Instant,
    power: crate::power::PowerState,
    /// The summary shown in the status area.
    status_text: SharedString,
    status_focus: FocusHandle,
    /// The metrics notices now raised, so they are raised and cleared only on change.
    raised_slowed: Option<rooty_metrics::scheduler::StretchNotice>,
    raised_key_hosts: Vec<String>,
    /// The open details sheet: its host and content.
    details: Option<(
        String,
        gpui::WeakEntity<crate::views::host_details::HostDetailsView>,
    )>,
    _subscriptions: Vec<Subscription>,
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
        let home = state
            .paths
            .ssh
            .parent()
            .map_or_else(|| state.paths.ssh.clone(), PathBuf::from);
        let setup = OverviewSetup {
            saved: state.prefs.view.clone(),
            config_path: config_watch::config_path(&state.prefs.ssh_config_path, &home),
            home: home.clone(),
            os_user: crate::startup::user_name(|k| std::env::var_os(k)),
            i18n: std::rc::Rc::clone(&state.i18n),
            focus: focus.overview.clone(),
        };
        let recency = state.history.recency();
        let overview = cx.new(|cx| {
            let mut view = OverviewView::new(setup, window, cx);
            view.set_last_connected(recency, cx);
            view
        });
        let overview_events = cx.subscribe_in(&overview, window, Self::on_overview_event);
        let tabs = cx.new(|cx| {
            TabsView::new(
                None,
                std::rc::Rc::clone(&state.i18n),
                focus.tab_bar.clone(),
                focus.terminal.clone(),
                cx,
            )
        });
        let tab_events = cx.subscribe_in(&tabs, window, Self::on_tabs_event);
        let (layout_store, saved_layout) =
            crate::restore::LayoutStore::load(&state.paths.state, SystemTime::now());
        let (config_changed, changes) = async_channel::unbounded::<()>();
        cx.spawn(async move |this, cx| {
            while changes.recv().await.is_ok() {
                // Several events may queue up during one save; one reload covers them.
                while changes.try_recv().is_ok() {}
                if this.update(cx, Self::reload).is_err() {
                    break;
                }
            }
        })
        .detach();
        window.focus(&focus.overview, cx);
        let mut me = Self {
            state,
            os,
            focus,
            palette: None,
            switcher: None,
            welcome: None,
            overview,
            tabs,
            services: None,
            themes: rooty_settings::themes::Library::default(),
            showing_hosts: true,
            settings_sheet: None,
            layout_store,
            saved_layout: Some(saved_layout),
            quitting: false,
            home,
            watcher: None,
            config_changed,
            load_generation: 0,
            metrics: crate::metrics_hub::MetricsHub::new(),
            metrics_epoch: Instant::now(),
            power: crate::power::PowerState::default(),
            status_text: SharedString::default(),
            status_focus: cx.focus_handle(),
            raised_slowed: None,
            raised_key_hosts: Vec::new(),
            details: None,
            _subscriptions: vec![appearance, overview_events, tab_events],
        };
        me.reload_themes();
        me.start_sessions(window, cx);
        Self::start_history_timer(cx);
        Self::start_metrics(cx);
        me.offer_restore_when_ready(window, cx);
        me.reload(cx);
        if welcome::show_at_start(&me.state.prefs) {
            me.show_welcome(&act::app::ShowWelcome, window, cx);
        }
        me
    }

    pub(super) fn link_locations(&self) -> Locations {
        Locations::current(&self.home, &self.state.paths.state)
    }

    /// Opens the welcome panel (first start, or Help, FR-032).
    fn show_welcome(
        &mut self,
        _: &act::app::ShowWelcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = self.overview.read(cx).model().config_path().to_owned();
        let shown = crate::overview::display_path(&path, &self.home);
        let config = if path.is_file() {
            ConfigLine::Found(shown)
        } else {
            ConfigLine::Missing(shown)
        };
        let loc = self.link_locations();
        let registered = link_registration::is_registered(&loc, &XdgMime);
        let model = Welcome::new(
            &self.state.prefs,
            config,
            loc.appimage.is_some(),
            registered,
        );
        self.update_prefs(Welcome::mark_shown);
        let i18n = std::rc::Rc::clone(&self.state.i18n);
        let view = cx.new(|cx| WelcomeView::new(model, i18n, cx));
        let sub = cx.subscribe_in(&view, window, Self::on_welcome_event);
        self.welcome = Some((view, sub));
        cx.notify();
    }

    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "GPUI passes events by reference"
    )]
    fn on_welcome_event(
        &mut self,
        view: &Entity<WelcomeView>,
        event: &WelcomeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *event {
            WelcomeEvent::CrashReports(on) => {
                let prefs = &mut self.state.prefs;
                let store = &mut self.state.settings;
                view.update(cx, |v, cx| {
                    rooty_settings::view_state::update_settings(store, prefs, |p| {
                        v.model_mut().set_crash_reports(on, p);
                    });
                    cx.notify();
                });
                crate::crash::set_enabled(self.state.prefs.crash_reports);
                self.save_settings();
            }
            WelcomeEvent::LinkHandler(on) => {
                let prefs = &mut self.state.prefs;
                let store = &mut self.state.settings;
                let change = view.update(cx, |v, cx| {
                    cx.notify();
                    rooty_settings::view_state::update_settings(store, prefs, |p| {
                        v.model_mut().set_link_handler(on, p)
                    })
                });
                self.save_settings();
                if change {
                    let loc = self.link_locations();
                    cx.background_spawn(async move {
                        let result = if on {
                            link_registration::register(&loc, &XdgMime)
                        } else {
                            link_registration::unregister(&loc, &XdgMime)
                        };
                        if let Err(e) = result {
                            tracing::warn!(error = %e, registered = on, "rooty:// link handler change failed");
                        }
                    })
                    .detach();
                }
            }
            WelcomeEvent::Closed => {
                let model = view.read(cx).model().clone();
                self.update_prefs(|p| model.dismiss(p));
                self.welcome = None;
                self.focus_area(Area::Overview, window, cx);
                cx.notify();
            }
        }
    }

    /// Changes preferences and saves them if anything changed.
    pub(super) fn update_prefs(&mut self, change: impl FnOnce(&mut rooty_settings::AppSettings)) {
        let state = &mut self.state;
        rooty_settings::view_state::update_settings(&mut state.settings, &mut state.prefs, change);
        crate::crash::set_enabled(state.prefs.crash_reports);
        self.save_settings();
    }

    /// Reads the SSH config again in the background and shows it (FR-005).
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.load_generation += 1;
        let generation = self.load_generation;
        let path = self.overview.read(cx).model().config_path().to_owned();
        let home = self.home.clone();
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_spawn(async move { config_watch::load(&path, &home) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.load_generation {
                    return; // a newer reload is running
                }
                this.watch(&loaded.set);
                tracing::info!(
                    hosts = loaded.inventory.hosts.len(),
                    problems = loaded.inventory.problems.len(),
                    "SSH config read"
                );
                let hosts = loaded.inventory.hosts.clone();
                this.sync_host_data(&hosts);
                this.tabs.update(cx, |t, cx| t.config_reloaded(&hosts, cx));
                this.overview.update(cx, |o, cx| o.set_loaded(loaded, cx));
                this.apply_metrics(cx);
            });
        })
        .detach();
    }

    fn watch(&mut self, set: &rooty_sshconfig::ConfigSet) {
        if let Some(w) = &mut self.watcher {
            w.rewatch(set);
            return;
        }
        let tx = self.config_changed.clone();
        match ConfigWatcher::start(set, move || {
            let _ = tx.try_send(());
        }) {
            Ok(w) => self.watcher = Some(w),
            Err(e) => {
                tracing::warn!(error = %e, "cannot watch the SSH config; changes need a restart");
            }
        }
    }

    fn on_overview_event(
        &mut self,
        _: &Entity<OverviewView>,
        event: &OverviewEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            OverviewEvent::Save(view) => {
                let state = &mut self.state;
                rooty_settings::view_state::update_view(
                    &mut state.settings,
                    &mut state.prefs,
                    |v| *v = view.clone(),
                );
                self.save_settings();
                cx.notify();
            }
            OverviewEvent::ChooseConfig => self.choose_config(window, cx),
            OverviewEvent::OpenDetails(id) => self.open_details(id, window, cx),
            OverviewEvent::Connect(id) => self.connect(id, window, cx),
            OverviewEvent::EditTags(id) => self.edit_tags(id, window, cx),
            OverviewEvent::RenameTag(name) => self.rename_tag(name, window, cx),
            OverviewEvent::DeleteTag(name) => self.delete_tag(name, window, cx),
            OverviewEvent::Metrics(action) => self.metrics_action(action.clone(), window, cx),
        }
    }

    fn open_details(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let overview = self.overview.read(cx);
        let Some(host) = overview
            .model()
            .inventory()
            .and_then(|i| i.get(id))
            .cloned()
        else {
            return;
        };
        let config_path = overview.model().config_path().to_owned();
        let os_user = overview.os_user().to_owned();
        let ctx = crate::views::host_details::DetailsContext {
            config_path,
            home: self.home.clone(),
            os_user,
            extras: self.details_extras(&host.id, cx),
            metrics: self.details_panel(&host.id, cx),
            on_metrics: Some(crate::views::overview::metrics_sender(
                &self.overview.downgrade(),
            )),
        };
        let alias = host.id.clone();
        let view = crate::views::host_details::open(host, ctx, &self.state.i18n, window, cx);
        self.details = Some((alias, view.downgrade()));
    }

    /// Stores new shortcut overrides, saves them and binds the keys again (FR-010f).
    fn set_keymap(&mut self, keymap: rooty_settings::keymap::Keymap, cx: &mut Context<Self>) {
        let table = keymap.to_table();
        self.state.keymap_store.update(|t| *t = table);
        self.state.keymap = keymap;
        for id in crate::actions::bind_keys(cx, &self.state.keymap) {
            tracing::error!(action = %id, "shortcut could not be bound");
        }
        self.save_settings();
    }

    /// Saves dirty settings now and raises or clears the "could not save" notice.
    fn save_settings(&mut self) {
        let state = &mut self.state;
        state.save_monitor.on_change(
            &mut [&mut state.settings, &mut state.keymap_store],
            &mut state.notices,
            Instant::now(),
            SystemTime::now(),
        );
    }

    fn choose_config(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let prompt = Some(SharedString::from(
            self.state.i18n.tr("empty-choose-file", &[]),
        ));
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let state = &mut this.state;
                state.prefs.ssh_config_path = path.display().to_string();
                let table = state.prefs.to_table();
                state.settings.update(|t| *t = table);
                this.save_settings();
                this.watcher = None;
                this.overview
                    .update(cx, |o, cx| o.set_config_path(path, cx));
                this.reload(cx);
            });
        })
        .detach();
    }

    /// The OS appearance changed (dark mode, accent or high contrast): re-theme now.
    pub fn set_os_appearance(&mut self, os: OsAppearance, cx: &mut Context<Self>) {
        self.os = os;
        if self.state.theme.os_changed(os) {
            theme::apply(self.state.theme.tokens(), cx);
            let dark = self.state.theme.tokens().dark;
            self.tabs.update(cx, |t, cx| t.set_dark(dark, cx));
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

    fn available(&self, cx: &gpui::App) -> Available {
        Available {
            notices: !self.state.notices.is_empty(),
            tabs: !self.tabs.read(cx).model().is_empty(),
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

    fn focus_area(&mut self, area: Area, window: &mut Window, cx: &mut Context<Self>) {
        match area {
            Area::Overview => self.showing_hosts = true,
            Area::TabBar | Area::Terminal => self.showing_hosts = false,
            Area::Notices => {}
        }
        let handle = match area {
            Area::Notices => self.focus.notices.clone(),
            Area::Overview => self.focus.overview.clone(),
            Area::TabBar => self.focus.tab_bar.clone(),
            Area::Terminal => self
                .tabs
                .read(cx)
                .active_terminal_focus(cx)
                .unwrap_or_else(|| self.focus.terminal.clone()),
        };
        window.focus(&handle, cx);
        cx.notify();
    }

    fn cycle_focus(
        &mut self,
        _: &act::workspace::CycleFocus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = focus::cycle(self.focused_area(window, cx), self.available(cx));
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
        self.switcher = None;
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

    fn toggle_switcher(
        &mut self,
        _: &act::host_switcher::Toggle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette = None;
        if self.switcher.take().is_some() {
            self.focus_area(Area::Overview, window, cx);
            cx.notify();
            return;
        }
        let overview = self.overview.read(cx);
        let hosts = overview
            .model()
            .inventory()
            .map_or_else(Vec::new, |i| i.hosts.clone());
        let os_user = overview.os_user().to_owned();
        let i18n = std::rc::Rc::clone(&self.state.i18n);
        let recency = self.state.history.recency();
        let view = cx.new(|cx| HostSwitcherView::new(&hosts, recency, &os_user, i18n, window, cx));
        let sub = cx.subscribe_in(
            &view,
            window,
            |this: &mut Self, _, event: &SwitcherEvent, window, cx| {
                this.switcher = None;
                this.focus_area(Area::Overview, window, cx);
                if let SwitcherEvent::Connect(id) = event {
                    this.connect(id, window, cx);
                }
                cx.notify();
            },
        );
        self.switcher = Some((view, sub));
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
                available: matches!(
                    a.id,
                    "hosts::Focus"
                        | "workspace::CycleFocus"
                        | "app::Quit"
                        | "host_switcher::Toggle"
                        | "tabs::Next"
                        | "tabs::Prev"
                        | "tabs::Close"
                        | "tabs::Reconnect"
                        | "terminal::Copy"
                        | "terminal::Paste"
                        | "app::Settings"
                        | "hosts::CycleGrouping"
                        | "hosts::EditTags"
                ),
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
        let overview = self.overview.clone();
        let has_tabs = !self.tabs.read(cx).model().is_empty();
        let show_overview = self.showing_hosts || !has_tabs;
        let mut root = div()
            .id("rooty-root")
            .key_context("Workspace")
            .on_action(cx.listener(Self::cycle_focus))
            .on_action(cx.listener(Self::focus_hosts))
            .on_action(cx.listener(Self::toggle_palette))
            .on_action(cx.listener(Self::toggle_switcher))
            .on_action(
                cx.listener(|this, _: &act::metrics::AnnounceSummary, window, cx| {
                    this.announce_summary(window, cx);
                }),
            )
            .on_action(
                cx.listener(|this, _: &act::metrics::TogglePause, window, cx| {
                    this.toggle_metrics_pause(window, cx);
                }),
            )
            .on_action(cx.listener(Self::show_welcome))
            .on_action(cx.listener(|this, _: &act::app::Quit, window, cx| this.quit(window, cx)))
            .on_action(cx.listener(|this, _: &act::app::Settings, window, cx| {
                this.open_settings(window, cx);
            }))
            .on_action(cx.listener(|this, _: &act::hosts::CycleGrouping, _, cx| {
                this.overview.update(cx, OverviewView::cycle_grouping);
            }))
            .on_action(cx.listener(|this, _: &act::hosts::EditTags, window, cx| {
                if let Some(id) = this.overview.read(cx).selected_host() {
                    this.edit_tags(&id, window, cx);
                }
            }))
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .children(notices)
            .children(self.welcome.as_ref().map(|(w, _)| w.clone()))
            .when(show_overview, |d| d.child(overview))
            .child(crate::views::status_area::render(
                &self.status_text,
                &self.status_focus,
                &SharedString::from(self.state.i18n.tr("metrics-status-area", &[])),
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .when(!show_overview, |d| d.flex_1().min_h_0())
                    .child(self.tabs.clone()),
            );
        if let Some((switcher, _)) = &self.switcher {
            root = root.child(
                div()
                    .absolute()
                    .top_8()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(switcher.clone()),
            );
        }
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
