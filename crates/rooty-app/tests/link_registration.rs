//! T056: `AppImage` `rooty://` registration — opt-in only, desktop file points at the
//! `AppImage`, previous default restored on unregister (FR-033a, research R26).
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};

use rooty_app::link_registration::{
    DESKTOP_FILE, Locations, MimeDefaults, SCHEME_MIME, desktop_entry, exec_quote, is_registered,
    register, unregister,
};

#[derive(Default)]
struct FakeMime(RefCell<Option<String>>);

impl MimeDefaults for FakeMime {
    fn query(&self, mime: &str) -> Option<String> {
        assert_eq!(mime, SCHEME_MIME);
        self.0.borrow().clone()
    }
    fn set(&self, mime: &str, desktop: &str) -> io::Result<()> {
        assert_eq!(mime, SCHEME_MIME);
        *self.0.borrow_mut() = Some(desktop.to_owned());
        Ok(())
    }
}

fn locations(dir: &Path, appimage: Option<&str>) -> Locations {
    Locations {
        appimage: appimage.map(PathBuf::from),
        data_home: dir.join("share"),
        state: dir.join("state"),
    }
}

#[test]
fn register_then_unregister_restores_the_previous_handler() {
    let dir = tempfile::tempdir().unwrap();
    let loc = locations(dir.path(), Some("/home/u/Apps/Rooty.AppImage"));
    let mime = FakeMime(RefCell::new(Some("other-client.desktop".into())));
    assert!(
        !is_registered(&loc, &mime),
        "nothing until the user opts in"
    );

    register(&loc, &mime).unwrap();
    assert!(is_registered(&loc, &mime));
    let entry = std::fs::read_to_string(loc.desktop_file()).unwrap();
    assert!(entry.contains("Exec=\"/home/u/Apps/Rooty.AppImage\" %u"));
    assert!(entry.contains("MimeType=x-scheme-handler/rooty;"));
    assert_eq!(mime.query(SCHEME_MIME).as_deref(), Some(DESKTOP_FILE));

    unregister(&loc, &mime).unwrap();
    assert!(!loc.desktop_file().exists());
    assert_eq!(
        mime.query(SCHEME_MIME).as_deref(),
        Some("other-client.desktop")
    );
    assert!(!is_registered(&loc, &mime));
}

#[test]
fn registering_twice_keeps_the_original_previous_handler() {
    let dir = tempfile::tempdir().unwrap();
    let loc = locations(dir.path(), Some("/a/Rooty.AppImage"));
    let mime = FakeMime(RefCell::new(Some("other.desktop".into())));
    register(&loc, &mime).unwrap();
    register(&loc, &mime).unwrap();
    unregister(&loc, &mime).unwrap();
    assert_eq!(mime.query(SCHEME_MIME).as_deref(), Some("other.desktop"));
}

#[test]
fn unregister_leaves_a_handler_chosen_since_alone() {
    let dir = tempfile::tempdir().unwrap();
    let loc = locations(dir.path(), Some("/a/Rooty.AppImage"));
    let mime = FakeMime(RefCell::new(Some("old.desktop".into())));
    register(&loc, &mime).unwrap();
    mime.set(SCHEME_MIME, "newer.desktop").unwrap();
    unregister(&loc, &mime).unwrap();
    assert_eq!(mime.query(SCHEME_MIME).as_deref(), Some("newer.desktop"));
}

#[test]
fn outside_an_appimage_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let loc = locations(dir.path(), None);
    let mime = FakeMime::default();
    register(&loc, &mime).unwrap();
    assert!(!loc.desktop_file().exists());
    assert_eq!(mime.query(SCHEME_MIME), None);
    unregister(&loc, &mime).unwrap();
    assert!(!is_registered(&loc, &mime));
}

#[test]
fn exec_paths_are_quoted() {
    assert_eq!(
        exec_quote(Path::new("/a b/$x\"`\\.AppImage")),
        r#""/a b/\$x\"\`\\.AppImage""#
    );
    assert!(desktop_entry(Path::new("/x")).starts_with("[Desktop Entry]\n"));
}
