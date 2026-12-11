//! The welcome panel (FR-031, FR-032, FR-033a): a dismissible region above the overview, not
//! a dialog, so the hosts are usable at once.

use std::rc::Rc;

use gpui::{
    Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div,
};
use gpui_component::{ActiveTheme as _, button::Button, checkbox::Checkbox};

use crate::actions;
use crate::i18n::I18n;
use crate::welcome::{ConfigLine, TIPS, Welcome};

/// Choices made in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeEvent {
    /// The crash reports checkbox changed.
    CrashReports(bool),
    /// The link handler checkbox changed.
    LinkHandler(bool),
    /// Closed.
    Closed,
}

/// Panel view.
pub struct WelcomeView {
    model: Welcome,
    i18n: Rc<I18n>,
    focus: FocusHandle,
}

impl EventEmitter<WelcomeEvent> for WelcomeView {}

impl Focusable for WelcomeView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl WelcomeView {
    /// A panel showing `model`.
    pub fn new(model: Welcome, i18n: Rc<I18n>, cx: &mut Context<Self>) -> Self {
        Self {
            model,
            i18n,
            focus: cx.focus_handle(),
        }
    }

    /// The panel's state.
    #[must_use]
    pub fn model(&self) -> &Welcome {
        &self.model
    }

    /// Mutable panel state (the root applies choices through it).
    pub fn model_mut(&mut self) -> &mut Welcome {
        &mut self.model
    }

    fn shortcut(id: &str) -> String {
        actions::find(id)
            .and_then(|a| a.shortcut(cfg!(target_os = "macos")))
            .unwrap_or_default()
            .to_owned()
    }
}

impl Render for WelcomeView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let i18n = Rc::clone(&self.i18n);
        let config = match &self.model.config {
            ConfigLine::Found(path) => {
                i18n.tr_text("welcome-config-found", &[("path", path.clone())])
            }
            ConfigLine::Missing(path) => {
                i18n.tr_text("welcome-config-missing", &[("path", path.clone())])
            }
        };
        let crash = Checkbox::new("welcome-crash-reports")
            .label(SharedString::from(i18n.tr("welcome-crash-reports", &[])))
            .checked(self.model.crash_reports)
            .on_click(cx.listener(|_, checked: &bool, _, cx| {
                cx.emit(WelcomeEvent::CrashReports(*checked));
            }));
        let tip_args = |id: &str| -> Vec<(&'static str, String)> {
            match id {
                "welcome-tip-switcher" => {
                    vec![("switcher", Self::shortcut("host_switcher::Toggle"))]
                }
                "welcome-tip-focus" => vec![("focus", Self::shortcut("workspace::CycleFocus"))],
                _ => Vec::new(),
            }
        };
        let tips = div()
            .id("welcome-tips")
            .role(Role::List)
            .aria_label(SharedString::from(i18n.tr("welcome-tips", &[])))
            .flex()
            .flex_col()
            .gap_1()
            .children(TIPS.iter().enumerate().map(|(i, id)| {
                div()
                    .id(("welcome-tip", i))
                    .role(Role::ListItem)
                    .text_sm()
                    .child(i18n.tr_text(id, &tip_args(id)))
            }));
        let mut panel = div()
            .id("welcome")
            .role(Role::Region)
            .aria_label(SharedString::from(i18n.tr("welcome-title", &[])))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, e: &gpui::KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    cx.emit(WelcomeEvent::Closed);
                    cx.stop_propagation();
                }
            }))
            .m_2()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .child(
                div()
                    .id("welcome-heading")
                    .role(Role::Heading)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(i18n.tr("welcome-title", &[])),
            )
            .child(div().text_sm().child(config))
            .child(crash)
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(i18n.tr("welcome-crash-reports-detail", &[])),
            );
        if let Some(checked) = self.model.link_handler {
            panel = panel.child(
                Checkbox::new("welcome-link-handler")
                    .label(SharedString::from(i18n.tr("welcome-link-handler", &[])))
                    .checked(checked)
                    .on_click(cx.listener(|_, checked: &bool, _, cx| {
                        cx.emit(WelcomeEvent::LinkHandler(*checked));
                    })),
            );
        }
        panel.child(tips).child(
            div().flex().justify_end().child(
                Button::new("welcome-close")
                    .label(SharedString::from(i18n.tr("welcome-close", &[])))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(WelcomeEvent::Closed))),
            ),
        )
    }
}
