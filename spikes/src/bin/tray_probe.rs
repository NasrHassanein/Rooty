//! Spike T012: tray icon inside a GPUI app, and `rooty://` links (research R12, R26).
//!
//! Creates a tray icon with a two-item menu on GPUI's main thread and logs whether that
//! worked. Every `rooty://` link it receives — as a command-line argument (Windows, Linux)
//! or through GPUI's open-URL callback (macOS) — is appended to
//! `<temp dir>/rooty-spike-links.log`, because an app started by the OS has no console.
//!
//! Env: `SPIKE_SECONDS` (default 8).

use std::io::Write;
use std::time::Duration;

use gpui::App;
use tray_icon::menu::{Menu, MenuItem};
use tray_icon::{Icon, TrayIconBuilder};

fn log(key: &str, value: impl std::fmt::Display) {
    let line = format!("SPIKE tray {key}={value}");
    println!("{line}");
    let path = std::env::temp_dir().join("rooty-spike-links.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

fn icon() -> Icon {
    // 32x32 teal square with a lighter border, generated so no asset file is needed.
    let mut rgba = Vec::with_capacity(32 * 32 * 4);
    for y in 0..32 {
        for x in 0..32 {
            let edge = x < 3 || y < 3 || x > 28 || y > 28;
            rgba.extend_from_slice(if edge { &[180, 240, 230, 255] } else { &[0, 128, 128, 255] });
        }
    }
    Icon::from_rgba(rgba, 32, 32).expect("icon")
}

fn main() {
    let seconds: u64 = std::env::var("SPIKE_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(8);
    let args: Vec<String> = std::env::args().skip(1).collect();
    log("start", format!("os={} pid={} args={args:?}", std::env::consts::OS, std::process::id()));
    for a in args.iter().filter(|a| a.starts_with("rooty://")) {
        log("link_arg", a);
    }
    let app = gpui_platform::application();
    app.on_open_urls(|urls| {
        for u in urls {
            log("link_open_urls", u);
        }
    });
    app.run(move |cx: &mut App| {
        let menu = Menu::new();
        let show = MenuItem::new("Show Rooty", true, None);
        let quit = MenuItem::new("Quit", true, None);
        let menu_ok = menu.append_items(&[&show, &quit]);
        let tray = TrayIconBuilder::new()
            .with_tooltip("Rooty Spike")
            .with_icon(icon())
            .with_menu(Box::new(menu))
            .build();
        match &tray {
            Ok(_) => log("tray_build", format!("ok menu={menu_ok:?}")),
            Err(e) => log("tray_build", format!("error {e}")),
        }
        cx.spawn(async move |cx| {
            let _keep = tray;
            cx.background_executor().timer(Duration::from_secs(seconds)).await;
            log("quit", seconds);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
