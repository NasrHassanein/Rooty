//! The settings sheet (`app::Settings`): a page list and the chosen page. User Story 2 adds
//! the Terminal and Saved credentials pages; later stories add theirs.
//!
//! The sheet edits a copy of the terminal settings and reports every change with
//! [`SettingsEvent::Terminal`]; the root view stores and saves it.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::{ActiveTheme as _, Selectable as _, WindowExt as _};
use rooty_settings::settings::{DEFAULT_NAME, TerminalSettings};
use rooty_settings::themes::Library;

use crate::i18n::I18n;
use crate::sessions::Services;

/// The pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Appearance, closing, updates, logging.
    General,
    /// Terminal appearance and behavior.
    Terminal,
    /// Saved credentials.
    Credentials,
    /// Keyboard shortcuts.
    Keymap,
    /// Privacy and data: crash reports, Reset.
    Data,
}

/// What the root view must apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsEvent {
    /// New terminal settings (store and save).
    Terminal(TerminalSettings),
    /// A theme was imported (reload the theme library).
    ThemesChanged,
    /// New shortcut overrides (store, save, bind the keys again).
    Keymap(rooty_settings::keymap::Keymap),
    /// The General page changed.
    General(crate::settings_general::General),
    /// Crash reporting was switched.
    CrashReports(bool),
    /// The user asked for Reset Rooty… (the owner confirms and carries it out).
    AskReset,
}

/// A status or error line under the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::views) enum Message {
    /// Something worked.
    Info(String),
    /// Something was refused.
    Error(String),
}

/// What the sheet starts from.
pub struct SettingsSetup {
    /// Current terminal settings.
    pub terminal: TerminalSettings,
    /// Themes.
    pub themes: Library,
    /// Session services (credentials page), if `ssh` was found.
    pub services: Option<Rc<Services>>,
    /// Aliases in the current SSH config (orphan marks).
    pub aliases: HashSet<String>,
    /// Where imported themes are stored.
    pub themes_dir: std::path::PathBuf,
    /// The shortcut overrides.
    pub keymap: rooty_settings::keymap::Keymap,
    /// Crash reporting is on.
    pub crash_reports: bool,
    /// The General page's values.
    pub general: crate::settings_general::General,
    /// What the General page needs to know about this machine.
    pub general_env: crate::settings_general::Env,
    /// Texts.
    pub i18n: Rc<I18n>,
}

/// The sheet content.
pub struct SettingsView {
    pub(in crate::views) page: Page,
    pub(in crate::views) terminal: TerminalSettings,
    pub(in crate::views) themes: Library,
    pub(in crate::views) services: Option<Rc<Services>>,
    pub(in crate::views) aliases: HashSet<String>,
    pub(in crate::views) themes_dir: std::path::PathBuf,
    pub(in crate::views) i18n: Rc<I18n>,
    /// The profile being edited.
    pub(in crate::views) profile: String,
    pub(in crate::views) font_family: Entity<InputState>,
    pub(in crate::views) scrollback: Entity<InputState>,
    pub(in crate::views) new_profile: Entity<InputState>,
    pub(in crate::views) message: Option<Message>,
    pub(in crate::views) keymap: rooty_settings::keymap::Keymap,
    pub(in crate::views) known: Vec<rooty_settings::keymap::Known>,
    pub(in crate::views) keymap_input: Entity<InputState>,
    pub(in crate::views) keymap_editing: Option<&'static str>,
    pub(in crate::views) keymap_note: Option<String>,
    pub(in crate::views) crash_reports: bool,
    pub(in crate::views) general: crate::settings_general::General,
    pub(in crate::views) general_env: crate::settings_general::Env,
    _inputs: Vec<Subscription>,
}

impl EventEmitter<SettingsEvent> for SettingsView {}

impl SettingsView {
    /// The sheet content on `page`.
    pub fn new(
        setup: SettingsSetup,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let i18n = setup.i18n;
        let profile = setup.terminal.default_profile.clone();
        let family_placeholder = SharedString::from(i18n.tr("terminal-settings-font-default", &[]));
        let font_family = cx.new(|cx| InputState::new(window, cx).placeholder(family_placeholder));
        let scrollback = cx.new(|cx| InputState::new(window, cx));
        let name_placeholder = SharedString::from(i18n.tr("terminal-settings-profile-name", &[]));
        let new_profile = cx.new(|cx| InputState::new(window, cx).placeholder(name_placeholder));
        let keymap_input = cx.new(|cx| InputState::new(window, cx));
        let inputs = vec![
            cx.subscribe_in(
                &font_family,
                window,
                |this: &mut Self, input, e: &InputEvent, _, cx| {
                    if matches!(e, InputEvent::Change) {
                        let family = input.read(cx).value().trim().to_owned();
                        this.edit_profile(|p| p.font_family = family, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &scrollback,
                window,
                |this: &mut Self, input, e: &InputEvent, window, cx| match e {
                    InputEvent::Change => cx.notify(),
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        let typed = input.read(cx).value().trim().replace([',', '.', ' '], "");
                        if let Ok(n) = typed.parse::<i64>() {
                            let i18n = Rc::clone(&this.i18n);
                            let (lines, _) = crate::settings_terminal::set_scrollback(
                                &mut this.terminal,
                                n,
                                &i18n,
                            );
                            input.update(cx, |i, cx| i.set_value(lines.to_string(), window, cx));
                            this.changed(cx);
                        }
                    }
                    InputEvent::Focus => {}
                },
            ),
        ];
        let mut me = Self {
            page,
            terminal: setup.terminal,
            themes: setup.themes,
            services: setup.services,
            aliases: setup.aliases,
            themes_dir: setup.themes_dir,
            i18n,
            profile,
            font_family,
            scrollback,
            new_profile,
            message: None,
            keymap: setup.keymap,
            known: crate::actions::known(),
            keymap_input,
            keymap_editing: None,
            keymap_note: None,
            crash_reports: setup.crash_reports,
            general: setup.general,
            general_env: setup.general_env,
            _inputs: inputs,
        };
        me.sync_inputs(window, cx);
        me
    }

    /// Puts the edited profile's values and the scrollback into the text fields.
    pub(in crate::views) fn sync_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let family = self.current_profile().font_family;
        let lines = self.terminal.scrollback_lines.to_string();
        self.font_family
            .update(cx, |i, cx| i.set_value(family, window, cx));
        self.scrollback
            .update(cx, |i, cx| i.set_value(lines, window, cx));
    }

    /// The profile being edited (defaults if it vanished).
    pub(in crate::views) fn current_profile(&self) -> rooty_settings::settings::Profile {
        self.terminal
            .profiles
            .get(&self.profile)
            .or_else(|| self.terminal.profiles.get(DEFAULT_NAME))
            .cloned()
            .unwrap_or_default()
    }

    /// Changes the edited profile.
    pub(in crate::views) fn edit_profile(
        &mut self,
        change: impl FnOnce(&mut rooty_settings::settings::Profile),
        cx: &mut Context<Self>,
    ) {
        let mut p = self.current_profile();
        change(&mut p);
        let (name, i18n) = (self.profile.clone(), Rc::clone(&self.i18n));
        match crate::settings_terminal::update_profile(&mut self.terminal, &name, p, &i18n) {
            Ok(()) => self.changed(cx),
            Err(e) => self.message = Some(Message::Error(e)),
        }
        cx.notify();
    }

    /// Reports the settings to the root view.
    pub(in crate::views) fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(SettingsEvent::Terminal(self.terminal.clone()));
        cx.notify();
    }

    fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut nav = div()
            .id("settings-pages")
            .role(Role::TabList)
            .flex()
            .flex_col()
            .gap_1()
            .w(px(180.))
            .flex_shrink_0();
        for (page, id) in [
            (Page::General, "settings-page-general"),
            (Page::Terminal, "settings-page-terminal"),
            (Page::Credentials, "settings-page-credentials"),
            (Page::Keymap, "settings-page-keymap"),
            (Page::Data, "settings-page-data"),
        ] {
            nav = nav.child(
                Button::new(id)
                    .ghost()
                    .selected(self.page == page)
                    .label(SharedString::from(self.i18n.tr(id, &[])))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.page = page;
                        this.message = None;
                        cx.notify();
                    })),
            );
        }
        nav
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let content = match self.page {
            Page::General => self.general_page(cx).into_any_element(),
            Page::Terminal => self.terminal_page(window, cx).into_any_element(),
            Page::Credentials => self.credentials_page(cx).into_any_element(),
            Page::Keymap => self.keymap_page(cx).into_any_element(),
            Page::Data => self.data_page(cx).into_any_element(),
        };
        let message = self.message.clone().map(|m| {
            let (role, color, text) = match m {
                Message::Info(t) => (Role::Status, theme.foreground, t),
                Message::Error(t) => (Role::Alert, theme.danger, t),
            };
            div()
                .id("settings-message")
                .role(role)
                .text_sm()
                .text_color(color)
                .child(text)
        });
        div()
            .id("settings")
            .flex()
            .gap_4()
            .size_full()
            .child(self.nav(cx))
            .child(
                div()
                    .id("settings-page")
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .overflow_y_scroll()
                    .children(message)
                    .child(content),
            )
    }
}

/// Opens the settings sheet.
pub fn open(view: Entity<SettingsView>, i18n: &I18n, window: &mut Window, cx: &mut App) {
    let title = SharedString::from(i18n.tr("settings-title", &[]));
    window.open_sheet(cx, move |sheet, _, _| {
        sheet
            .title(title.clone())
            .size(px(860.))
            .child(view.clone())
    });
}

/// A labeled settings row.
pub(in crate::views) fn field(label: String, control: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(div().w(px(200.)).flex_shrink_0().text_sm().child(label))
        .child(control)
}

/// A section heading.
pub(in crate::views) fn heading(text: String) -> impl IntoElement {
    div()
        .pt_2()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(text)
}
