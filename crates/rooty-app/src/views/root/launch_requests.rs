//! Hosts requested at launch (FR-033, FR-033a): from the command line they connect directly;
//! from a `rooty://` link they are confirmed first, naming the alias and its host name;
//! aliases that are not concrete hosts in the config only produce a notice.

use std::time::Duration;

use gpui::{Context, Window};

use super::RootView;
use crate::launch::{Action, LinkRejected, handle};
use crate::notices::{NoticeContent, NoticeKind};
use crate::single_instance::Request;
use crate::views::dialogs::{self, Choice};

const READY_WAIT: Duration = Duration::from_mins(1);
const READY_POLL: Duration = Duration::from_millis(250);

impl RootView {
    /// Handles a launch request once the config is read and `ssh` is found.
    pub fn handle_launch(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        if request.hosts.is_empty() {
            return;
        }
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
                this.act_on_launch(&request, window, cx);
            });
        })
        .detach();
    }

    fn act_on_launch(&mut self, request: &Request, window: &mut Window, cx: &mut Context<Self>) {
        let handling = {
            let overview = self.overview.read(cx);
            let inventory = overview.model().inventory();
            handle(request, |alias| {
                inventory
                    .and_then(|i| i.get(alias))
                    .map(|h| h.effective.hostname.clone())
            })
        };
        if !handling.unknown.is_empty() {
            let mut content = NoticeContent::new("notice-unknown-hosts");
            content
                .args
                .push(("count", handling.unknown.len().to_string()));
            content.args.push(("hosts", handling.unknown.join(", ")));
            self.raise(NoticeKind::RejectedLink, content, cx);
        }
        for action in handling.actions {
            match action {
                Action::Connect(alias) => self.connect(&alias, window, cx),
                Action::Confirm { alias, hostname } => {
                    self.confirm_link(alias, hostname, window, cx);
                }
            }
        }
    }

    /// A link always asks first; there is no "don't ask again" (FR-033a).
    fn confirm_link(
        &mut self,
        alias: String,
        hostname: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let i18n = &self.state.i18n;
        let me = cx.entity().downgrade();
        let title = i18n.tr_text("launch-confirm-title", &[("alias", alias.clone())]);
        let body = i18n.tr_text(
            "launch-confirm-body",
            &[("alias", alias.clone()), ("hostname", hostname)],
        );
        dialogs::choices(
            window,
            cx,
            title.into(),
            vec![body.into()],
            None,
            vec![
                Choice::close(i18n.tr("dialog-cancel", &[])),
                Choice::new(
                    i18n.tr("launch-confirm-ok", &[]),
                    true,
                    move |window, cx| {
                        let _ = me.update(cx, |this, cx| this.connect(&alias, window, cx));
                    },
                ),
            ],
        );
    }

    /// A link given at this launch was refused (notice, FR-033a).
    pub fn link_rejected(&mut self, why: LinkRejected, cx: &mut Context<Self>) {
        let reason_id = match why {
            LinkRejected::NotARootyLink => "link-rejected-not-rooty",
            LinkRejected::BadForm => "link-rejected-form",
            LinkRejected::SeveralLinks => "link-rejected-several",
        };
        let mut content = NoticeContent::new("notice-rejected-link");
        content
            .args
            .push(("reason", self.state.i18n.tr(reason_id, &[])));
        self.raise(NoticeKind::RejectedLink, content, cx);
    }
}
