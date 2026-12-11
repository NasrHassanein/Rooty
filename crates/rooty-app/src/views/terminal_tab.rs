//! One terminal tab (FR-017a): runs `ssh` in a PTY, feeds its output to the emulator, sends
//! keys and pastes, applies the sequence policy (FR-017e), copies selections, scrolls the
//! scrollback, follows the window size, and draws the terminal element. Decisions that need
//! the user (clipboard writes, risky pastes) and state changes go to the owner as events.

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, Pixels, Render, ScrollDelta, ScrollEvent, SharedString,
    Styled as _, Task, Window, div,
};
use rooty_settings::settings::{ClipboardWrite, HostTerminal, PasteWarning, Profile};
use rooty_settings::themes::Theme;
use rooty_terminal::core::a11y_throttle::{Announcement, Throttle};
use rooty_terminal::core::emulator::Emulator;
use rooty_terminal::core::keys::{KeyMode, Mods, encode};
use rooty_terminal::core::policy::{self, Action, Paste};
use rooty_terminal::core::pty::{Pty, Size, Spawn};
use rooty_terminal::core::session::SessionId;
use rooty_terminal::view::a11y::{Move, OutputLines, Review};
use rooty_terminal::view::element::{CursorView, Metrics, cell_at, terminal};
use rooty_terminal::view::frame;

use crate::actions::gpui_actions as act;

/// How often output is collected.
const POLL: Duration = Duration::from_millis(8);
/// Cursor blink half-period.
const BLINK: Duration = Duration::from_millis(530);
/// Most output fed per poll, so a flood cannot freeze the window.
const MAX_BYTES_PER_POLL: usize = 512 * 1024;

/// What the tab tells its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalEvent {
    /// First output of this connection attempt.
    FirstOutput,
    /// Something for the screen reader (FR-010d).
    Speak(Speech),
    /// Remote title set (`None` = reset).
    Title(Option<String>),
    /// `ssh` ended.
    Exited {
        /// Exit code.
        code: Option<u32>,
        /// Last output, for the failure reason.
        tail: String,
    },
    /// `ssh` could not be started.
    SpawnFailed,
    /// Ring the bell.
    Bell,
    /// The host wants to set the clipboard and the host's choice is Ask.
    AskClipboard(String),
    /// A risky paste needs the warning first.
    PasteWarning {
        /// The text to paste if confirmed.
        text: String,
        /// Visible preview.
        preview: String,
    },
    /// Enter was pressed in a disconnected tab.
    ReconnectRequested,
}

/// Where the `ssh` process is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Started, no output yet.
    Starting,
    /// Output arrived.
    Running,
    /// Ended or never started.
    Ended,
}

/// One terminal.
pub struct TerminalTabView {
    id: SessionId,
    pty: Option<Pty>,
    emu: Emulator,
    theme: Theme,
    dark: bool,
    profile: Profile,
    family: SharedString,
    metrics: Option<Metrics>,
    size: Size,
    bounds: Option<Bounds<Pixels>>,
    prefs: HostTerminal,
    focus: FocusHandle,
    blink_on: bool,
    phase: Phase,
    selecting: bool,
    /// Screen-reader state (FR-010d).
    reader: Reader,
    poll_task: Task<()>,
    blink_task: Task<()>,
}

impl EventEmitter<TerminalEvent> for TerminalTabView {}

impl Focusable for TerminalTabView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// How a tab looks and behaves for its host.
#[derive(Debug, Clone)]
pub struct Look {
    /// The appearance profile in effect for the host.
    pub profile: Profile,
    /// The profile's theme.
    pub theme: Theme,
    /// Font family when the profile names none (the UI's monospace font).
    pub default_family: SharedString,
    /// Scrollback length.
    pub scrollback: usize,
    /// The host's clipboard and paste choices.
    pub prefs: HostTerminal,
    /// Dark mode.
    pub dark: bool,
    /// Read new output aloud (FR-010d).
    pub announce: bool,
}

/// New-output announcements and line review (FR-010d).
struct Reader {
    throttle: Throttle,
    out_lines: OutputLines,
    /// Line review, while on.
    review: Option<Review>,
    /// Whether the terminal had focus at the last frame (output is read only then).
    has_focus: bool,
}

/// What the screen reader should say for a terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Speech {
    /// New output (throttled).
    Output(Announcement),
    /// A reviewed line; `started` on the first line of a review.
    ReviewLine {
        /// The line ("" for blank).
        text: String,
        /// Line number from 1.
        line: usize,
        /// Lines in all.
        total: usize,
        /// Review just started.
        started: bool,
    },
    /// Review is already at the first or last line.
    ReviewEdge,
    /// Review ended.
    ReviewEnded,
}

impl Speech {
    fn review_line(review: &Review, started: bool) -> Self {
        let (line, total) = review.position();
        Self::ReviewLine {
            text: review.line().to_owned(),
            line,
            total,
            started,
        }
    }
}

impl TerminalTabView {
    /// A tab that starts `spawn` once it knows its size.
    pub fn new(id: SessionId, setup: Look, spawn: &Spawn, cx: &mut Context<Self>) -> Self {
        let size = Size { cols: 80, rows: 24 };
        let family = if setup.profile.font_family.is_empty() {
            setup.default_family
        } else {
            SharedString::from(setup.profile.font_family.clone())
        };
        let mut me = Self {
            id,
            pty: None,
            emu: Emulator::new(size, setup.scrollback),
            theme: setup.theme,
            dark: setup.dark,
            profile: setup.profile,
            family,
            metrics: None,
            size,
            bounds: None,
            prefs: setup.prefs,
            focus: cx.focus_handle(),
            blink_on: true,
            phase: Phase::Ended,
            selecting: false,
            reader: Reader {
                throttle: Throttle::new(setup.announce),
                out_lines: OutputLines::default(),
                review: None,
                has_focus: false,
            },
            poll_task: Task::ready(()),
            blink_task: Task::ready(()),
        };
        me.start(spawn, cx);
        me
    }

    /// The session id.
    #[must_use]
    pub fn id(&self) -> SessionId {
        self.id
    }

    /// Starts (or restarts, for Reconnect) `ssh`. The screen is kept, so the old output
    /// stays visible above the new session.
    pub fn start(&mut self, spawn: &Spawn, cx: &mut Context<Self>) {
        match Pty::spawn(spawn, self.size) {
            Ok(pty) => {
                self.pty = Some(pty);
                self.phase = Phase::Starting;
                self.poll_task = cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor().timer(POLL).await;
                        let alive = this.update(cx, Self::pump).unwrap_or(false);
                        if !alive {
                            break;
                        }
                    }
                });
                self.restart_blink(cx);
            }
            Err(e) => {
                tracing::warn!(error = %e, "ssh could not be started");
                self.phase = Phase::Ended;
                cx.emit(TerminalEvent::SpawnFailed);
            }
        }
    }

    /// Collects output and events; returns false once `ssh` has ended.
    fn pump(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pty) = self.pty.as_mut() else {
            return false;
        };
        let mut fed = 0;
        let mut changed = false;
        while fed < MAX_BYTES_PER_POLL {
            let Ok(bytes) = pty.output().try_recv() else {
                break;
            };
            fed += bytes.len();
            self.emu.feed(&bytes);
            let lines = self.reader.out_lines.push(&bytes);
            if self.reader.has_focus {
                self.reader.throttle.on_lines(lines, Instant::now());
            }
            changed = true;
        }
        if changed && self.phase == Phase::Starting {
            self.phase = Phase::Running;
            cx.emit(TerminalEvent::FirstOutput);
        }
        for event in self.emu.take_events() {
            match policy::decide(event, self.prefs.clipboard_write) {
                Action::Reply(r) => {
                    if let Some(pty) = self.pty.as_mut() {
                        let _ = pty.write(r.as_bytes());
                    }
                }
                Action::CopyToClipboard(text) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                Action::AskClipboard(text) => cx.emit(TerminalEvent::AskClipboard(text)),
                Action::Title(t) => cx.emit(TerminalEvent::Title(Some(t))),
                Action::ResetTitle => cx.emit(TerminalEvent::Title(None)),
                Action::Bell => cx.emit(TerminalEvent::Bell),
                Action::Redraw => changed = true,
                Action::Ignore => {}
            }
        }
        if let Some(said) = self.reader.throttle.poll(Instant::now()) {
            cx.emit(TerminalEvent::Speak(Speech::Output(said)));
        }
        if changed {
            cx.notify();
        }
        if let Some(code) = self
            .pty
            .as_mut()
            .filter(|_| fed < MAX_BYTES_PER_POLL)
            .and_then(|p| p.try_wait().ok().flatten())
        {
            // Output written just before exit may still be queued.
            if let Some(pty) = self.pty.as_ref() {
                while let Ok(bytes) = pty.output().try_recv() {
                    self.emu.feed(&bytes);
                }
            }
            self.phase = Phase::Ended;
            self.pty = None;
            cx.emit(TerminalEvent::Exited {
                code: Some(code),
                tail: self.emu.tail_text(),
            });
            cx.notify();
            return false;
        }
        true
    }

    /// Ends the session (tab closed): kills `ssh`.
    pub fn kill(&mut self) {
        if let Some(mut pty) = self.pty.take() {
            pty.kill();
        }
        self.phase = Phase::Ended;
    }

    /// Whether `ssh` still runs.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.phase != Phase::Ended
    }

    /// The host's clipboard or paste choice changed.
    pub fn set_prefs(&mut self, prefs: HostTerminal) {
        self.prefs = prefs;
    }

    /// Light/dark mode changed.
    pub fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.dark = dark;
        cx.notify();
    }

    /// Sends bytes to `ssh` (typing, confirmed pastes).
    pub fn send(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        if let Some(pty) = self.pty.as_mut() {
            let _ = pty.write(bytes);
            self.emu.scroll_to_bottom();
            self.emu.clear_selection();
            self.restart_blink(cx);
            cx.notify();
        }
    }

    /// Pastes text after the user confirmed the warning.
    pub fn paste_confirmed(&mut self, text: &str, cx: &mut Context<Self>) {
        let bytes = policy::paste_bytes(text, self.emu.bracketed_paste());
        self.send(bytes.as_bytes(), cx);
    }

    /// The text of the screen and scrollback (for line review, FR-010d).
    #[must_use]
    pub fn screen_text(&self) -> Vec<String> {
        self.emu.all_text()
    }

    /// Turns reading new output aloud on or off.
    pub fn set_announce(&mut self, on: bool) {
        self.reader.throttle.set_enabled(on);
    }

    /// `terminal::ReviewMode`: starts or ends line review.
    fn toggle_review(
        &mut self,
        _: &act::terminal::ReviewMode,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reader.review.take().is_some() {
            cx.emit(TerminalEvent::Speak(Speech::ReviewEnded));
        } else {
            let review = Review::open(self.emu.all_text());
            cx.emit(TerminalEvent::Speak(Speech::review_line(&review, true)));
            self.reader.review = Some(review);
        }
        cx.stop_propagation();
    }

    /// Review keys: arrows, Page Up/Down, Home/End move; Escape ends review. Other keys
    /// end review and go to the session as usual.
    fn review_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(review) = self.reader.review.as_mut() else {
            return false;
        };
        let to = match key {
            "up" => Move::Up,
            "down" => Move::Down,
            "pageup" => Move::PageUp,
            "pagedown" => Move::PageDown,
            "home" => Move::Top,
            "end" => Move::Bottom,
            "escape" => {
                self.reader.review = None;
                cx.emit(TerminalEvent::Speak(Speech::ReviewEnded));
                return true;
            }
            _ => {
                self.reader.review = None;
                return false;
            }
        };
        let moved = review.go(to, usize::from(self.size.rows));
        cx.emit(TerminalEvent::Speak(if moved {
            Speech::review_line(review, false)
        } else {
            Speech::ReviewEdge
        }));
        true
    }

    fn restart_blink(&mut self, cx: &mut Context<Self>) {
        self.blink_on = true;
        if !self.profile.cursor_blink {
            self.blink_task = Task::ready(());
            return;
        }
        self.blink_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let ok = this
                    .update(cx, |this, cx| {
                        this.blink_on = !this.blink_on;
                        cx.notify();
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        });
    }

    fn on_key(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if self.review_key(&k.key, cx) {
            cx.stop_propagation();
            return;
        }
        if !self.is_running() {
            if k.key == "enter" && !k.modifiers.platform && !k.modifiers.control {
                cx.emit(TerminalEvent::ReconnectRequested);
                cx.stop_propagation();
            }
            return;
        }
        let mods = Mods {
            ctrl: k.modifiers.control,
            alt: k.modifiers.alt,
            shift: k.modifiers.shift,
            platform: k.modifiers.platform,
        };
        let state = KeyMode {
            app_cursor: self.emu.app_cursor(),
            alt_is_meta: !cfg!(target_os = "macos"),
        };
        if let Some(bytes) = encode(&k.key, k.key_char.as_deref(), mods, state) {
            self.send(&bytes, cx);
            cx.stop_propagation();
        }
    }

    fn copy(&mut self, _: &act::terminal::Copy, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.emu.selection_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn paste(&mut self, _: &act::terminal::Paste, _: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return;
        };
        if !self.is_running() || text.is_empty() {
            return;
        }
        match policy::paste(&text, self.emu.bracketed_paste(), self.prefs.paste_warning) {
            Paste::Send(bytes) => self.send(bytes.as_bytes(), cx),
            Paste::Warn { preview } => cx.emit(TerminalEvent::PasteWarning { text, preview }),
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.metrics.as_ref() else {
            return;
        };
        let lines = match event.delta {
            ScrollDelta::Lines(p) => p.y,
            ScrollDelta::Pixels(p) => p.y / m.cell.height,
        };
        // Whole lines; small trackpad steps accumulate in the OS's delta.
        #[allow(clippy::cast_possible_truncation)]
        let n = lines.round().clamp(-1000.0, 1000.0) as i32;
        if n != 0 {
            self.emu.scroll(n);
            cx.notify();
        }
    }

    fn cell(&self, position: gpui::Point<Pixels>) -> Option<(usize, usize)> {
        Some(cell_at(
            self.metrics.as_ref()?,
            self.bounds?.origin,
            position,
        ))
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        if let Some((row, col)) = self.cell(event.position) {
            self.emu
                .start_selection(row, col, event.click_count == 2, event.click_count >= 3);
            self.selecting = true;
            cx.notify();
        }
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selecting || event.pressed_button != Some(MouseButton::Left) {
            self.selecting = false;
            return;
        }
        if let Some((row, col)) = self.cell(event.position) {
            self.emu.extend_selection(row, col);
            cx.notify();
        }
    }

    /// The layout gave the terminal `bounds`: resize the grid and the PTY if it changed.
    fn layout(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        self.bounds = Some(bounds);
        let Some(m) = self.metrics.as_ref() else {
            return;
        };
        let size = m.grid(bounds.size);
        if size != self.size {
            self.size = size;
            self.emu.resize(size);
            if let Some(pty) = self.pty.as_mut()
                && let Err(e) = pty.resize(size)
            {
                tracing::debug!(error = %e, "terminal resize failed");
            }
            cx.notify();
        }
    }
}

impl Render for TerminalTabView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[allow(clippy::cast_precision_loss)]
        let font_size = self.profile.font_size as f32;
        let metrics = self
            .metrics
            .get_or_insert_with(|| Metrics::measure(self.family.clone(), font_size, window))
            .clone();
        let palette = self.theme.palette(self.dark);
        let snapshot = frame::build(
            self.emu.term(),
            palette,
            self.profile.cursor,
            self.profile.cursor_blink,
        );
        let focused = self.focus.is_focused(window);
        self.reader.has_focus = focused;
        let cursor = CursorView {
            visible: !focused || self.blink_on || !self.profile.cursor_blink,
            focused,
        };
        let weak = cx.entity().downgrade();
        let on_size = Box::new(
            move |bounds: Bounds<Pixels>, _: &mut Window, cx: &mut App| {
                let weak = weak.clone();
                cx.defer(move |cx| {
                    let _ = weak.update(cx, |this, cx| this.layout(bounds, cx));
                });
            },
        );
        div()
            .id(("terminal", usize::try_from(self.id.0).unwrap_or(usize::MAX)))
            .key_context("Terminal")
            .track_focus(&self.focus)
            .size_full()
            .on_key_down(cx.listener(Self::on_key))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::toggle_review))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(terminal(snapshot, metrics, cursor, on_size))
    }
}

/// The clipboard question was answered: the copy to do now and the choice to store.
#[must_use]
pub fn clipboard_answer(answer: policy::ClipboardAnswer) -> (bool, Option<ClipboardWrite>) {
    answer.apply()
}

/// The paste warning was answered: whether to paste and the choice to store.
#[must_use]
pub fn paste_answer(answer: policy::PasteAnswer) -> (bool, Option<PasteWarning>) {
    answer.apply()
}
