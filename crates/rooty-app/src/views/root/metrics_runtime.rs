//! Live metrics in the main window (FR-018–FR-025): a one-second timer that asks the hub what
//! to probe, probes in the background, applies the user's metrics controls, keeps the status
//! summary and the two metrics notices up to date, and pushes every change to the overview and
//! the open details sheet. Nothing here announces anything by itself (FR-010b).

use std::time::{Instant, SystemTime};

use gpui::{AppContext as _, Context, SharedString, Window};
use rooty_inventory::grouping::host_group_keys;
use rooty_metrics::probe::{self, Failure, Outcome};
use rooty_metrics::resolve::{HostScope, resolve};
use rooty_metrics::state::ProbeState;
use rooty_metrics::thresholds::of;

use super::RootView;
use crate::connect::probe_command;
use crate::metrics_controls::{
    self as controls, ControlError, set_enabled, set_interval, set_paused, set_power_saving,
    set_threshold,
};
use crate::metrics_display::{details_rows, summary_text};
use crate::notices::{NoticeContent, NoticeKind};
use crate::power;
use crate::views::host_details::{MetricsPanel, ThresholdLine};
use crate::views::metrics_controls::MetricsAction;

/// How often the timer looks for due probes.
const TICK: std::time::Duration = std::time::Duration::from_secs(1);
/// How many ticks between looks at the known-hosts files of hosts with a changed key.
const KNOWN_HOSTS_EVERY: u64 = 5;

impl RootView {
    /// Starts the timers: probes and display every second, power state every few seconds.
    pub(super) fn start_metrics(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut ticks: u64 = 0;
            loop {
                cx.background_executor().timer(TICK).await;
                ticks += 1;
                if this
                    .update(cx, |this, cx| this.metrics_tick(ticks, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                let state = cx.background_spawn(power::read()).await;
                let alive = this
                    .update(cx, |this, cx| {
                        if state != this.power {
                            this.power = state;
                            this.apply_metrics(cx);
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
                cx.background_executor().timer(power::POLL_EVERY).await;
            }
        })
        .detach();
    }

    fn metrics_now(&self) -> rooty_metrics::Mono {
        self.metrics_epoch.elapsed()
    }

    /// Every host with the groups it is in, for resolving group settings.
    fn metrics_scopes(&self, cx: &gpui::App) -> Vec<HostScope> {
        self.overview
            .read(cx)
            .model()
            .inventory()
            .map_or_else(Vec::new, |inv| {
                inv.hosts
                    .iter()
                    .map(|h| HostScope {
                        alias: h.id.clone(),
                        groups: host_group_keys(h),
                    })
                    .collect()
            })
    }

    /// Settings, hosts or power changed: re-plan the probes and refresh what is shown.
    pub(super) fn apply_metrics(&mut self, cx: &mut Context<Self>) {
        let scopes = self.metrics_scopes(cx);
        let now = self.metrics_now();
        self.metrics
            .apply(now, &self.state.prefs.metrics, &scopes, self.power);
        let settings = self.state.prefs.metrics.clone();
        self.overview
            .update(cx, |o, cx| o.set_metrics_settings(settings, cx));
        self.push_metrics(cx);
    }

    fn metrics_tick(&mut self, ticks: u64, cx: &mut Context<Self>) {
        let now = self.metrics_now();
        for alias in self.metrics.due(now, SystemTime::now()) {
            self.start_probe(alias, cx);
        }
        if ticks.is_multiple_of(KNOWN_HOSTS_EVERY) {
            self.check_known_hosts(cx);
        }
        self.push_metrics(cx);
    }

    fn start_probe(&mut self, alias: String, cx: &mut Context<Self>) {
        let host = self
            .overview
            .read(cx)
            .model()
            .inventory()
            .and_then(|i| i.get(&alias))
            .cloned();
        let (Some(host), Some(services)) = (host, self.services.clone()) else {
            // No such host any more, or no usable ssh: nothing to run.
            let outcome = Outcome::Failure(Failure {
                state: ProbeState::Unavailable,
                reason: self.state.i18n.tr("metrics-no-ssh", &[]),
                hop: None,
            });
            self.metrics_done(&alias, &outcome, cx);
            return;
        };
        let command = probe_command(&host, &services.ctx);
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_spawn(async move {
                    match probe::run(&command, probe::SCRIPT, probe::TIMEOUT) {
                        Ok(raw) => probe::classify(&raw),
                        Err(e) => Outcome::Failure(Failure {
                            state: ProbeState::Unavailable,
                            reason: e.to_string(),
                            hop: None,
                        }),
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| this.metrics_done(&alias, &outcome, cx));
        })
        .detach();
    }

    fn metrics_done(&mut self, alias: &str, outcome: &Outcome, cx: &mut Context<Self>) {
        let now = self.metrics_now();
        self.metrics
            .complete(alias, outcome, now, SystemTime::now());
        self.push_metrics(cx);
    }

    /// A changed host key keeps probes paused until the known-hosts file changes (FR-016b).
    fn check_known_hosts(&mut self, cx: &mut Context<Self>) {
        let changed = self.metrics.host_key_changed();
        if changed.is_empty() {
            return;
        }
        let frame = self.metrics.frame(self.metrics_now());
        let overview = self.overview.read(cx);
        let Some(inv) = overview.model().inventory() else {
            return;
        };
        // Host-specific known-hosts files are not tracked: the user's own file is the one
        // `ssh-keygen -R` and "trust the new key" change.
        let file = crate::config_watch::ssh_dir(&self.home).join("known_hosts");
        let modified_at = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        let mut resume = Vec::new();
        for alias in changed {
            let (Some(_), Some(snap)) = (inv.get(&alias), frame.get(&alias)) else {
                continue;
            };
            let Some(since) = snap.attempted_at.map(|a| a.wall) else {
                continue;
            };
            if modified_at.is_some_and(|m| m > since) {
                resume.push(alias);
            }
        }
        for alias in resume {
            self.metrics.check_again(&alias);
        }
    }

    /// Hands the latest metrics to the views and keeps the notices in step.
    pub(super) fn push_metrics(&mut self, cx: &mut Context<Self>) {
        let now = self.metrics_now();
        let frame = self.metrics.frame(now);
        self.status_text = SharedString::from(summary_text(&frame, &self.state.i18n));
        self.overview
            .update(cx, |o, cx| o.set_metrics(frame.clone(), cx));
        self.push_details(&frame, cx);
        self.sync_metrics_notices(cx);
        cx.notify();
    }

    fn sync_metrics_notices(&mut self, cx: &mut Context<Self>) {
        let slowed = self.metrics.stretch_notice();
        if slowed != self.raised_slowed {
            self.raised_slowed = slowed;
            match slowed {
                Some(n) => {
                    let content = NoticeContent::new("notice-metrics-slowed")
                        .arg("configured", n.configured_secs.to_string())
                        .arg("actual", n.actual_secs.to_string());
                    self.raise(NoticeKind::MetricsSlowed, content, cx);
                }
                None => {
                    self.state.notices.clear(NoticeKind::MetricsSlowed);
                }
            }
        }
        let keys = self.metrics.host_key_changed();
        if keys != self.raised_key_hosts {
            if keys.is_empty() {
                self.state.notices.clear(NoticeKind::HostKeyChanged);
            } else {
                let content = NoticeContent::new("notice-host-key-changed")
                    .arg("count", keys.len().to_string())
                    .arg("hosts", keys.join(", "));
                self.raise(NoticeKind::HostKeyChanged, content, cx);
            }
            self.raised_key_hosts = keys;
        }
    }

    /// The metrics section of the host details.
    pub(super) fn details_panel(&self, alias: &str, cx: &gpui::App) -> MetricsPanel {
        let scopes = self.metrics_scopes(cx);
        let settings = &self.state.prefs.metrics;
        let plan = scopes
            .iter()
            .find(|s| s.alias == alias)
            .map(|s| resolve(settings, s));
        let frame = self.metrics.frame(self.metrics_now());
        let rows = frame
            .get(alias)
            .map_or_else(Vec::new, |s| details_rows(s, frame.now, &self.state.i18n));
        let own = settings.hosts.get(alias).map(|h| h.thresholds);
        let thresholds = plan.as_ref().map_or_else(Vec::new, |p| {
            [
                rooty_metrics::registry::MetricKind::Cpu,
                rooty_metrics::registry::MetricKind::Memory,
                rooty_metrics::registry::MetricKind::Disk,
            ]
            .into_iter()
            .filter_map(|kind| {
                let value = of(&p.thresholds, kind)?;
                let overridden = own.is_some_and(|t| match kind {
                    rooty_metrics::registry::MetricKind::Cpu => t.cpu.is_some(),
                    rooty_metrics::registry::MetricKind::Memory => t.memory.is_some(),
                    _ => t.disk.is_some(),
                });
                Some(ThresholdLine {
                    kind,
                    value,
                    overridden,
                })
            })
            .collect()
        });
        MetricsPanel {
            enabled: plan.is_some_and(|p| p.enabled),
            rows,
            thresholds,
        }
    }

    fn push_details(&mut self, frame: &crate::metrics_hub::Frame, cx: &mut Context<Self>) {
        let Some((alias, view)) = self.details.clone() else {
            return;
        };
        let Some(view) = view.upgrade() else {
            self.details = None;
            return;
        };
        let _ = frame;
        let panel = self.details_panel(&alias, cx);
        view.update(cx, |v, cx| v.set_metrics(panel, cx));
    }

    /// Applies a metrics control. Refusals (the 500-host limit, bad values) are explained.
    pub(super) fn metrics_action(
        &mut self,
        action: MetricsAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let scopes = self.metrics_scopes(cx);
        let result = match action {
            MetricsAction::AnnounceSummary => {
                self.announce_summary(window, cx);
                return;
            }
            MetricsAction::CheckAgain(alias) => {
                self.metrics.check_again(&alias);
                self.push_metrics(cx);
                return;
            }
            MetricsAction::SetEnabled(scope, on) => {
                self.change_metrics(|m| set_enabled(m, &scopes, &scope, on))
            }
            MetricsAction::SetInterval(scope, secs) => {
                self.change_metrics(|m| set_interval(m, &scope, secs))
            }
            MetricsAction::SetThreshold(scope, kind, value) => {
                self.change_metrics(|m| set_threshold(m, &scope, kind, value))
            }
            MetricsAction::SetPaused(p) => self.change_metrics(|m| {
                set_paused(m, p);
                Ok(())
            }),
            MetricsAction::SetPowerSaving(on) => self.change_metrics(|m| {
                set_power_saving(m, on);
                Ok(())
            }),
        };
        match result {
            Ok(()) => self.apply_metrics(cx),
            Err(e) => self.metrics_refused(e, window, cx),
        }
    }

    /// Changes the metrics settings and saves them, unless `change` refuses.
    fn change_metrics(
        &mut self,
        change: impl FnOnce(&mut rooty_settings::settings::MetricsSettings) -> Result<(), ControlError>,
    ) -> Result<(), ControlError> {
        let mut result = Ok(());
        self.update_prefs(|p| {
            result = change(&mut p.metrics);
        });
        result
    }

    fn metrics_refused(
        &mut self,
        error: ControlError,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let i18n = &self.state.i18n;
        let text = i18n.tr_text(error.message_id(), &error.args());
        crate::views::dialogs::choices(
            window,
            cx,
            SharedString::from(i18n.tr("metrics-error-title", &[])),
            vec![SharedString::from(text)],
            None,
            vec![crate::views::dialogs::Choice::new(
                SharedString::from(i18n.tr("dialog-ok", &[])),
                true,
                |_, _| {},
            )],
        );
    }

    /// Refreshes the summary and moves focus to the status area, where a screen reader reads
    /// it (FR-010b). Background refreshes never do this.
    pub(super) fn announce_summary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.push_metrics(cx);
        if self.status_text.is_empty() {
            self.status_text = SharedString::from(self.state.i18n.tr("metrics-summary-none", &[]));
        }
        window.focus(&self.status_focus, cx);
        cx.notify();
    }

    /// Pause or resume all collection (`metrics::TogglePause`).
    pub(super) fn toggle_metrics_pause(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paused = !self.state.prefs.metrics.paused;
        self.metrics_action(MetricsAction::SetPaused(paused), window, cx);
    }

    /// The metrics settings changed for tag `from` (renamed or deleted).
    pub(super) fn metrics_tag_renamed(
        &mut self,
        from: &str,
        to: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;
        self.update_prefs(|p| {
            let before = p.metrics.groups.clone();
            controls::tag_renamed(&mut p.metrics, from, to);
            changed = before != p.metrics.groups;
        });
        if changed {
            self.apply_metrics(cx);
        }
    }

    /// Time since the app started, as the hub measures it.
    #[must_use]
    pub fn metrics_epoch(&self) -> Instant {
        self.metrics_epoch
    }
}
