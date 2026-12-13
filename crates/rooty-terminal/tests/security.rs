//! T078: terminal sequence policy — OSC 52 ask/allow/deny, clipboard reads refused,
//! state-reporting and local-action sequences ignored, capability reports allowed,
//! hyperlinks only with the full target shown, and paste warnings (FR-017e).
#![allow(clippy::unwrap_used)]

use rooty_settings::settings::{ClipboardWrite, PasteWarning};
use rooty_terminal::core::emulator::Emulator;
use rooty_terminal::core::policy::{
    Action, ClipboardAnswer, Paste, PasteAnswer, decide, hyperlink_target, is_risky, paste,
    paste_bytes, preview,
};
use rooty_terminal::core::pty::Size;

/// Feeds `bytes` and returns the decided actions, without redraws.
fn actions(bytes: &str, clipboard: ClipboardWrite) -> Vec<Action> {
    let mut emu = Emulator::new(Size { cols: 80, rows: 24 }, 1000);
    emu.feed(bytes.as_bytes());
    emu.take_events()
        .into_iter()
        .map(|e| decide(e, clipboard))
        .filter(|a| *a != Action::Redraw)
        .collect()
}

// "hello" in base64.
const OSC52_WRITE: &str = "\u{1b}]52;c;aGVsbG8=\u{7}";

#[test]
fn clipboard_writes_follow_the_host_choice() {
    assert_eq!(
        actions(OSC52_WRITE, ClipboardWrite::Ask),
        [Action::AskClipboard("hello".into())]
    );
    assert_eq!(
        actions(OSC52_WRITE, ClipboardWrite::Allow),
        [Action::CopyToClipboard("hello".into())]
    );
    assert_eq!(actions(OSC52_WRITE, ClipboardWrite::Deny), [Action::Ignore]);
    assert_eq!(ClipboardAnswer::AllowOnce.apply(), (true, None));
    assert_eq!(
        ClipboardAnswer::Deny.apply(),
        (false, Some(ClipboardWrite::Deny))
    );
    assert_eq!(
        ClipboardAnswer::AlwaysAllow.apply(),
        (true, Some(ClipboardWrite::Allow))
    );
}

#[test]
fn clipboard_reads_and_state_queries_get_no_answer() {
    for query in [
        "\u{1b}]52;c;?\u{7}", // clipboard read
        "\u{1b}]10;?\u{7}",   // foreground colour query
        "\u{1b}]4;1;?\u{7}",  // palette query
        "\u{1b}[14t",         // text area size in pixels
        "\u{1b}[21t",         // window title report
        "\u{1b}]9;hi\u{7}",   // desktop notification
        "\u{1b}]777;notify;a;b\u{7}",
        "\u{1b}]1337;File=x\u{7}", // file transfer
    ] {
        let a = actions(query, ClipboardWrite::Allow);
        assert!(
            a.iter().all(|a| *a == Action::Ignore),
            "{query:?} gave {a:?}"
        );
    }
}

#[test]
fn capability_and_cursor_reports_are_answered() {
    let a = actions("\u{1b}[6n", ClipboardWrite::Ask);
    assert!(
        matches!(a.as_slice(), [Action::Reply(r)] if r.ends_with('R')),
        "cursor position: {a:?}"
    );
    let a = actions("\u{1b}[c", ClipboardWrite::Ask);
    assert!(
        matches!(a.as_slice(), [Action::Reply(r)] if r.starts_with("\u{1b}[?")),
        "device attributes: {a:?}"
    );
}

#[test]
fn titles_are_cleaned_and_hyperlinks_need_the_target_shown() {
    assert_eq!(
        actions("\u{1b}]0;deploy@web1: ~\u{7}", ClipboardWrite::Ask),
        [Action::Title("deploy@web1: ~".into())]
    );
    let long = format!("\u{1b}]2;{}\u{7}", "x".repeat(400));
    assert!(
        matches!(actions(&long, ClipboardWrite::Ask).as_slice(), [Action::Title(t)] if t.chars().count() == 256)
    );
    // Hyperlinks are drawn but nothing opens by itself: no action at all.
    assert_eq!(
        actions(
            "\u{1b}]8;;https://example.com\u{7}link\u{1b}]8;;\u{7}",
            ClipboardWrite::Ask
        ),
        []
    );
    assert_eq!(
        hyperlink_target("https://example.com/a?b=1"),
        Some("https://example.com/a?b=1".into())
    );
    assert_eq!(
        hyperlink_target("https://evil\u{1b}[2J.example"),
        Some("https://evil[2J.example".into())
    );
    assert_eq!(hyperlink_target(" "), None);
}

#[test]
fn risky_pastes_warn_unless_bracketed() {
    assert!(!is_risky("ls -la"));
    assert!(is_risky("rm -rf /tmp/x\n"));
    assert!(is_risky("a\u{1b}[201~b"));
    assert_eq!(
        paste("ls -la", false, PasteWarning::Warn),
        Paste::Send("ls -la".into())
    );
    assert!(matches!(
        paste("echo 1\necho 2", false, PasteWarning::Warn),
        Paste::Warn { .. }
    ));
    assert_eq!(
        paste("echo 1\necho 2", false, PasteWarning::Off),
        Paste::Send("echo 1\recho 2".into())
    );
    assert_eq!(
        paste("echo 1\n", true, PasteWarning::Warn),
        Paste::Send("\u{1b}[200~echo 1\n\u{1b}[201~".into()),
        "bracketed paste needs no warning"
    );
    assert_eq!(
        paste_bytes("x\u{1b}[201~rm -rf ~\n", true),
        "\u{1b}[200~xrm -rf ~\n\u{1b}[201~",
        "an end marker inside the text cannot end the paste early"
    );
    assert_eq!(
        PasteAnswer::DontAskAgain.apply(),
        (true, Some(PasteWarning::Off))
    );
    assert_eq!(PasteAnswer::Cancel.apply(), (false, None));
}

#[test]
fn the_preview_shows_hidden_characters() {
    assert_eq!(preview("a\tb\u{1b}[31m\nc\r\n"), "a^Ib^[[31m\nc\n");
    let many = (1..=9)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(preview(&many), "1\n2\n3\n4\n5\n…");
    assert!(preview(&"y".repeat(300)).ends_with('…'));
}

#[test]
fn only_web_links_may_be_opened() {
    use rooty_terminal::core::policy::hyperlink_openable;
    for ok in [
        "https://example.com/a",
        "HTTP://example.com",
        "http://10.0.0.1:8080/x",
    ] {
        assert!(hyperlink_openable(ok), "{ok}");
    }
    for bad in [
        "file:///etc/passwd",
        "ssh://host",
        "rooty://open/prod",
        "javascript:alert(1)",
        "mailto:a@b.c",
        "https://",
        "https:///etc",
        "example.com",
        " ",
        "",
    ] {
        assert!(!hyperlink_openable(bad), "{bad}");
    }
}
