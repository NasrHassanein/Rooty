//! Accent color and high contrast as the OS reports them, with change notifications and no
//! polling (FR-010e; research R19). Light/dark comes from GPUI's window appearance.
//!
//! - Linux: XDG Settings portal, `org.freedesktop.appearance` `accent-color` and `contrast`,
//!   `SettingChanged` signal.
//! - macOS: `NSColor.controlAccentColor`, `accessibilityDisplayShouldIncreaseContrast`,
//!   `NSSystemColorsDidChangeNotification` and the accessibility display notification.
//! - Windows: `UISettings` accent color and `ColorValuesChanged`, `AccessibilitySettings`
//!   `HighContrast` and `HighContrastChanged`.
//!
//! A missing value means "no accent" (palette default) or normal contrast.

use crate::theme::Rgb;

/// What the OS reports besides light/dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OsExtras {
    /// The OS accent color, if it has one.
    pub accent: Option<Rgb>,
    /// High-contrast mode is on.
    pub high_contrast: bool,
}

/// Converts 0.0–1.0 color components; anything out of range means "not set".
#[must_use]
pub fn rgb_from_unit(r: f64, g: f64, b: f64) -> Option<Rgb> {
    let ok = |c: f64| (0.0..=1.0).contains(&c);
    if !(ok(r) && ok(g) && ok(b)) {
        return None;
    }
    // In range 0..=255 after the check above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let byte = |c: f64| (c * 255.0).round() as u8;
    Some(Rgb(byte(r), byte(g), byte(b)))
}

/// Keeps the OS change subscriptions alive; dropping it stops notifications where the OS
/// allows that.
pub struct Watcher {
    #[allow(dead_code)]
    inner: imp::Inner,
}

impl std::fmt::Debug for Watcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watcher").finish_non_exhaustive()
    }
}

/// Sends the current values, then new values whenever the OS reports a change.
/// Linux needs an executor for the portal connection, so it is given `spawn`.
pub fn watch(
    tx: async_channel::Sender<OsExtras>,
    spawn: impl FnOnce(std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>),
) -> Watcher {
    Watcher {
        inner: imp::watch(tx, spawn),
    }
}

/// Applies one `org.freedesktop.appearance` portal value. Returns whether anything changed.
#[cfg(target_os = "linux")]
pub fn linux_apply(extras: &mut OsExtras, key: &str, value: &zbus::Variant<'_>) -> bool {
    use zbus::Variant;
    let mut inner_value = value;
    // Values may arrive wrapped in one or more variants.
    while let Variant::Variant(inner) = inner_value {
        inner_value = inner;
    }
    let before = *extras;
    match key {
        "accent-color" => {
            extras.accent = match inner_value {
                Variant::Structure(fields) => match fields.fields() {
                    [Variant::F64(r), Variant::F64(g), Variant::F64(b)] => {
                        rgb_from_unit(*r, *g, *b)
                    }
                    _ => None,
                },
                _ => None,
            };
        }
        "contrast" => extras.high_contrast = matches!(inner_value, Variant::U32(1)),
        _ => {}
    }
    *extras != before
}

#[cfg(target_os = "linux")]
mod imp {
    use std::future::{Future, poll_fn};
    use std::pin::Pin;

    use zbus::export::futures_core::Stream;
    use zbus::{Connection, MatchRule, MessageStream, OwnedVariant};

    use super::{OsExtras, linux_apply};

    const DEST: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const IFACE: &str = "org.freedesktop.portal.Settings";
    const NAMESPACE: &str = "org.freedesktop.appearance";

    pub struct Inner;

    pub fn watch(
        tx: async_channel::Sender<OsExtras>,
        spawn: impl FnOnce(Pin<Box<dyn Future<Output = ()> + Send>>),
    ) -> Inner {
        spawn(Box::pin(async move {
            if let Err(e) = run(tx).await {
                tracing::info!(error = %e, "settings portal unavailable; default accent and contrast");
            }
        }));
        Inner
    }

    async fn run(tx: async_channel::Sender<OsExtras>) -> zbus::Result<()> {
        let conn = Connection::session().await?;
        // Subscribe first so no change between the read and the subscription is lost.
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(IFACE)
            .member("SettingChanged")
            .path(PATH)
            .add_arg(NAMESPACE)
            .build()?;
        let mut stream = MessageStream::for_match_rule(rule, &conn, None).await?;
        let mut extras = OsExtras::default();
        for key in ["accent-color", "contrast"] {
            if let Some(v) = read(&conn, key).await {
                linux_apply(&mut extras, key, &v);
            }
        }
        if tx.send(extras).await.is_err() {
            return Ok(());
        }
        while let Some(msg) = poll_fn(|cx| Pin::new(&mut stream).poll_next(cx)).await {
            let Ok(msg) = msg else { continue };
            let body = msg.body();
            let Ok((ns, key, value)) = body.deserialize::<(String, String, OwnedVariant)>() else {
                continue;
            };
            if ns == NAMESPACE
                && linux_apply(&mut extras, &key, &value)
                && tx.send(extras).await.is_err()
            {
                break;
            }
        }
        Ok(())
    }

    async fn read(conn: &Connection, key: &str) -> Option<OwnedVariant> {
        // `ReadOne` (portal version 2+) first; older portals only have `Read`.
        for method in ["ReadOne", "Read"] {
            if let Ok(reply) = conn
                .call_method(Some(DEST), PATH, Some(IFACE), method, &(NAMESPACE, key))
                .await
            {
                return reply.body().deserialize::<OwnedVariant>().ok();
            }
        }
        None
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod imp {
    use std::future::Future;
    use std::pin::Pin;
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{
        NSColor, NSColorSpace, NSSystemColorsDidChangeNotification, NSWorkspace,
        NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
    };
    use objc2_foundation::{
        NSNotification, NSNotificationCenter, NSObjectProtocol, NSOperationQueue,
    };

    use super::{OsExtras, rgb_from_unit};

    pub struct Inner {
        _observers: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    }

    fn read() -> OsExtras {
        let accent = NSColor::controlAccentColor()
            .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
            .and_then(|c| rgb_from_unit(c.redComponent(), c.greenComponent(), c.blueComponent()));
        let high_contrast =
            NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast();
        OsExtras {
            accent,
            high_contrast,
        }
    }

    pub fn watch(
        tx: async_channel::Sender<OsExtras>,
        _spawn: impl FnOnce(Pin<Box<dyn Future<Output = ()> + Send>>),
    ) -> Inner {
        let _ = tx.try_send(read());
        let send = RcBlock::new(move |_: NonNull<NSNotification>| {
            let _ = tx.try_send(read());
        });
        let queue = NSOperationQueue::mainQueue();
        let mut observers = Vec::new();
        // SAFETY: no object filter is passed; the main queue has no extra requirements for a
        // block that only reads AppKit values and sends on a thread-safe channel.
        unsafe {
            observers.push(
                NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                    Some(NSSystemColorsDidChangeNotification),
                    None,
                    Some(&queue),
                    &send,
                ),
            );
            observers.push(
                NSWorkspace::sharedWorkspace()
                    .notificationCenter()
                    .addObserverForName_object_queue_usingBlock(
                        Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                        None,
                        Some(&queue),
                        &send,
                    ),
            );
        }
        Inner {
            _observers: observers,
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::future::Future;
    use std::pin::Pin;

    use windows::Foundation::TypedEventHandler;
    use windows::UI::ViewManagement::{AccessibilitySettings, UIColorType, UISettings};

    use super::OsExtras;
    use crate::theme::Rgb;

    pub struct Inner {
        _ui: Option<UISettings>,
        _a11y: Option<AccessibilitySettings>,
    }

    fn read(ui: Option<&UISettings>, a11y: Option<&AccessibilitySettings>) -> OsExtras {
        let accent = ui
            .and_then(|u| u.GetColorValue(UIColorType::Accent).ok())
            .map(|c| Rgb(c.R, c.G, c.B));
        let high_contrast = a11y.and_then(|a| a.HighContrast().ok()).unwrap_or(false);
        OsExtras {
            accent,
            high_contrast,
        }
    }

    pub fn watch(
        tx: async_channel::Sender<OsExtras>,
        _spawn: impl FnOnce(Pin<Box<dyn Future<Output = ()> + Send>>),
    ) -> Inner {
        let ui = UISettings::new().ok();
        let a11y = AccessibilitySettings::new().ok();
        let _ = tx.try_send(read(ui.as_ref(), a11y.as_ref()));
        // The handlers run on a thread-pool thread; each reads fresh objects there.
        let changed = move || {
            let ui = UISettings::new().ok();
            let a11y = AccessibilitySettings::new().ok();
            let _ = tx.try_send(read(ui.as_ref(), a11y.as_ref()));
        };
        if let Some(ui) = &ui {
            let changed = changed.clone();
            let _ = ui.ColorValuesChanged(&TypedEventHandler::new(move |_, _| {
                changed();
                Ok(())
            }));
        }
        if let Some(a11y) = &a11y {
            let _ = a11y.HighContrastChanged(&TypedEventHandler::new(move |_, _| {
                changed();
                Ok(())
            }));
        }
        Inner {
            _ui: ui,
            _a11y: a11y,
        }
    }
}
