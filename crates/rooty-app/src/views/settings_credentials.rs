//! The Saved credentials settings page (FR-017f, FR-038); the rules are in
//! [`crate::settings_credentials`].

use std::rc::Rc;

use gpui::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};
use gpui_component::ActiveTheme as _;
use gpui_component::button::{Button, ButtonVariants as _};
use rooty_ssh::keyring::Account;

use crate::settings_credentials::{page, store_problem};
use crate::views::dialogs::{self, Choice};
use crate::views::settings::{Message, SettingsView};

impl SettingsView {
    pub(in crate::views) fn credentials_page(
        &mut self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let i18n = Rc::clone(&self.i18n);
        let theme = cx.theme().clone();
        let mut content = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_sm().child(i18n.tr("credentials-intro", &[])));
        let Some(services) = self.services.clone() else {
            // No usable ssh: nothing can be saved or used; the OpenSSH notice explains.
            return content.child(div().text_sm().child(i18n.tr("credentials-empty", &[])));
        };
        let aliases = self.aliases.clone();
        let shown = page(
            services.saved(&|h| aliases.contains(h)),
            &services.store_status(),
            &i18n,
        );
        if let Some(why) = &shown.unavailable {
            content = content.child(
                div()
                    .id("keychain-unavailable")
                    .role(Role::Note)
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.warning)
                    .text_sm()
                    .child(why.clone()),
            );
        }
        if shown.rows.is_empty() {
            return content.child(div().text_sm().child(i18n.tr("credentials-empty", &[])));
        }
        let mut table = div()
            .id("saved-credentials")
            .role(Role::Table)
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(div().w_48().child(i18n.tr("credentials-col-host", &[])))
                    .child(div().flex_1().child(i18n.tr("credentials-col-what", &[]))),
            );
        for (n, row) in shown.rows.into_iter().enumerate() {
            let mut host = div().w_48().flex().gap_1().child(row.host.clone());
            if row.orphaned {
                host = host.child(div().text_xs().child(i18n.tr("credentials-orphaned", &[])));
            }
            let account = row.account.clone();
            table = table.child(
                div()
                    .id(("credential", n))
                    .role(Role::Row)
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_sm()
                    .child(host)
                    .child(div().flex_1().child(row.what))
                    .child(
                        Button::new(("credential-remove", n))
                            .ghost()
                            .label(SharedString::from(i18n.tr("credentials-remove", &[])))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_credentials(std::slice::from_ref(&account), cx);
                            })),
                    ),
            );
        }
        let remove_all = Button::new("credentials-remove-all")
            .danger()
            .label(SharedString::from(i18n.tr("credentials-remove-all", &[])))
            .on_click(cx.listener(|this, _, window, cx| {
                let i18n = Rc::clone(&this.i18n);
                let me = cx.entity().downgrade();
                dialogs::choices(
                    window,
                    cx,
                    i18n.tr("credentials-remove-all", &[]).into(),
                    vec![i18n.tr("credentials-intro", &[]).into()],
                    None,
                    vec![
                        Choice::close(i18n.tr("dialog-cancel", &[])),
                        Choice::new(
                            i18n.tr("credentials-remove-all", &[]),
                            true,
                            move |_, cx| {
                                let _ = me.update(cx, SettingsView::remove_all_credentials);
                            },
                        ),
                    ],
                );
            }));
        content.child(table).child(div().child(remove_all))
    }

    fn remove_credentials(&mut self, accounts: &[Account], cx: &mut Context<Self>) {
        let Some(services) = self.services.clone() else {
            return;
        };
        for account in accounts {
            if let Err(e) = services.remove_secret(account) {
                let why = store_problem(&e, &self.i18n);
                self.message = Some(Message::Error(
                    self.i18n
                        .tr_text("credentials-remove-failed", &[("reason", why)]),
                ));
            }
        }
        cx.notify();
    }

    fn remove_all_credentials(&mut self, cx: &mut Context<Self>) {
        let Some(services) = self.services.clone() else {
            return;
        };
        if let Err(e) = services.remove_all_secrets() {
            let why = store_problem(&e, &self.i18n);
            self.message = Some(Message::Error(
                self.i18n
                    .tr_text("credentials-remove-failed", &[("reason", why)]),
            ));
        }
        cx.notify();
    }
}
