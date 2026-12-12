//! "Reset Rooty…" (FR-036): confirmation with the exact list, deletion, restart.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Context, IntoElement as _, SharedString, Window};
use gpui_component::checkbox::Checkbox;

use super::RootView;
use crate::link_registration::{self, Locations, XdgMime};
use crate::reset::{CATEGORIES, execute, plan};
use crate::views::dialogs::{Choice, Extra, choices_with};

impl RootView {
    /// Shows what Reset will delete and asks to confirm.
    pub(super) fn ask_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let i18n = Rc::clone(&self.state.i18n);
        let listed = plan(&self.state.paths, false, false);
        let mut lines: Vec<SharedString> = vec![SharedString::from(i18n.tr("reset-intro", &[]))];
        lines.extend(
            CATEGORIES
                .iter()
                .map(|id| SharedString::from(format!("• {}", i18n.tr(id, &[])))),
        );
        let folders = listed
            .folders
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        lines.push(SharedString::from(i18n.tr("reset-ssh-untouched", &[])));
        let with_credentials = Rc::new(Cell::new(false));
        let ticked = Rc::clone(&with_credentials);
        let label = SharedString::from(i18n.tr("reset-credentials", &[]));
        let checkbox: Extra = Rc::new(move || {
            let ticked = Rc::clone(&ticked);
            Checkbox::new("reset-credentials")
                .label(label.clone())
                .checked(ticked.get())
                .on_click(move |checked: &bool, window, _| {
                    ticked.set(*checked);
                    window.refresh();
                })
                .into_any_element()
        });
        let this = cx.weak_entity();
        let go = move |_: &mut Window, cx: &mut gpui::App| {
            let creds = with_credentials.get();
            let _ = this.update(cx, |this, cx| this.carry_out_reset(creds, cx));
        };
        choices_with(
            window,
            cx,
            SharedString::from(i18n.tr("reset-title", &[])),
            lines,
            Some(SharedString::from(folders)),
            Some(checkbox),
            vec![
                Choice::close(SharedString::from(i18n.tr("dialog-cancel", &[]))),
                Choice::new(SharedString::from(i18n.tr("reset-confirm", &[])), false, go),
            ],
        );
    }

    fn carry_out_reset(&mut self, credentials: bool, cx: &mut Context<Self>) {
        let locations = Locations::current(&self.home, &self.state.paths.state);
        let registered = link_registration::is_registered(&locations, &XdgMime);
        let the_plan = plan(&self.state.paths, credentials, registered);
        let services = self.services.clone();
        let report = execute(
            &the_plan,
            || link_registration::unregister(&locations, &XdgMime),
            || match &services {
                Some(s) => s.remove_all_secrets().map_err(|e| format!("{e:?}")),
                None => Ok(()),
            },
        );
        if !report.is_clean() {
            tracing::warn!(
                failed = report.failed.len(),
                other = report.other_errors.len(),
                "reset was not complete"
            );
        }
        // Nothing may be written again: the folders are gone and the next start is a first one.
        if let Ok(exe) = std::env::current_exe() {
            restart_later(&exe);
        }
        cx.quit();
        std::process::exit(0);
    }
}

/// Starts Rooty again a moment after this process has left, so the single-instance lock is
/// free.
fn restart_later(exe: &std::path::Path) {
    #[cfg(unix)]
    let result = std::process::Command::new("sh")
        .args(["-c", "sleep 1; exec \"$0\"", &exe.to_string_lossy()])
        .spawn();
    #[cfg(windows)]
    let result = std::process::Command::new("cmd")
        .args([
            "/C",
            "timeout /T 1 /NOBREAK >NUL & start \"\" \"%ROOTY_EXE%\"",
        ])
        .env("ROOTY_EXE", exe)
        .spawn();
    if let Err(e) = result {
        tracing::warn!(error = %e, "could not start Rooty again");
    }
}
