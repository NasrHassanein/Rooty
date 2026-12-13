//! The root view's session glue: finding `ssh` (FR-015a), opening a tab for a host with its
//! profile and theme (FR-015, FR-017g), the secret prompt and save offer (FR-017f), and what
//! the tabs report: history (FR-017i) and per-host clipboard/paste choices (FR-017e).

use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use gpui::{AppContext as _, Context, Entity, Window};
use gpui_component::ActiveTheme as _;
use rooty_settings::profiles;
use rooty_settings::themes::{self, builtins};
use rooty_ssh::command::Sandbox;
use rooty_ssh::discover::{Discovery, discover};
use rooty_ssh::keyring::Account;

use super::RootView;
use crate::notices::{NoticeContent, NoticeKind};
use crate::sessions::{Services, ServicesSetup};
use crate::views::dialogs::{self, Choice};
use crate::views::tabs::{TabsEvent, TabsView};
use crate::views::terminal_tab::Look;

impl RootView {
    /// Finds `ssh` in the background; sessions become possible once it is found.
    pub(super) fn start_sessions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let custom = Some(self.state.prefs.ssh_binary.trim())
            .filter(|p| !p.is_empty())
            .map(PathBuf::from);
        let sandbox = Sandbox::current();
        cx.spawn_in(window, async move |this, cx| {
            let found_in = sandbox.clone();
            let discovery = cx
                .background_spawn(async move { discover(custom.as_deref(), &found_in) })
                .await;
            let questions = this
                .update_in(cx, |this, _, cx| {
                    this.sessions_ready(discovery, sandbox, cx)
                })
                .ok()
                .flatten();
            let Some(questions) = questions else { return };
            while let Ok(request) = questions.recv().await {
                let shown = this.update_in(cx, |this, window, cx| {
                    dialogs::secret(window, cx, &this.state.i18n, request);
                });
                if shown.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Saves the duration of running sessions every 5 minutes (FR-017i, research R33).
    pub(super) fn start_history_timer(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_mins(5))
                    .await;
                let alive = this
                    .update(cx, |this, _| {
                        this.state.history.update_running(SystemTime::now());
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    fn sessions_ready(
        &mut self,
        discovery: Discovery,
        sandbox: Sandbox,
        cx: &mut Context<Self>,
    ) -> Option<async_channel::Receiver<crate::secret_prompt::SecretRequest>> {
        if let Some(id) = discovery.banner_id() {
            tracing::warn!(?discovery, "no usable OpenSSH client; sessions are off");
            let mut content = NoticeContent::new(id);
            if let Discovery::TooOld {
                version: (major, minor),
                ..
            } = &discovery
            {
                content.args.push(("version", format!("{major}.{minor}")));
            }
            self.raise(NoticeKind::OpenSshMissing, content, cx);
            return None;
        }
        let setup = ServicesSetup {
            discovery,
            sandbox,
            config_file: self.overview.read(cx).model().config_path().to_owned(),
            default_config: self.home.join(".ssh").join("config"),
            state_dir: self.state.paths.state.clone(),
            data_dir: self.state.paths.data.clone(),
            runtime_dir: std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from),
            display_set: std::env::var_os("DISPLAY").is_some(),
        };
        let (services, questions) = Services::new(setup, Services::os_store())?;
        tracing::info!(ssh = %services.ctx.ssh_program.display(), "sessions available");
        let services = Rc::new(services);
        self.services = Some(Rc::clone(&services));
        self.tabs.update(cx, |t, _| t.set_services(services));
        Some(questions)
    }

    /// How a tab for `host` looks: its profile (or the default), that profile's theme (or the
    /// fallback when it was deleted), and the host's clipboard and paste choices.
    fn look_for(&self, host: &str, cx: &Context<Self>) -> Look {
        let t = &self.state.prefs.terminal;
        let resolved = profiles::resolve(t, host, &|id| self.themes.get(id).is_some());
        let theme = self
            .themes
            .get(&resolved.profile.theme)
            .cloned()
            .unwrap_or_else(|| builtins().remove(0));
        Look {
            profile: resolved.profile,
            theme,
            default_family: cx.theme().mono_font_family.clone(),
            announce: t.announce_output,
            scrollback: usize::try_from(t.scrollback_lines).unwrap_or(usize::MAX),
            prefs: profiles::host_prefs(t, host),
            dark: self.state.theme.tokens().dark,
        }
    }

    /// Opens a session tab for the host `id` (Enter on a card or row, the switcher).
    pub(super) fn connect(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(host) = self
            .overview
            .read(cx)
            .model()
            .inventory()
            .and_then(|i| i.get(id))
            .cloned()
        else {
            return;
        };
        if self.services.is_none() {
            // The OpenSSH notice explains why; nothing else to do.
            tracing::info!(host = %host.id, "connect ignored: no usable ssh");
            return;
        }
        let config = self.overview.read(cx).model().config_path().to_owned();
        let look = self.look_for(&host.id, cx);
        self.showing_hosts = false;
        self.tabs.update(cx, |t, cx| {
            t.set_config_file(config);
            t.open(&host, look, window, cx);
        });
        cx.notify();
    }

    pub(super) fn on_tabs_event(
        &mut self,
        tabs: &Entity<TabsView>,
        event: &TabsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = SystemTime::now();
        match event {
            TabsEvent::Started { id, host } => {
                let record = self.state.history.start(host, now);
                tabs.update(cx, |t, _| t.set_record(*id, record));
                self.flush_history();
                let recency = self.state.history.recency();
                self.overview
                    .update(cx, |o, cx| o.set_last_connected(recency, cx));
            }
            TabsEvent::Ended { record, end } => {
                if let Some(r) = record {
                    self.state.history.end(*r, *end, now);
                    self.flush_history();
                }
            }
            TabsEvent::SetClipboard { host, choice } => {
                self.update_prefs(|p| profiles::set_clipboard(&mut p.terminal, host, *choice));
                self.push_host_prefs(host, cx);
            }
            TabsEvent::SetPasteWarning { host, choice } => {
                self.update_prefs(|p| {
                    profiles::set_paste_warning(&mut p.terminal, host, *choice);
                });
                self.push_host_prefs(host, cx);
            }
            TabsEvent::HostKeyChanged { host } => {
                let mut content = NoticeContent::new("notice-host-key-changed");
                content.args.push(("count", "1".to_owned()));
                content.args.push(("hosts", host.clone()));
                self.raise(NoticeKind::HostKeyChanged, content, cx);
            }
            TabsEvent::OfferSave { account, secret } => {
                self.offer_save(account.clone(), secret.clone(), window, cx);
            }
            TabsEvent::LayoutChanged => {
                if tabs.read(cx).model().is_empty() {
                    self.showing_hosts = true;
                }
                self.save_layout(cx);
                cx.notify();
            }
        }
    }

    fn push_host_prefs(&self, host: &str, cx: &mut Context<Self>) {
        let prefs = profiles::host_prefs(&self.state.prefs.terminal, host);
        self.tabs
            .update(cx, |t, cx| t.set_host_prefs(host, &prefs, cx));
    }

    fn flush_history(&mut self) {
        if let Err(e) = self.state.history.flush() {
            tracing::warn!(error = ?e, "connection history not saved");
        }
    }

    /// "Save in the system keychain?" after a login with a typed secret (FR-017f).
    fn offer_save(
        &self,
        account: Account,
        secret: rooty_ssh::keyring::Secret,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(services) = self.services.clone() else {
            return;
        };
        if let Err(e) = services.store_status() {
            // The credentials page explains why; no offer that cannot be kept (FR-017f).
            tracing::info!(error = ?e, "keychain unusable: no save offer");
            return;
        }
        let i18n = &self.state.i18n;
        let kind = i18n.tr(
            match account {
                Account::Password { .. } => "save-secret-kind-password",
                Account::Passphrase { .. } => "save-secret-kind-passphrase",
            },
            &[],
        );
        let body = i18n.tr_text(
            "save-secret-body",
            &[("kind", kind), ("host", account.host().to_owned())],
        );
        dialogs::choices(
            window,
            cx,
            i18n.tr("save-secret-title", &[]).into(),
            vec![body.into()],
            None,
            vec![
                Choice::close(i18n.tr("save-secret-no", &[])),
                Choice::new(i18n.tr("save-secret-yes", &[]), true, move |_, _| {
                    if let Err(e) = services.save_secret(account.clone(), &secret) {
                        tracing::warn!(error = ?e, "secret not saved");
                    }
                }),
            ],
        );
    }

    /// `app::Quit`: confirm when sessions are open (FR-017b).
    pub(super) fn quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.tabs.read(cx).live_sessions();
        if count == 0 {
            self.quitting = true;
            self.flush_history();
            cx.quit();
            return;
        }
        let i18n = &self.state.i18n;
        let tabs = self.tabs.clone();
        let this = cx.entity().downgrade();
        dialogs::choices(
            window,
            cx,
            i18n.tr("quit-confirm-title", &[]).into(),
            vec![
                i18n.tr("quit-confirm-body", &[("count", count.into())])
                    .into(),
            ],
            None,
            vec![
                Choice::close(i18n.tr("dialog-cancel", &[])),
                Choice::new(i18n.tr("quit-confirm-ok", &[]), true, move |_, cx| {
                    let _ = this.update(cx, |this, _| this.quitting = true);
                    tabs.update(cx, TabsView::close_all);
                    let _ = this.update(cx, |this, _| this.flush_history());
                    cx.quit();
                }),
            ],
        );
    }

    /// History and saved secrets for the host details of `host`.
    /// Marks and sweeps per-host data after the SSH config was read (FR-038): aliases that
    /// left are marked, returning ones are restored, and anything older than 30 days goes.
    /// An empty config is skipped so a missing file does not start the clock.
    pub(super) fn sync_host_data(&mut self, hosts: &[rooty_inventory::Host]) {
        if hosts.is_empty() {
            return;
        }
        let present: std::collections::HashSet<&str> =
            hosts.iter().map(|h| h.id.as_str()).collect();
        let in_config = |a: &str| present.contains(a);
        let now = SystemTime::now();
        self.state.history.sync_orphans(&in_config, now);
        self.update_prefs(|p| {
            rooty_settings::orphans::sync(p, &in_config, now);
            rooty_settings::orphans::sweep(p, now);
        });
    }

    /// Aliases whose settings "Copy settings from…" offers for `host`.
    fn copy_candidates(&self, host: &str, cx: &Context<Self>) -> Vec<String> {
        let overview = self.overview.read(cx);
        let inventory = overview.model().inventory();
        let in_config = |a: &str| inventory.is_some_and(|i| i.get(a).is_some());
        rooty_settings::orphans::recently_removed(
            &self.state.prefs,
            &[],
            &in_config,
            SystemTime::now(),
        )
        .into_iter()
        .filter(|a| a != host)
        .collect()
    }

    pub(super) fn details_extras(
        &self,
        host: &str,
        cx: &Context<Self>,
    ) -> crate::views::host_details::DetailsExtras {
        let records = self.state.history.for_host(host);
        let history = crate::host_history::rows(&records, &self.state.i18n);
        let saved: Vec<Account> = self.services.as_ref().map_or_else(Vec::new, |s| {
            s.saved(&|_| true)
                .into_iter()
                .map(|l| l.account)
                .filter(|a| a.host() == host)
                .collect()
        });
        let remove_secrets: Option<crate::views::host_history::OnClear> =
            match (&self.services, saved.is_empty()) {
                (Some(services), false) => {
                    let (services, saved) = (Rc::clone(services), saved.clone());
                    Some(Rc::new(move |window, cx| {
                        for account in &saved {
                            if let Err(e) = services.remove_secret(account) {
                                tracing::warn!(error = ?e, "saved secret not removed");
                            }
                        }
                        gpui_component::WindowExt::close_sheet(window, cx);
                    }))
                }
                _ => None,
            };
        let this = cx.entity().downgrade();
        let alias = host.to_owned();
        let on_clear: crate::views::host_history::OnClear = Rc::new(move |window, cx| {
            let _ = this.update(cx, |this, _| {
                this.state.history.clear_host(&alias);
                this.flush_history();
            });
            gpui_component::WindowExt::close_sheet(window, cx);
        });
        let copy_from = self.copy_candidates(host, cx);
        let on_copy_from: crate::views::host_details::OnCopyFrom = {
            let (this, to) = (cx.entity().downgrade(), host.to_owned());
            Rc::new(move |from, window, cx| {
                let (from, to) = (from.to_owned(), to.clone());
                let _ = this.update(cx, |this, cx| {
                    this.update_prefs(|p| {
                        rooty_settings::orphans::copy_settings(p, &from, &to);
                    });
                    this.apply_metrics(cx);
                });
                gpui_component::WindowExt::close_sheet(window, cx);
            })
        };
        crate::views::host_details::DetailsExtras {
            copy_from,
            on_copy_from: Some(on_copy_from),
            history,
            saved_secrets: crate::views::host_history::saved_secrets_line(&saved, &self.state.i18n),
            on_clear_history: (!records.is_empty()).then_some(on_clear),
            on_remove_secrets: remove_secrets,
        }
    }

    /// `app::Settings`: the settings sheet on its Terminal page.
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::views::settings::{self, Page, SettingsEvent, SettingsSetup, SettingsView};
        let aliases = self
            .overview
            .read(cx)
            .model()
            .inventory()
            .map_or_else(std::collections::HashSet::new, |i| {
                i.hosts.iter().map(|h| h.id.clone()).collect()
            });
        let setup = SettingsSetup {
            terminal: self.state.prefs.terminal.clone(),
            themes: self.themes.clone(),
            services: self.services.clone(),
            aliases,
            themes_dir: self.state.paths.config.join("themes"),
            keymap: self.state.keymap.clone(),
            crash_reports: crate::crash::may_collect(self.state.prefs.crash_reports),
            general: crate::settings_general::General::from_settings(&self.state.prefs),
            general_env: crate::settings_general::Env {
                tray: crate::tray::Support::detect(
                    cfg!(target_os = "linux"),
                    !cfg!(target_os = "linux") || crate::tray::linux_has_status_notifier_host(),
                ),
                updates: self.state.updates,
                appimage: self.link_locations().appimage.is_some(),
            },
            i18n: Rc::clone(&self.state.i18n),
        };
        let view = cx.new(|cx| SettingsView::new(setup, Page::General, window, cx));
        let sub = cx.subscribe_in(
            &view,
            window,
            |this: &mut Self, _, e: &SettingsEvent, window, cx| match e {
                SettingsEvent::Terminal(t) => {
                    let hosts: Vec<String> = t.hosts.keys().cloned().collect();
                    this.update_prefs(|p| p.terminal = t.clone());
                    let on = t.announce_output;
                    this.tabs.update(cx, |tabs, cx| tabs.set_announce(on, cx));
                    for host in hosts {
                        this.push_host_prefs(&host, cx);
                    }
                }
                SettingsEvent::General(g) => this.apply_general(*g, cx),
                SettingsEvent::ThemesChanged => this.reload_themes(),
                SettingsEvent::Keymap(k) => this.set_keymap(k.clone(), cx),
                SettingsEvent::CrashReports(on) => {
                    let choice = if *on {
                        rooty_settings::settings::CrashReports::On
                    } else {
                        rooty_settings::settings::CrashReports::Off
                    };
                    this.update_prefs(|p| p.crash_reports = choice);
                }
                SettingsEvent::AskReset => this.ask_reset(window, cx),
            },
        );
        settings::open(view.clone(), &self.state.i18n, window, cx);
        self.settings_sheet = Some((view, sub));
    }

    /// Imported themes changed on disk or at start.
    pub(super) fn reload_themes(&mut self) {
        let lib = themes::library(&self.state.paths.config.join("themes"), SystemTime::now());
        for (slug, e) in &lib.skipped {
            tracing::warn!(theme = %slug, error = ?e, "imported theme skipped");
        }
        self.themes = lib;
    }
}

impl RootView {
    /// The General page changed: store it, restyle, and register or remove the link handler.
    fn apply_general(&mut self, g: crate::settings_general::General, cx: &mut Context<Self>) {
        let before = self.state.prefs.link_handler;
        self.update_prefs(|p| g.write_to(p));
        let prefs = &self.state.prefs;
        if self
            .state
            .theme
            .settings_changed(prefs.appearance_mode, &prefs.accent)
        {
            crate::views::theme::apply(self.state.theme.tokens(), cx);
        }
        if g.link_handler != before {
            let (on, loc) = (g.link_handler, self.link_locations());
            cx.background_spawn(async move {
                let result = if on {
                    crate::link_registration::register(&loc, &crate::link_registration::XdgMime)
                } else {
                    crate::link_registration::unregister(&loc, &crate::link_registration::XdgMime)
                };
                if let Err(e) = result {
                    tracing::warn!(error = %e, registered = on, "rooty:// link handler change failed");
                }
            })
            .detach();
        }
        cx.notify();
    }
}
