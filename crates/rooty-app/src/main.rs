//! Rooty desktop application binary: GPUI shell, views, and OS integration.

use std::process::ExitCode;
use std::sync::Mutex;
use std::time::SystemTime;

use gpui::{App, AppContext as _, Bounds, WindowBounds, WindowOptions, px, size};
use gpui_component::Root;
use rooty_app::actions::{CurrentKeymap, bind_keys};
use rooty_app::app_state::AppState;
use rooty_app::i18n::I18n;
use rooty_app::logging::{
    LevelSwitch, LogLayer, StartLevel, prune_old_logs, rotating_writer, start_level,
};
use rooty_app::os_appearance;
use rooty_app::single_instance::{self, InstanceLock, Setup, Startup};
use rooty_app::startup::{self, Mode};
use rooty_app::theme::OsAppearance;
use rooty_app::views::root::{RootView, is_dark};
use rooty_settings::paths::in_flatpak;
use rooty_settings::settings::LogLevel;
use rooty_settings::{AdminPolicy, InstallKind, Paths};
use tracing_subscriber::layer::SubscriberExt as _;

/// Keeps the single-instance lock for the life of the process.
static INSTANCE_LOCK: Mutex<Option<InstanceLock>> = Mutex::new(None);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let launch = match startup::mode(|k| std::env::var_os(k), &args) {
        // Started by `ssh` as askpass: no UI, no single-instance check, no logging (the
        // secret must never reach a log).
        Mode::Askpass => {
            let prompt = args.first().map_or("", String::as_str);
            let env = |k: &str| std::env::var(k).ok();
            let code = rooty_ssh::askpass::run_helper(prompt, &env, &mut std::io::stdout().lock());
            return if code == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
        Mode::App(launch) => launch,
    };
    let rejected_link = launch.rejected_link;
    let request = launch.request;
    let i18n = I18n::for_os().or_else(|_| I18n::new(None));
    let Ok(i18n) = i18n else {
        return ExitCode::FAILURE;
    };
    let Some(paths) = Paths::current() else {
        eprintln!("rooty: home folder not found");
        return ExitCode::FAILURE;
    };
    let level = init_logging(&paths);
    if let Some(why) = rejected_link {
        tracing::warn!(?why, "rooty:// link rejected at launch");
    }

    let setup = Setup {
        state_dir: paths.state.clone(),
        runtime_dir: paths.runtime.clone(),
        os_session: rooty_app::os_session::current(),
        user: startup::user_name(|k| std::env::var_os(k)),
    };
    let requests = match single_instance::start(&setup, &request) {
        Ok(Startup::Primary(primary)) => {
            let (lock, requests) = primary.into_parts();
            if let Ok(mut slot) = INSTANCE_LOCK.lock() {
                *slot = Some(lock);
            }
            Some(requests)
        }
        Ok(Startup::Forwarded) => return ExitCode::SUCCESS,
        Ok(Startup::OtherSession) => {
            eprintln!("{}", i18n.tr("startup-other-session", &[]));
            return ExitCode::SUCCESS;
        }
        Ok(Startup::NotResponding(reason)) => {
            eprintln!(
                "{}",
                i18n.tr("startup-not-responding", &[("reason", reason.into())])
            );
            return ExitCode::FAILURE;
        }
        Err(e) => {
            tracing::warn!(error = %e, "single-instance setup failed; continuing without it");
            None
        }
    };

    let install = if in_flatpak() {
        InstallKind::Flatpak
    } else {
        InstallKind::Standalone
    };
    early_update_guard(&paths, install);
    run_ui(
        paths,
        i18n,
        level,
        Launched {
            request,
            rejected_link,
            requests,
        },
    );
    ExitCode::SUCCESS
}

/// The early update guard (FR-028a): counts this start before any UI exists, rolls back after
/// two failed starts, and starts the 60-second watchdog. `AppImage` and macOS only; the
/// Windows launcher and the package managers do their own.
fn early_update_guard(paths: &Paths, install: InstallKind) {
    use rooty_app::update_guard::{Start, begin_watchdog, guard_start, restore_and_relaunch};
    if install != InstallKind::Standalone || cfg!(windows) || cfg!(feature = "distro-package") {
        return;
    }
    let version = env!("CARGO_PKG_VERSION");
    if let Some(appimage) = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from) {
        rooty_app::update_guard::apply_pending(&paths.data, &appimage, version, SystemTime::now());
    }
    let (start, saved) = guard_start(&paths.data, version, SystemTime::now());
    if let Err(e) = saved {
        tracing::warn!(error = %e, "could not save the start count");
    }
    if let Start::Rollback { restore, .. } = start {
        restore_and_relaunch(&paths.data, &restore);
    }
    begin_watchdog(paths.data.clone(), version);
}

fn init_logging(paths: &Paths) -> LevelSwitch {
    let level = LevelSwitch::default();
    if std::fs::create_dir_all(&paths.logs).is_ok() {
        let _ = prune_old_logs(&paths.logs, SystemTime::now());
        let layer = LogLayer::new(Box::new(rotating_writer(&paths.logs)), level.clone());
        let _ = tracing::subscriber::set_global_default(tracing_subscriber::registry().with(layer));
    }
    level
}

/// What this launch asked for, and where later launches' requests arrive.
struct Launched {
    request: single_instance::Request,
    rejected_link: Option<rooty_app::launch::LinkRejected>,
    requests: Option<std::sync::mpsc::Receiver<single_instance::Request>>,
}

fn run_ui(paths: Paths, i18n: I18n, level: LevelSwitch, launched: Launched) {
    let Launched {
        request,
        rejected_link,
        requests,
    } = launched;
    let install = if in_flatpak() {
        InstallKind::Flatpak
    } else {
        InstallKind::Standalone
    };
    let data_dir = paths.data.clone();
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_component::init(cx);
        let os = OsAppearance {
            dark: is_dark(cx.window_appearance()),
            ..OsAppearance::default()
        };
        let now = SystemTime::now();
        let state = AppState::load(paths, install, AdminPolicy::current(), i18n, os, now);
        report_unbound(bind_keys(cx, &state.keymap));
        cx.on_keyboard_layout_change(|cx| {
            let keymap = cx.global::<CurrentKeymap>().0.clone();
            report_unbound(bind_keys(cx, &keymap));
        })
        .detach();
        apply_log_level(&state, &level, now);
        install_crash_reporting(&state);
        let title = state.i18n.tr("app-title", &[]);

        let bounds = Bounds::centered(None, size(px(1100.), px(720.)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(title.into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let view = cx.new(|cx| RootView::new(state, os, window, cx));
                view.update(cx, |v, cx| {
                    if let Some(why) = rejected_link {
                        v.link_rejected(why, cx);
                    }
                    v.handle_launch(request, window, cx);
                });
                follow_os_appearance(&view, cx);
                cx.new(|cx| Root::new(view, window, cx))
            },
        );
        let data_dir = data_dir.clone();
        cx.spawn(async move |cx| match window.await {
            Ok(handle) => {
                // The window is up and the settings are loaded: this start succeeded.
                rooty_app::update_guard::mark_success(&data_dir, SystemTime::now());
                if let Some(rx) = requests {
                    cx.update(|cx| listen_for_launches(handle, rx, cx));
                }
            }
            Err(e) => {
                tracing::error!(error = %e, "could not open the main window");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}

/// Keeps the OS appearance subscriptions for the life of the app.
struct AppearanceWatcher(#[allow(dead_code)] os_appearance::Watcher);
impl gpui::Global for AppearanceWatcher {}

/// Re-themes the window whenever the OS accent or contrast changes (FR-010e).
fn follow_os_appearance(view: &gpui::Entity<RootView>, cx: &mut App) {
    let (tx, rx) = async_channel::unbounded();
    let executor = cx.background_executor().clone();
    let watcher = os_appearance::watch(tx, |fut| executor.spawn(fut).detach());
    cx.set_global(AppearanceWatcher(watcher));
    let view = view.downgrade();
    cx.spawn(async move |cx| {
        while let Ok(extras) = rx.recv().await {
            if view
                .update(cx, |v, cx| v.set_os_extras(extras, cx))
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
}

fn apply_log_level(state: &AppState, level: &LevelSwitch, now: SystemTime) {
    let until = rooty_fsutil::time::parse_rfc3339(&state.prefs.debug_until);
    let debug = state.prefs.log_level == LogLevel::Debug;
    level.set_debug(matches!(
        start_level(debug, until, now),
        StartLevel::Debug { .. }
    ));
}

/// Starts keeping crash reports, but only while the user has opted in (FR-031).
fn install_crash_reporting(state: &AppState) {
    let home = state
        .paths
        .ssh
        .parent()
        .map_or_else(|| state.paths.ssh.clone(), std::path::PathBuf::from);
    let redactions = rooty_app::crash::Redactions {
        home,
        user: rooty_app::startup::user_name(|k| std::env::var_os(k)),
        hosts: Vec::new(),
    };
    rooty_app::crash::install_hook(
        state.paths.state.clone(),
        env!("CARGO_PKG_VERSION"),
        redactions,
    );
    rooty_app::crash::set_enabled(state.prefs.crash_reports);
}

fn report_unbound(ids: Vec<String>) {
    for id in ids {
        tracing::error!(action = %id, "default shortcut could not be bound");
    }
}

/// Brings the window forward when a later launch forwards its request (FR-033). Waits on a
/// background thread; the request is handled on the UI thread.
fn listen_for_launches(
    window: gpui::WindowHandle<Root>,
    rx: std::sync::mpsc::Receiver<single_instance::Request>,
    cx: &mut App,
) {
    let (tx, forwarded) = async_channel::unbounded();
    std::thread::spawn(move || {
        while let Ok(request) = rx.recv() {
            if tx.send_blocking(request).is_err() {
                break;
            }
        }
    });
    cx.spawn(async move |cx| {
        while let Ok(request) = forwarded.recv().await {
            tracing::info!(
                hosts = request.hosts.len(),
                "launch forwarded by a later start"
            );
            let _ = window.update(cx, |root, window, cx| {
                window.activate_window();
                if let Ok(view) = root.view().clone().downcast::<RootView>() {
                    view.update(cx, |v, cx| v.handle_launch(request, window, cx));
                }
            });
        }
    })
    .detach();
}
