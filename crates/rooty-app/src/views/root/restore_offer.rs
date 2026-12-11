//! Saving the tab layout on every change and the restore offer at start (FR-017d).

use std::time::{Duration, SystemTime};

use gpui::{Context, Window};
use rooty_settings::settings::RestoreTabs;

use super::RootView;
use crate::restore::{offer, offer_lines};
use crate::views::dialogs::{self, Choice};

/// How long to wait for the SSH config and `ssh` before giving up on the offer.
const READY_WAIT: Duration = Duration::from_mins(1);
const READY_POLL: Duration = Duration::from_millis(250);

impl RootView {
    /// Writes the current layout (not while quitting: closing the tabs then must not erase it).
    pub(super) fn save_layout(&self, cx: &Context<Self>) {
        if self.quitting {
            return;
        }
        let layout = self.tabs.read(cx).model().layout(SystemTime::now());
        self.layout_store.save(&layout);
    }

    /// Once the config is read and `ssh` is found, offers to reopen last time's tabs.
    pub(super) fn offer_restore_when_ready(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(saved) = self.saved_layout.take() else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let start = std::time::Instant::now();
            loop {
                let ready = this
                    .update(cx, |this, cx| {
                        this.services.is_some()
                            && this.overview.read(cx).model().inventory().is_some()
                    })
                    .unwrap_or(false);
                if ready {
                    break;
                }
                if start.elapsed() > READY_WAIT {
                    return;
                }
                cx.background_executor().timer(READY_POLL).await;
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.show_restore_offer(&saved, window, cx);
            });
        })
        .detach();
    }

    fn show_restore_offer(
        &mut self,
        saved: &rooty_settings::tab_layout::TabLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let in_config: std::collections::HashSet<String> = self
            .overview
            .read(cx)
            .model()
            .inventory()
            .map_or_else(Default::default, |i| {
                i.hosts.iter().map(|h| h.id.clone()).collect()
            });
        let Some(plan) = offer(saved, self.state.prefs.restore_tabs, &|h| {
            in_config.contains(h)
        }) else {
            return;
        };
        let i18n = &self.state.i18n;
        let lines = offer_lines(&plan, i18n)
            .into_iter()
            .map(Into::into)
            .collect();
        let (me, never) = (cx.entity().downgrade(), cx.entity().downgrade());
        let mut buttons = vec![
            Choice::new(i18n.tr("restore-never", &[]), false, move |_, cx| {
                let _ = never.update(cx, |this, _| {
                    this.update_prefs(|p| p.restore_tabs = RestoreTabs::Never);
                });
            }),
            Choice::close(i18n.tr("restore-no", &[])),
        ];
        if !plan.reopen.is_empty() {
            buttons.push(Choice::new(
                i18n.tr("restore-yes", &[]),
                true,
                move |window, cx| {
                    let _ = me.update(cx, |this, cx| {
                        for host in &plan.reopen {
                            this.connect(host, window, cx);
                        }
                        this.tabs
                            .update(cx, |t, cx| t.activate_at(plan.active, window, cx));
                    });
                },
            ));
        }
        dialogs::choices(
            window,
            cx,
            i18n.tr("restore-title", &[]).into(),
            lines,
            None,
            buttons,
        );
    }
}
