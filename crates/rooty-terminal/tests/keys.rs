//! Key encoding: characters, control keys, cursor keys in normal and application mode,
//! modified keys, function keys, Alt as Meta, and app shortcuts left alone.

use rooty_terminal::core::keys::{KeyMode, Mods, encode};

const NORMAL: KeyMode = KeyMode {
    app_cursor: false,
    alt_is_meta: true,
};

fn ctrl() -> Mods {
    Mods {
        ctrl: true,
        ..Mods::default()
    }
}

fn e(key: &str, typed: Option<&str>, mods: Mods) -> Option<Vec<u8>> {
    encode(key, typed, mods, NORMAL)
}

#[test]
fn typed_characters_and_control_keys() {
    assert_eq!(e("a", Some("a"), Mods::default()), Some(b"a".to_vec()));
    assert_eq!(
        e(
            "a",
            Some("A"),
            Mods {
                shift: true,
                ..Mods::default()
            }
        ),
        Some(b"A".to_vec())
    );
    assert_eq!(
        e("e", Some("é"), Mods::default()),
        Some("é".as_bytes().to_vec()),
        "layouts and dead keys"
    );
    assert_eq!(e("space", Some(" "), Mods::default()), Some(b" ".to_vec()));
    assert_eq!(e("enter", None, Mods::default()), Some(b"\r".to_vec()));
    assert_eq!(e("backspace", None, Mods::default()), Some(vec![0x7f]));
    assert_eq!(e("tab", None, Mods::default()), Some(b"\t".to_vec()));
    assert_eq!(
        e(
            "tab",
            None,
            Mods {
                shift: true,
                ..Mods::default()
            }
        ),
        Some(b"\x1b[Z".to_vec())
    );
    assert_eq!(e("escape", None, Mods::default()), Some(vec![0x1b]));
}

#[test]
fn ctrl_combinations_go_to_the_terminal() {
    assert_eq!(
        e("c", Some("c"), ctrl()),
        Some(vec![3]),
        "Ctrl+C interrupts"
    );
    assert_eq!(
        e("r", Some("r"), ctrl()),
        Some(vec![0x12]),
        "Ctrl+R history search"
    );
    assert_eq!(e("w", None, ctrl()), Some(vec![0x17]));
    assert_eq!(e("[", None, ctrl()), Some(vec![0x1b]));
    assert_eq!(e("space", None, ctrl()), Some(vec![0]));
    assert_eq!(e("backspace", None, ctrl()), Some(vec![0x08]));
    assert_eq!(
        e(
            "c",
            Some("c"),
            Mods {
                platform: true,
                ..Mods::default()
            }
        ),
        None,
        "Cmd+C is the app's"
    );
}

#[test]
fn cursor_and_function_keys() {
    assert_eq!(e("up", None, Mods::default()), Some(b"\x1b[A".to_vec()));
    let app = KeyMode {
        app_cursor: true,
        ..NORMAL
    };
    assert_eq!(
        encode("up", None, Mods::default(), app),
        Some(b"\x1bOA".to_vec()),
        "application mode (vim, less)"
    );
    assert_eq!(
        e("right", None, ctrl()),
        Some(b"\x1b[1;5C".to_vec()),
        "Ctrl+Right moves a word"
    );
    assert_eq!(
        e(
            "left",
            None,
            Mods {
                alt: true,
                ..Mods::default()
            }
        ),
        Some(b"\x1b[1;3D".to_vec())
    );
    assert_eq!(e("home", None, Mods::default()), Some(b"\x1b[H".to_vec()));
    assert_eq!(
        e("delete", None, Mods::default()),
        Some(b"\x1b[3~".to_vec())
    );
    assert_eq!(
        e(
            "pageup",
            None,
            Mods {
                shift: true,
                ..Mods::default()
            }
        ),
        Some(b"\x1b[5;2~".to_vec())
    );
    assert_eq!(e("f1", None, Mods::default()), Some(b"\x1bOP".to_vec()));
    assert_eq!(e("f5", None, Mods::default()), Some(b"\x1b[15~".to_vec()));
    assert_eq!(e("f12", None, ctrl()), Some(b"\x1b[24;5~".to_vec()));
}

#[test]
fn alt_is_meta_unless_option_types_characters() {
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    assert_eq!(
        e("b", Some("b"), alt),
        Some(b"\x1bb".to_vec()),
        "Alt+B moves back a word"
    );
    assert_eq!(e("enter", None, alt), Some(b"\x1b\r".to_vec()));
    assert_eq!(
        e(
            "c",
            None,
            Mods {
                alt: true,
                ctrl: true,
                ..Mods::default()
            }
        ),
        Some(vec![0x1b, 3])
    );
    let mac = KeyMode {
        alt_is_meta: false,
        ..NORMAL
    };
    assert_eq!(
        encode("2", Some("€"), alt, mac),
        Some("€".as_bytes().to_vec()),
        "Option+2 on a mac layout"
    );
}
