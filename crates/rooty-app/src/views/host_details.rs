//! Host details in a side sheet (FR-004, FR-016c): effective settings, where the host is
//! defined, the `Match` note, the host-key explanation, and `ssh -G` on request.

use std::path::{Path, PathBuf};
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
use crate::i18n::I18n;
use crate::views::host_card::host_key_marker;

/// The details content (lives inside the sheet).
pub struct HostDetailsView {
    host: Host,
    config_path: PathBuf,
    home: PathBuf,
    os_user: String,
    i18n: Rc<I18n>,
    ssh_g: SshG,
}

impl HostDetailsView {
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
        let ssh_g = match &self.ssh_g {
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
        };
        body.child(ssh_g)
    }
}

/// Opens the details sheet for `host`.
pub fn open(
    host: Host,
    config_path: &Path,
    home: &Path,
    os_user: &str,
    i18n: &Rc<I18n>,
    window: &mut Window,
    cx: &mut App,
) {
    let title = SharedString::from(host.id.clone());
    let view: Entity<HostDetailsView> = cx.new(|_| HostDetailsView {
        host,
        config_path: config_path.to_owned(),
        home: home.to_owned(),
        os_user: os_user.to_owned(),
        i18n: Rc::clone(i18n),
        ssh_g: SshG::NotRun,
    });
    window.open_sheet(cx, move |sheet, _, _| {
        sheet.title(title.clone()).size(px(520.)).child(
            div()
                .id("host-details")
                .overflow_y_scroll()
                .child(view.clone()),
        )
    });
}
