//! The session tabs (FR-017a, FR-017b, FR-017h, FR-017j): the tab bar with titles and text
//! markers, the active terminal, close confirmation, reordering by dragging, and the
//! Disconnected state with Reconnect (button, `tabs::Reconnect`, or Enter in the terminal).
//! History, saved preferences and saved secrets belong to the root view, which hears about
//! them through [`TabsEvent`].

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div,
    prelude::FluentBuilder as _,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::live_region::LiveRegion;
use gpui_component::{ActiveTheme as _, Sizable as _};
use rooty_inventory::Host;
use rooty_settings::history::{EndReason, RecordId};
use rooty_settings::settings::{ClipboardWrite, PasteWarning};
use rooty_ssh::askpass::{Listener, Token, listen};
use rooty_ssh::keyring::Account;
use rooty_terminal::core::policy::{ClipboardAnswer, PasteAnswer};
use rooty_terminal::core::session::{SessionId, State};

use crate::actions::gpui_actions as act;
use crate::connect::{AskpassSession, session_spawn};
use crate::i18n::I18n;
use crate::sessions::{SAVE_OFFER_AFTER, Services};
use crate::tabs::{Close, Tabs};
use crate::views::dialogs::{self, Choice};
use crate::views::terminal_tab::Speech;
use crate::views::terminal_tab::{Look, TerminalEvent, TerminalTabView};
use rooty_terminal::core::a11y_throttle::Announcement;

/// How often typed secrets are checked for the save offer.
const SAVE_CHECK: Duration = Duration::from_secs(1);

/// What the root view handles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabsEvent {
    /// A connection attempt started: record it in the history.
    Started {
        /// Tab.
        id: SessionId,
        /// Host alias.
        host: String,
    },
    /// A connection attempt ended.
    Ended {
        /// Its history record.
        record: Option<RecordId>,
        /// How.
        end: EndReason,
    },
    /// "Always allow" for clipboard writes of a host.
    SetClipboard {
        /// Host alias.
        host: String,
        /// Choice.
        choice: ClipboardWrite,
    },
    /// "Don't ask again" for pastes into a host.
    SetPasteWarning {
        /// Host alias.
        host: String,
        /// Choice.
        choice: PasteWarning,
    },
    /// The login with a typed secret worked: offer to save it.
    OfferSave {
        /// For what.
        account: Account,
        /// The secret.
        secret: rooty_ssh::keyring::Secret,
    },
    /// A session was refused because the host's key changed (notice, FR-016b).
    HostKeyChanged {
        /// Host alias.
        host: String,
    },
    /// Tabs were opened, closed, moved or activated (saved layout).
    LayoutChanged,
}

/// One open tab's live parts.
struct Live {
    view: Entity<TerminalTabView>,
    _events: Subscription,
    /// The host as it was when (re)connected.
    host: Host,
    askpass: Option<(Token, Listener)>,
}

/// Drag payload for reordering.
#[derive(Debug, Clone)]
struct DraggedTab {
    id: SessionId,
    label: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded_md()
            .bg(cx.theme().secondary)
            .child(self.label.clone())
    }
}

/// The tabs.
pub struct TabsView {
    model: Tabs,
    live: HashMap<SessionId, Live>,
    services: Option<Rc<Services>>,
    /// The SSH config file in use now (the user may pick another one).
    config_file: Option<std::path::PathBuf>,
    i18n: Rc<I18n>,
    bar_focus: FocusHandle,
    terminal_focus: FocusHandle,
    /// The screen reader's latest text (FR-010d).
    spoken: String,
    _save_check: Task<()>,
}

impl EventEmitter<TabsEvent> for TabsView {}

impl TabsView {
    /// Empty tabs. `services` is `None` when sessions cannot be started (no usable `ssh`).
    pub fn new(
        services: Option<Rc<Services>>,
        i18n: Rc<I18n>,
        bar_focus: FocusHandle,
        terminal_focus: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let save_check = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(SAVE_CHECK).await;
                if this.update(cx, Self::offer_settled_secrets).is_err() {
                    break;
                }
            }
        });
        Self {
            model: Tabs::default(),
            live: HashMap::new(),
            services,
            config_file: None,
            i18n,
            bar_focus,
            terminal_focus,
            spoken: String::new(),
            _save_check: save_check,
        }
    }

    /// The tab model.
    #[must_use]
    pub fn model(&self) -> &Tabs {
        &self.model
    }

    /// Sessions can be started from now on (`ssh` was found).
    pub fn set_services(&mut self, services: Rc<Services>) {
        self.services = Some(services);
    }

    /// The SSH config file new sessions use.
    pub fn set_config_file(&mut self, path: std::path::PathBuf) {
        self.config_file = Some(path);
    }

    /// Light/dark changed: every terminal switches palette.
    pub fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        for live in self.live.values() {
            live.view.update(cx, |v, cx| v.set_dark(dark, cx));
        }
    }

    /// The clipboard or paste choice of `host` changed: open tabs of it follow.
    pub fn set_host_prefs(
        &mut self,
        host: &str,
        prefs: &rooty_settings::settings::HostTerminal,
        cx: &mut Context<Self>,
    ) {
        for live in self.live.values().filter(|l| l.host.id == host) {
            live.view.update(cx, |v, _| v.set_prefs(prefs.clone()));
        }
    }

    fn connect_context(&self, services: &Services) -> crate::connect::ConnectContext {
        let mut ctx = services.ctx.clone();
        if let Some(f) = &self.config_file {
            ctx.config_file.clone_from(f);
        }
        ctx
    }

    /// Whether sessions can be started.
    #[must_use]
    pub fn can_connect(&self) -> bool {
        self.services.is_some()
    }

    /// Opens a new tab connected to `host` and focuses its terminal.
    pub fn open(&mut self, host: &Host, look: Look, window: &mut Window, cx: &mut Context<Self>) {
        let Some(services) = self.services.clone() else {
            return;
        };
        let id = self
            .model
            .open(&host.id, host.host_key_policy, true, SystemTime::now());
        let askpass = register_askpass(&services, &host.id);
        let ctx = self.connect_context(&services);
        let spawn = session_spawn(host, &ctx, askpass.as_ref().map(|(a, _)| a));
        let view = cx.new(|cx| TerminalTabView::new(id, look, &spawn, cx));
        let events = cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            this.on_terminal_event(id, event, window, cx);
        });
        self.live.insert(
            id,
            Live {
                view: view.clone(),
                _events: events,
                host: host.clone(),
                askpass: askpass.map(|(a, l)| (a.token, l)),
            },
        );
        cx.emit(TabsEvent::Started {
            id,
            host: host.id.clone(),
        });
        cx.emit(TabsEvent::LayoutChanged);
        window.focus(&view.focus_handle(cx), cx);
        cx.notify();
    }

    /// The root recorded the attempt in the history.
    pub fn set_record(&mut self, id: SessionId, record: RecordId) {
        if let Some(t) = self.model.get_mut(id) {
            t.record = Some(record);
        }
    }

    /// The SSH config was read again: hosts that left it cannot be reconnected (FR-017h);
    /// hosts still there reconnect with their new settings.
    pub fn config_reloaded(&mut self, hosts: &[Host], cx: &mut Context<Self>) {
        let by_alias: HashMap<&str, &Host> = hosts.iter().map(|h| (h.id.as_str(), h)).collect();
        self.model
            .config_reloaded(&|alias| by_alias.contains_key(alias));
        for live in self.live.values_mut() {
            if let Some(h) = by_alias.get(live.host.id.as_str()) {
                live.host = (*h).clone();
            }
        }
        cx.notify();
    }

    /// Open sessions (for the quit confirmation).
    #[must_use]
    pub fn live_sessions(&self) -> usize {
        self.model.live_sessions()
    }

    /// Kills every session (quitting). Ended attempts are reported.
    pub fn close_all(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<SessionId> = self.model.tabs().iter().map(|t| t.session.id).collect();
        for id in ids {
            self.finish_close(id, cx);
        }
    }

    /// The active terminal's focus handle, if any (focus cycling).
    #[must_use]
    pub fn active_terminal_focus(&self, cx: &App) -> Option<FocusHandle> {
        let id = self.model.active()?;
        Some(self.live.get(&id)?.view.focus_handle(cx))
    }

    fn on_terminal_event(
        &mut self,
        id: SessionId,
        event: &TerminalEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TerminalEvent::FirstOutput => {
                if let Some(t) = self.model.get_mut(id) {
                    t.session.on_output();
                }
                if self.model.active() == Some(id) {
                    self.spoken = self.tab_announcement(id);
                }
            }
            TerminalEvent::Speak(speech) => {
                if self.model.active() == Some(id) {
                    self.spoken = self.speech_text(speech);
                    cx.notify();
                }
            }
            TerminalEvent::Title(title) => {
                if let Some(t) = self.model.get_mut(id) {
                    t.remote_title.clone_from(title);
                }
            }
            TerminalEvent::Exited { code, tail } => {
                if let Some(t) = self.model.get_mut(id) {
                    let end = t.session.on_exit(*code, tail, false);
                    let record = t.record.take();
                    cx.emit(TabsEvent::Ended { record, end });
                    if end == EndReason::Failed(rooty_settings::history::Failure::HostKeyChanged) {
                        self.warn_changed_key(id, tail, window, cx);
                    }
                }
            }
            TerminalEvent::SpawnFailed => {
                if let Some(t) = self.model.get_mut(id) {
                    let end = t.session.on_spawn_failed();
                    let record = t.record.take();
                    cx.emit(TabsEvent::Ended { record, end });
                }
            }
            TerminalEvent::Bell => {}
            TerminalEvent::AskClipboard(text) => self.ask_clipboard(id, text.clone(), window, cx),
            TerminalEvent::PasteWarning { text, preview } => {
                self.warn_paste(id, text.clone(), preview.clone(), window, cx);
            }
            TerminalEvent::ReconnectRequested => self.reconnect(id, window, cx),
        }
        cx.notify();
    }

    fn host_of(&self, id: SessionId) -> String {
        self.live
            .get(&id)
            .map_or_else(String::new, |l| l.host.id.clone())
    }

    fn ask_clipboard(
        &self,
        id: SessionId,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let i18n = &self.i18n;
        let host = self.host_of(id);
        let title = i18n.tr_text("clipboard-ask-title", &[("host", host.clone())]);
        let body = i18n.tr_text("clipboard-ask-body", &[("host", host.clone())]);
        let preview: String = text.chars().take(1000).collect();
        let this = cx.entity().downgrade();
        let answer = move |a: ClipboardAnswer| {
            let (this, text, host) = (this.clone(), text.clone(), host.clone());
            move |_: &mut Window, cx: &mut App| {
                let (copy, store) = a.apply();
                if copy {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
                }
                if let Some(choice) = store {
                    let _ = this.update(cx, |_, cx| {
                        cx.emit(TabsEvent::SetClipboard {
                            host: host.clone(),
                            choice,
                        });
                    });
                }
            }
        };
        dialogs::choices(
            window,
            cx,
            title.into(),
            vec![body.into()],
            Some(preview.into()),
            vec![
                Choice::new(
                    i18n.tr("clipboard-deny", &[]),
                    false,
                    answer(ClipboardAnswer::Deny),
                ),
                Choice::new(
                    i18n.tr("clipboard-always", &[]),
                    false,
                    answer(ClipboardAnswer::AlwaysAllow),
                ),
                Choice::new(
                    i18n.tr("clipboard-allow-once", &[]),
                    true,
                    answer(ClipboardAnswer::AllowOnce),
                ),
            ],
        );
    }

    fn warn_paste(
        &self,
        id: SessionId,
        text: String,
        preview: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.live.get(&id).map(|l| l.view.clone()) else {
            return;
        };
        let i18n = &self.i18n;
        let host = self.host_of(id);
        let title = i18n.tr_text("paste-warn-title", &[("host", host.clone())]);
        let this = cx.entity().downgrade();
        let answer = move |a: PasteAnswer| {
            let (this, text, host, view) = (this.clone(), text.clone(), host.clone(), view.clone());
            move |_: &mut Window, cx: &mut App| {
                let (paste, store) = a.apply();
                if paste {
                    view.update(cx, |v, cx| v.paste_confirmed(&text, cx));
                }
                if let Some(choice) = store {
                    let _ = this.update(cx, |_, cx| {
                        cx.emit(TabsEvent::SetPasteWarning {
                            host: host.clone(),
                            choice,
                        });
                    });
                }
            }
        };
        dialogs::choices(
            window,
            cx,
            title.into(),
            vec![i18n.tr("paste-warn-body", &[]).into()],
            Some(preview.into()),
            vec![
                Choice::close(i18n.tr("dialog-cancel", &[])),
                Choice::new(
                    i18n.tr("paste-warn-dont-ask", &[]),
                    false,
                    answer(PasteAnswer::DontAskAgain),
                ),
                Choice::new(
                    i18n.tr("paste-warn-paste", &[]),
                    true,
                    answer(PasteAnswer::Paste),
                ),
            ],
        );
    }

    /// The connection was refused because the server's key changed (FR-016b): explain the
    /// risk, show the new fingerprint and the command that removes the old key, and offer to
    /// check again (reconnect) once the user has dealt with it.
    fn warn_changed_key(
        &self,
        id: SessionId,
        tail: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(host) = self.live.get(&id).map(|l| l.host.clone()) else {
            return;
        };
        let rooty_ssh::host_keys::Diagnosis::HostKeyChanged(changed) =
            rooty_ssh::host_keys::diagnose(tail)
        else {
            return;
        };
        cx.emit(TabsEvent::HostKeyChanged {
            host: host.id.clone(),
        });
        let i18n = &self.i18n;
        let (file, line) = changed.offending.clone().map_or_else(
            || ("known_hosts".to_owned(), String::from("?")),
            |(f, l)| (f.display().to_string(), l.to_string()),
        );
        let mut body = vec![
            i18n.tr_text(
                "host-key-changed-explain",
                &[("host", host.id.clone()), ("file", file), ("line", line)],
            )
            .into(),
        ];
        if let Some(fp) = &changed.new_fingerprint {
            body.push(
                i18n.tr_text(
                    "host-key-changed-fingerprint",
                    &[("fingerprint", fp.clone())],
                )
                .into(),
            );
        }
        let command = rooty_ssh::host_keys::removal_command(
            &changed,
            &host.effective.hostname,
            host.effective.port,
        );
        body.push(i18n.tr("host-key-changed-command", &[]).into());
        let this = cx.entity().downgrade();
        let copied = command.clone();
        dialogs::choices(
            window,
            cx,
            i18n.tr("host-key-changed", &[]).into(),
            body,
            Some(command.into()),
            vec![
                Choice::close(i18n.tr("details-close", &[])),
                Choice::new(
                    i18n.tr("host-key-copy-command", &[]),
                    false,
                    move |_, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(copied.clone()));
                    },
                ),
                Choice::new(
                    i18n.tr("host-key-check-again", &[]),
                    true,
                    move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.reconnect(id, window, cx));
                    },
                ),
            ],
        );
    }

    /// Reconnects a disconnected tab with the host's current settings.
    fn reconnect(&mut self, id: SessionId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(services) = self.services.clone() else {
            return;
        };
        let Some(live) = self.live.get(&id) else {
            return;
        };
        let host = live.host.clone();
        let Some(tab) = self.model.get_mut(id) else {
            return;
        };
        if tab
            .session
            .reconnect(host.host_key_policy, SystemTime::now())
            .is_err()
        {
            return;
        }
        if let Some((token, _)) = &live.askpass {
            services.broker.new_attempt(token);
        }
        let askpass = live
            .askpass
            .as_ref()
            .map(|(token, listener)| AskpassSession {
                token: token.clone(),
                endpoint: listener.endpoint().to_owned(),
            });
        let ctx = self.connect_context(&services);
        let spawn = session_spawn(&host, &ctx, askpass.as_ref());
        let view = live.view.clone();
        view.update(cx, |v, cx| v.start(&spawn, cx));
        cx.emit(TabsEvent::Started { id, host: host.id });
        window.focus(&view.focus_handle(cx), cx);
        cx.notify();
    }

    /// Typed secrets of connected sessions that were not asked again: offer to save them.
    fn offer_settled_secrets(&mut self, cx: &mut Context<Self>) {
        let Some(services) = self.services.clone() else {
            return;
        };
        for (id, live) in &self.live {
            let connected = self
                .model
                .get(*id)
                .is_some_and(|t| t.session.state == State::Connected);
            let Some((token, _)) = &live.askpass else {
                continue;
            };
            if !connected || !services.broker.has_typed(token) {
                continue;
            }
            if let Some((account, secret)) = services.broker.take_settled(token, SAVE_OFFER_AFTER) {
                cx.emit(TabsEvent::OfferSave { account, secret });
            }
        }
    }

    /// Close requested (button, middle click, `tabs::Close`).
    fn request_close(&mut self, id: SessionId, window: &mut Window, cx: &mut Context<Self>) {
        match self.model.request_close(id) {
            Close::Confirm => {
                let i18n = &self.i18n;
                let host = self.host_of(id);
                let this = cx.entity().downgrade();
                dialogs::choices(
                    window,
                    cx,
                    i18n.tr_text("tab-close-confirm-title", &[("host", host)])
                        .into(),
                    vec![i18n.tr("tab-close-confirm-body", &[]).into()],
                    None,
                    vec![
                        Choice::close(i18n.tr("dialog-cancel", &[])),
                        Choice::new(i18n.tr("tab-close-confirm-ok", &[]), true, move |_, cx| {
                            let _ = this.update(cx, |this, cx| this.finish_close(id, cx));
                        }),
                    ],
                );
            }
            Close::Closed => self.finish_close(id, cx),
            Close::Unknown => {}
        }
    }

    fn finish_close(&mut self, id: SessionId, cx: &mut Context<Self>) {
        if let Some(live) = self.live.remove(&id) {
            live.view.update(cx, |v, _| v.kill());
            if let Some((token, listener)) = live.askpass {
                listener.close();
                if let Some(s) = &self.services {
                    s.broker.revoke(&token);
                }
            }
        }
        if let Some(t) = self.model.get_mut(id)
            && !matches!(t.session.state, State::Disconnected { .. })
        {
            let end = t.session.on_exit(None, "", true);
            let record = t.record.take();
            cx.emit(TabsEvent::Ended { record, end });
        }
        self.model.remove(id);
        cx.emit(TabsEvent::LayoutChanged);
        cx.notify();
    }

    fn activate(&mut self, id: SessionId, window: &mut Window, cx: &mut Context<Self>) {
        self.model.activate(id);
        if let Some(live) = self.live.get(&id) {
            window.focus(&live.view.focus_handle(cx), cx);
        }
        self.spoken = self.tab_announcement(id);
        cx.emit(TabsEvent::LayoutChanged);
        cx.notify();
    }

    /// Activates the tab at `index` and focuses its terminal (restore).
    pub fn activate_at(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.model.activate_index(index);
        self.focus_active(window, cx);
        cx.emit(TabsEvent::LayoutChanged);
        cx.notify();
    }

    fn focus_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.active_terminal_focus(cx) {
            window.focus(&f, cx);
        }
        if let Some(id) = self.model.active() {
            self.spoken = self.tab_announcement(id);
        }
    }

    /// "host, state" for the screen reader, as the tab's own label says it.
    fn tab_announcement(&self, id: SessionId) -> String {
        let (title, markers) = self.tab_label(id);
        let state = markers
            .first()
            .cloned()
            .unwrap_or_else(|| self.i18n.tr("tab-state-connected", &[]));
        self.i18n
            .tr_text("tab-label", &[("host", title), ("state", state)])
    }

    fn speech_text(&self, speech: &Speech) -> String {
        let i18n = &self.i18n;
        match speech {
            Speech::Output(Announcement::Lines(lines)) => lines.join("\n"),
            Speech::Output(Announcement::Summary(n)) => {
                i18n.tr("terminal-output-lines", &[("count", (*n).into())])
            }
            Speech::ReviewLine {
                text,
                line,
                total,
                started,
            } => {
                let text = if text.trim().is_empty() {
                    i18n.tr("terminal-review-blank", &[])
                } else {
                    text.clone()
                };
                let id = if *started {
                    "terminal-review-start"
                } else {
                    "terminal-review-line"
                };
                i18n.tr(
                    id,
                    &[
                        ("text", text.into()),
                        ("line", (*line).into()),
                        ("total", (*total).into()),
                    ],
                )
            }
            Speech::ReviewEdge => i18n.tr("terminal-review-edge", &[]),
            Speech::ReviewEnded => i18n.tr("terminal-review-end", &[]),
        }
    }

    /// Turns reading new output aloud on or off in every tab.
    pub fn set_announce(&mut self, on: bool, cx: &mut Context<Self>) {
        for live in self.live.values() {
            live.view.update(cx, |v, _| v.set_announce(on));
        }
    }

    fn next(&mut self, _: &act::tabs::Next, window: &mut Window, cx: &mut Context<Self>) {
        self.model.cycle(true);
        self.focus_active(window, cx);
        cx.notify();
    }

    fn prev(&mut self, _: &act::tabs::Prev, window: &mut Window, cx: &mut Context<Self>) {
        self.model.cycle(false);
        self.focus_active(window, cx);
        cx.notify();
    }

    fn close_active(&mut self, _: &act::tabs::Close, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.model.active() {
            self.request_close(id, window, cx);
        }
    }

    fn reconnect_active(
        &mut self,
        _: &act::tabs::Reconnect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.model.active() {
            self.reconnect(id, window, cx);
        }
    }

    fn tab_label(&self, id: SessionId) -> (String, Vec<String>) {
        let Some(tab) = self.model.get(id) else {
            return (String::new(), Vec::new());
        };
        let markers = self
            .model
            .markers(id)
            .into_iter()
            .map(|m| self.i18n.tr(m, &[]))
            .collect();
        (tab.title(), markers)
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let active = self.model.active();
        let mut bar = div()
            .id("tab-bar")
            .track_focus(&self.bar_focus)
            .role(Role::TabList)
            .aria_label(SharedString::from(self.i18n.tr("tab-bar-region", &[])))
            .flex()
            .flex_row()
            .gap_1()
            .px_1()
            .border_b_1()
            .border_color(theme.border)
            .overflow_x_scroll();
        for (index, tab) in self.model.tabs().iter().enumerate() {
            let id = tab.session.id;
            let (title, markers) = self.tab_label(id);
            let selected = active == Some(id);
            let state = markers
                .first()
                .cloned()
                .unwrap_or_else(|| self.i18n.tr("tab-state-connected", &[]));
            let label = SharedString::from(
                self.i18n
                    .tr_text("tab-label", &[("host", title.clone()), ("state", state)]),
            );
            let close_label = SharedString::from(self.i18n.tr("tab-close", &[]));
            let mut item = div()
                .id(("tab", usize::try_from(id.0).unwrap_or(usize::MAX)))
                .role(Role::Tab)
                .aria_label(label.clone())
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_1()
                .rounded_t_md()
                .cursor_pointer()
                .when(selected, |d| {
                    d.bg(theme.secondary)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                })
                .on_click(cx.listener(move |this, _, window, cx| this.activate(id, window, cx)))
                .on_drag(
                    DraggedTab {
                        id,
                        label: title.clone().into(),
                    },
                    |d, _, _, cx| cx.new(|_| d.clone()),
                )
                .drag_over::<DraggedTab>(|s, _, _, cx| s.bg(cx.theme().accent))
                .on_drop(cx.listener(move |this, d: &DraggedTab, _, cx| {
                    this.model.move_tab(d.id, index);
                    cx.emit(TabsEvent::LayoutChanged);
                    cx.notify();
                }))
                .child(title);
            for m in markers {
                item = item.child(
                    div()
                        .text_xs()
                        .px_1()
                        .rounded_sm()
                        .border_1()
                        .border_color(theme.border)
                        .child(m),
                );
            }
            item = item.child(
                Button::new(("tab-close", usize::try_from(id.0).unwrap_or(usize::MAX)))
                    .ghost()
                    .xsmall()
                    .label("×")
                    .tooltip(close_label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.request_close(id, window, cx);
                    })),
            );
            bar = bar.child(item);
        }
        bar
    }

    /// The banner over a disconnected terminal: how it ended, and Reconnect when possible.
    fn disconnected_banner(
        &self,
        id: SessionId,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let tab = self.model.get(id)?;
        let State::Disconnected { end, .. } = tab.session.state else {
            return None;
        };
        let theme = cx.theme().clone();
        let i18n = &self.i18n;
        let mut banner = div()
            .id("disconnected")
            .role(Role::Status)
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .bg(theme.secondary)
            .child(format!(
                "{} — {}",
                i18n.tr("tab-disconnected", &[]),
                i18n.tr(end.message_id(), &[])
            ));
        match tab.session.can_reconnect() {
            Ok(()) => {
                banner = banner
                    .child(
                        Button::new("tab-reconnect")
                            .primary()
                            .small()
                            .label(i18n.tr("tab-reconnect", &[]))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.reconnect(id, window, cx);
                            })),
                    )
                    .child(div().text_sm().child(i18n.tr("tab-reconnect-hint", &[])));
            }
            Err(why) => {
                banner = banner.child(div().text_sm().child(i18n.tr(why.message_id(), &[])));
            }
        }
        Some(banner)
    }
}

/// Registers the session with the broker and starts its socket. Without it the session
/// still works; `ssh` then asks in the terminal.
fn register_askpass(services: &Services, host: &str) -> Option<(AskpassSession, Listener)> {
    services.ctx.askpass_program.as_ref()?;
    let token = services
        .broker
        .register(host)
        .map_err(|e| tracing::warn!(error = %e, "askpass token not created"))
        .ok()?;
    match listen(Arc::clone(&services.broker), &services.askpass_dir, &token) {
        Ok(listener) => {
            let endpoint = listener.endpoint().to_owned();
            Some((AskpassSession { token, endpoint }, listener))
        }
        Err(e) => {
            tracing::warn!(error = %e, "askpass socket not started");
            services.broker.revoke(&token);
            None
        }
    }
}

impl Render for TabsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.model.active();
        let banner = active.and_then(|id| self.disconnected_banner(id, cx));
        let terminal = active
            .and_then(|id| self.live.get(&id))
            .map(|l| l.view.clone());
        let visible = !self.model.is_empty();
        div()
            .id("tabs")
            .key_context("Tabs")
            .on_action(cx.listener(Self::next))
            .on_action(cx.listener(Self::prev))
            .on_action(cx.listener(Self::close_active))
            .on_action(cx.listener(Self::reconnect_active))
            .flex()
            .flex_col()
            .when(visible, |d| d.flex_1().min_h_0())
            .child(self.tab_bar(cx))
            .child(
                // Read by screen readers, not shown.
                div()
                    .absolute()
                    .size_0()
                    .overflow_hidden()
                    .child(LiveRegion::new(
                        "terminal-speech",
                        SharedString::from(self.spoken.clone()),
                    )),
            )
            .children(banner)
            .child(
                div()
                    .id("terminal-area")
                    .track_focus(&self.terminal_focus)
                    .flex_1()
                    .min_h_0()
                    .children(terminal),
            )
    }
}
