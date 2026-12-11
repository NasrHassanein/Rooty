//! Spikes T009 (accessibility) and T013 (keyboard layouts, OS appearance).
//!
//! Opens one window with the widgets Rooty needs to be accessible: a host table with
//! column headers, a button, a search field, a terminal-like region, and a live region
//! that announces a notice two seconds after start. It prints `SPIKE ui ...` lines for
//! every key press (keystroke, key char, modifiers) and every appearance change, so a CI
//! job can drive it with injected keys / OS theme switches and read the log, while an
//! OS accessibility client dumps the tree.
//!
//! Env: `SPIKE_SECONDS` (default 20) quits after that long; `SPIKE_SCALE` (default 1.0)
//! multiplies the rem size to emulate 200% text scaling.

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, IntoElement, KeyDownEvent,
    ParentElement as _, Render, Role, SharedString, Styled as _, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, size,
};
use gpui_component::{
    Root,
    button::Button,
    input::{Input, InputState},
    live_region::LiveRegion,
    table::{Column, DataTable, TableDelegate, TableState},
};

gpui::actions!(spike, [PlainTab1, EquivTab1, PlainCtrlShiftA]);

/// Binds Ctrl+Shift+1 twice: as written, and through GPUI's per-layout key equivalents.
/// Re-run on every layout change, as Rooty would.
fn bind(cx: &mut App) {
    cx.clear_key_bindings();
    log(
        "layout",
        format!("id={} name={}", cx.keyboard_layout().id(), cx.keyboard_layout().name()),
    );
    let mut bindings = vec![
        gpui::KeyBinding::new("ctrl-shift-1", PlainTab1, None),
        gpui::KeyBinding::new("ctrl-shift-a", PlainCtrlShiftA, None),
    ];
    match gpui::KeyBinding::load("ctrl-shift-1", Box::new(EquivTab1), None, true, None, cx) {
        Ok(b) => bindings.push(b),
        Err(e) => log("equiv_bind_error", e),
    }
    cx.bind_keys(bindings);
}

const HOSTS: [[&str; 3]; 3] = [
    ["web1", "web1.prod.example.com", "prod, web"],
    ["db1", "db1.prod.example.com", "prod, db"],
    ["bastion", "bastion.example.com", "ops"],
];
const HEADERS: [&str; 3] = ["Name", "Host", "Tags"];

struct Hosts;

impl TableDelegate for Hosts {
    fn columns_count(&self, _: &App) -> usize {
        HEADERS.len()
    }
    fn rows_count(&self, _: &App) -> usize {
        HOSTS.len()
    }
    fn column(&self, col_ix: usize, _: &App) -> Column {
        Column::new(HEADERS[col_ix], HEADERS[col_ix])
    }
    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div().child(HOSTS[row_ix][col_ix])
    }
    fn cell_text(&self, row_ix: usize, col_ix: usize, _: &App) -> String {
        HOSTS[row_ix][col_ix].to_string()
    }
    fn cell_label(&self, row_ix: usize, col_ix: usize, _: &App) -> Option<SharedString> {
        Some(HOSTS[row_ix][col_ix].into())
    }
    fn row_label(&self, row_ix: usize, _: &App) -> Option<SharedString> {
        Some(format!("{}, {}", HOSTS[row_ix][0], HOSTS[row_ix][1]).into())
    }
}

struct Probe {
    focus: FocusHandle,
    table: Entity<TableState<Hosts>>,
    search: Entity<InputState>,
    notice: SharedString,
    started: Instant,
}

fn log(key: &str, value: impl std::fmt::Display) {
    let epoch_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    println!("SPIKE ui {key}={value} epoch_ms={epoch_ms}");
}

impl Probe {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let started = Instant::now();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        log("appearance_initial", format!("{:?}", window.appearance()));
        cx.observe_window_appearance(window, move |_, window, _| {
            log(
                "appearance_changed",
                format!("{:?} after_ms={}", window.appearance(), started.elapsed().as_millis()),
            );
        })
        .detach();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update(cx, |this, cx| {
                this.notice = "Connection to web1 lost".into();
                log("notice_set", &this.notice);
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            focus,
            table: cx.new(|cx| TableState::new(Hosts, window, cx)),
            search: cx.new(|cx| InputState::new(window, cx).placeholder("Search hosts")),
            notice: SharedString::default(),
            started,
        }
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let started = self.started;
        div()
            .id("probe")
            .track_focus(&self.focus)
            .on_action(|_: &PlainTab1, _, _| log("action", "PlainTab1 (ctrl-shift-1 as written)"))
            .on_action(|_: &EquivTab1, _, _| log("action", "EquivTab1 (ctrl-shift-1 via key equivalents)"))
            .on_action(|_: &PlainCtrlShiftA, _, _| log("action", "PlainCtrlShiftA"))
            .on_key_down(move |e: &KeyDownEvent, _, _| {
                let k = &e.keystroke;
                log(
                    "key",
                    format!(
                        "unparsed={} key={:?} key_char={:?} mods={:?} t_ms={}",
                        k.unparse(if cfg!(target_os = "macos") { gpui::OperatingSystem::Mac } else if cfg!(windows) { gpui::OperatingSystem::Windows } else { gpui::OperatingSystem::Linux }),
                        k.key,
                        k.key_char,
                        k.modifiers,
                        started.elapsed().as_millis()
                    ),
                );
            })
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .child(Input::new(&self.search))
            .child(Button::new("connect").label("Connect"))
            .child(div().h(px(160.)).child(DataTable::new(&self.table)))
            .child(
                div()
                    .id("terminal")
                    .role(Role::Terminal)
                    .aria_label("Terminal web1")
                    .font_family("monospace")
                    .child("ROOTY-PROMPT> uptime"),
            )
            .child(LiveRegion::new("notice", self.notice.clone()).assertive())
    }
}

fn main() {
    let seconds: u64 = std::env::var("SPIKE_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
    let scale: f32 = std::env::var("SPIKE_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    log("os", std::env::consts::OS);
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_component::init(cx);
        bind(cx);
        cx.on_keyboard_layout_change(bind).detach();
        let bounds = Bounds::centered(None, size(px(640.), px(480.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Rooty Spike".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                window.set_rem_size(px(16.0 * scale));
                log("rem_size", 16.0 * scale);
                let view = cx.new(|cx| Probe::new(window, cx));
                cx.new(|cx| Root::new(view, window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
        log("window_open", "ok");
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_secs(seconds)).await;
            log("quit", seconds);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
