//! Host details in a side sheet (FR-004, FR-016c): effective settings, where the host is
//! defined, the `Match` note, the host-key explanation, and `ssh -G` on request.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};
use gpui_component::{ActiveTheme as _, WindowExt as _, button::Button};
use rooty_inventory::Host;
use rooty_ssh::command::{Sandbox, SshCommand};

use crate::host_details::{
    SSH_G_TIMEOUT, SshG, policy_explanation_id, rows, run_ssh_g, source_text,
};
use crate::host_history::HistoryRow;
use crate::i18n::I18n;
use crate::metrics_controls::Scope;
use crate::metrics_display::DetailRow;
use crate::views::host_card::host_key_marker;
use crate::views::host_history::{self, OnClear};
use crate::views::metrics_controls::{MetricsAction, Send as MetricsSend};
use rooty_metrics::registry::MetricKind;

/// What the root view adds to the details: history and saved secrets.
pub struct DetailsExtras {
    /// The host's history rows, newest first.
    pub history: Vec<HistoryRow>,
    /// Saved-secret line.
    pub saved_secrets: String,
    /// Clears the host's history.
    pub on_clear_history: Option<OnClear>,
    /// Removes the host's saved secrets.
    pub on_remove_secrets: Option<OnClear>,
    /// Aliases removed from the config in the last 30 days whose settings can be copied
    /// here ("Copy settings from…", FR-038).
    pub copy_from: Vec<String>,
    /// Copies the settings of the given alias onto this host.
    pub on_copy_from: Option<OnCopyFrom>,
}

/// Called with the alias whose settings are copied.
pub type OnCopyFrom = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// One alert threshold of the host, and whether the host sets it itself (FR-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThresholdLine {
    /// The metric.
    pub kind: MetricKind,
    /// The threshold in force, percent.
    pub value: u8,
    /// The host overrides the global value.
    pub overridden: bool,
}

/// The metrics part of the details.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetricsPanel {
    /// Metrics are on for this host.
    pub enabled: bool,
    /// State, mode, last values and errors.
    pub rows: Vec<DetailRow>,
    /// The thresholds in force.
    pub thresholds: Vec<ThresholdLine>,
}

/// Where the host comes from and what the root view adds.
pub struct DetailsContext {
    /// The SSH config file in use.
    pub config_path: PathBuf,
    /// Home folder.
    pub home: PathBuf,
    /// The OS user (default `User`).
    pub os_user: String,
    /// History and saved secrets.
    pub extras: DetailsExtras,
    /// Metrics state and thresholds.
    pub metrics: MetricsPanel,
    /// Receives the threshold controls' requests.
    pub on_metrics: Option<MetricsSend>,
}

/// The details content (lives inside the sheet).
pub struct HostDetailsView {
    host: Host,
    config_path: PathBuf,
    home: PathBuf,
    os_user: String,
    i18n: Rc<I18n>,
    ssh_g: SshG,
    extras: DetailsExtras,
    metrics: MetricsPanel,
    on_metrics: Option<MetricsSend>,
}

impl HostDetailsView {
    /// New metrics state: the section is redrawn.
    pub fn set_metrics(&mut self, panel: MetricsPanel, cx: &mut Context<Self>) {
        if self.metrics != panel {
            self.metrics = panel;
            cx.notify();
        }
    }

    fn metrics_section(&self, i18n: &I18n) -> Option<gpui::AnyElement> {
        if !self.metrics.enabled && self.metrics.rows.is_empty() {
            return None;
        }
        let mut section = div()
            .id("details-metrics")
            .role(Role::Group)
            .aria_label(SharedString::from(i18n.tr("details-metrics-title", &[])))
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(i18n.tr("details-metrics-title", &[])),
            );
        for (i, r) in self.metrics.rows.iter().enumerate() {
            section = section.child(row(i18n.tr(r.label_id, &[]), r.value.clone(), i));
        }
        for (i, t) in self.metrics.thresholds.iter().enumerate() {
            section = section.child(self.threshold_row(*t, i, i18n));
        }
        Some(section.into_any_element())
    }

    /// "Copy settings from…": one button per recently removed alias (FR-038).
    fn copy_from_section(&self, i18n: &I18n) -> Option<gpui::AnyElement> {
        let on_copy = self.extras.on_copy_from.clone()?;
        if self.extras.copy_from.is_empty() {
            return None;
        }
        let buttons = self.extras.copy_from.iter().enumerate().map(|(i, alias)| {
            let (on_copy, from) = (Rc::clone(&on_copy), alias.clone());
            Button::new(("copy-settings-from", i))
                .label(SharedString::from(alias.clone()))
                .on_click(move |_, window, cx| on_copy(&from, window, cx))
        });
        Some(
            div()
                .id("copy-settings-from")
                .role(Role::Group)
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(i18n.tr("details-copy-settings", &[])),
                )
                .child(
                    div()
                        .text_sm()
                        .child(i18n.tr("details-copy-settings-note", &[])),
                )
                .child(div().flex().flex_wrap().gap_2().children(buttons))
                .into_any_element(),
        )
    }

    fn threshold_row(&self, t: ThresholdLine, i: usize, i18n: &I18n) -> gpui::AnyElement {
        let metric = i18n.tr(t.kind.label_id(), &[]);
        let mut value = i18n.tr_text(
            "metrics-threshold-line",
            &[("metric", metric.clone()), ("value", t.value.to_string())],
        );
        if !t.overridden {
            value = format!("{value} {}", i18n.tr("metrics-threshold-default", &[]));
        }
        let host = self.host.id.clone();
        let button = |id: &'static str, label: String, spoken: String, to: Option<i64>| {
            let (send, host) = (self.on_metrics.clone(), host.clone());
            Button::new((id, i))
                .label(SharedString::from(label))
                .accessibility_label(SharedString::from(spoken))
                .on_click(move |_, window, cx| {
                    if let Some(send) = &send {
                        send(
                            MetricsAction::SetThreshold(Scope::Host(host.clone()), t.kind, to),
                            window,
                            cx,
                        );
                    }
                })
        };
        let value_now = i64::from(t.value);
        let mut line = div().flex().items_center().gap_2().text_sm().child(value);
        if t.value > 50 {
            line = line.child(button(
                "threshold-down",
                i18n.tr("metrics-threshold-down", &[]),
                i18n.tr_text("metrics-threshold-lower", &[("metric", metric.clone())]),
                Some(value_now - 5),
            ));
        }
        if t.value < 100 {
            line = line.child(button(
                "threshold-up",
                i18n.tr("metrics-threshold-up", &[]),
                i18n.tr_text("metrics-threshold-raise", &[("metric", metric.clone())]),
                Some((value_now + 5).min(100)),
            ));
        }
        if t.overridden {
            line = line.child(button(
                "threshold-reset",
                i18n.tr("metrics-threshold-reset-short", &[]),
                i18n.tr_text("metrics-threshold-reset", &[("metric", metric)]),
                None,
            ));
        }
        line.into_any_element()
    }

    fn run_ssh_g(&mut self, cx: &mut Context<Self>) {
        if self.ssh_g == SshG::Running {
            return;
        }
        self.ssh_g = SshG::Running;
        cx.notify();
        let command = SshCommand::new(Sandbox::current())
            .config_choice(
                &self.config_path,
                &crate::config_watch::ssh_dir(&self.home).join("config"),
            )
            .print_config(&self.host.id);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { run_ssh_g(&command, SSH_G_TIMEOUT) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.ssh_g = result;
                cx.notify();
            });
        })
        .detach();
    }

    fn ssh_g_section(&self, i18n: &I18n, cx: &mut Context<Self>) -> gpui::AnyElement {
        let theme = cx.theme().clone();
        match &self.ssh_g {
            SshG::NotRun => Button::new("ssh-g")
                .label(SharedString::from(i18n.tr("ssh-g-run", &[])))
                .on_click(cx.listener(|this, _, _, cx| this.run_ssh_g(cx)))
                .into_any_element(),
            SshG::Running => div()
                .id("ssh-g-status")
                .role(Role::Status)
                .child(i18n.tr("ssh-g-running", &[]))
                .into_any_element(),
            SshG::Failed(e) => {
                let (id, args) = e.message();
                div()
                    .id("ssh-g-error")
                    .role(Role::Alert)
                    .text_sm()
                    .text_color(theme.danger)
                    .child(i18n.tr_text(id, &args))
                    .into_any_element()
            }
            SshG::Done(pairs) => div()
                .id("ssh-g-result")
                .role(Role::Table)
                .aria_label(SharedString::from(i18n.tr("ssh-g-title", &[])))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(i18n.tr("ssh-g-title", &[])),
                )
                .children(
                    pairs
                        .iter()
                        .enumerate()
                        .map(|(i, (k, v))| row(k.clone(), v.clone(), 1000 + i)),
                )
                .into_any_element(),
        }
    }
}

fn row(label: String, value: String, index: usize) -> impl IntoElement {
    div()
        .id(("detail", index))
        .role(Role::Row)
        .flex()
        .gap_3()
        .child(
            div()
                .id(("detail-label", index))
                .role(Role::RowHeader)
                .w(px(190.))
                .flex_shrink_0()
                .text_sm()
                .child(label),
        )
        .child(
            div()
                .id(("detail-value", index))
                .role(Role::Cell)
                .text_sm()
                .child(value),
        )
}

impl Render for HostDetailsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let i18n = Rc::clone(&self.i18n);
        let theme = cx.theme().clone();
        let host = &self.host;
        let mut body = div().flex().flex_col().gap_3();
        body = body.child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(i18n.tr_text(
                    "details-defined-in",
                    &[("source", source_text(host, &self.home))],
                )),
        );
        if let (Some(marker), Some(explain)) = (
            host_key_marker(host.host_key_policy, &i18n),
            policy_explanation_id(host.host_key_policy),
        ) {
            body = body.child(
                div()
                    .id("host-key-policy")
                    .role(Role::Note)
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.warning)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(marker))
                    .child(div().text_sm().child(i18n.tr(explain, &[]))),
            );
        }
        if host.match_dependent {
            body = body.child(
                div()
                    .id("match-note")
                    .role(Role::Note)
                    .text_sm()
                    .child(i18n.tr("host-match-note", &[])),
            );
        }
        let settings = rows(host, &self.os_user);
        body = body.child(
            div()
                .id("effective-settings")
                .role(Role::Table)
                .flex()
                .flex_col()
                .gap_1()
                .children(
                    settings
                        .into_iter()
                        .enumerate()
                        .map(|(i, r)| row(i18n.tr(r.label_id, &[]), r.value, i)),
                ),
        );
        let ssh_g = self.ssh_g_section(&i18n, cx);
        body = body.children(self.metrics_section(&i18n));
        body.child(ssh_g)
            .child(
                div()
                    .id("saved-secrets")
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_sm()
                    .child(self.extras.saved_secrets.clone())
                    .children(self.extras.on_remove_secrets.clone().map(|on_remove| {
                        Button::new("remove-secrets")
                            .label(SharedString::from(i18n.tr("credentials-remove", &[])))
                            .on_click(move |_, window, cx| on_remove(window, cx))
                    })),
            )
            .children(self.copy_from_section(&i18n))
            .child(host_history::section(
                &self.extras.history,
                &i18n,
                self.extras.on_clear_history.clone(),
                cx,
            ))
    }
}

/// Opens the details sheet for `host`.
pub fn open(
    host: Host,
    ctx: DetailsContext,
    i18n: &Rc<I18n>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<HostDetailsView> {
    let title = SharedString::from(host.id.clone());
    let view: Entity<HostDetailsView> = cx.new(|_| HostDetailsView {
        host,
        config_path: ctx.config_path,
        home: ctx.home,
        os_user: ctx.os_user,
        i18n: Rc::clone(i18n),
        ssh_g: SshG::NotRun,
        extras: ctx.extras,
        metrics: ctx.metrics,
        on_metrics: ctx.on_metrics,
    });
    let shown = view.clone();
    window.open_sheet(cx, move |sheet, _, _| {
        sheet.title(title.clone()).size(px(520.)).child(
            div()
                .id("host-details")
                .overflow_y_scroll()
                .child(view.clone()),
        )
    });
    shown
}
