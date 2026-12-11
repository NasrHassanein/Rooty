//! T084: screen-reader throttling — at most one announcement per 500 ms, more than 20 lines
//! per second become "N lines of output", reading resumes after 1 s of quiet, and the
//! setting turns it off (FR-010d).

use std::time::{Duration, Instant};

use rooty_terminal::core::a11y_throttle::{Announcement, Throttle};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn lines(prefix: &str, n: usize) -> Vec<String> {
    (0..n).map(|i| format!("{prefix}{i}")).collect()
}

#[test]
fn announcements_are_combined_and_spaced() {
    let t0 = Instant::now();
    let mut t = Throttle::new(true);
    t.on_lines(["first".to_owned()], t0);
    assert_eq!(t.poll(t0), Some(Announcement::Lines(vec!["first".into()])));
    t.on_lines(["a".to_owned()], t0 + ms(100));
    t.on_lines(["b".to_owned(), "   ".to_owned()], t0 + ms(300));
    assert_eq!(t.poll(t0 + ms(300)), None, "not within 500 ms");
    assert_eq!(
        t.poll(t0 + ms(500)),
        Some(Announcement::Lines(vec!["a".into(), "b".into()])),
        "combined, blanks dropped"
    );
    assert_eq!(t.poll(t0 + ms(2000)), None, "nothing left");
}

#[test]
fn a_flood_becomes_a_count_after_a_quiet_second() {
    let t0 = Instant::now();
    let mut t = Throttle::new(true);
    t.on_lines(lines("x", 20), t0);
    assert!(!t.flooding(), "20 lines is not yet a flood");
    t.on_lines(lines("y", 30), t0 + ms(200));
    assert!(t.flooding());
    assert_eq!(t.poll(t0 + ms(600)), None, "output stops being read");
    t.on_lines(lines("z", 10), t0 + ms(900));
    assert_eq!(t.poll(t0 + ms(1800)), None, "still less than 1 s quiet");
    assert_eq!(t.poll(t0 + ms(1900)), Some(Announcement::Summary(60)));
    assert!(!t.flooding());
    t.on_lines(["prompt$".to_owned()], t0 + ms(3000));
    assert_eq!(
        t.poll(t0 + ms(3000)),
        Some(Announcement::Lines(vec!["prompt$".into()])),
        "normal reading resumed"
    );
}

#[test]
fn steady_slow_output_is_never_a_flood() {
    let t0 = Instant::now();
    let mut t = Throttle::new(true);
    let mut read = 0;
    for i in 0..100u64 {
        let now = t0 + ms(i * 60); // ~16 lines per second
        t.on_lines([format!("l{i}")], now);
        if let Some(Announcement::Lines(l)) = t.poll(now) {
            read += l.len();
        }
    }
    assert!(!t.flooding());
    if let Some(Announcement::Lines(l)) = t.poll(t0 + ms(10_000)) {
        read += l.len();
    }
    assert_eq!(read, 100, "every line is read");
}

#[test]
fn the_setting_turns_reading_off() {
    let t0 = Instant::now();
    let mut t = Throttle::new(false);
    t.on_lines(["a".to_owned()], t0);
    assert_eq!(t.poll(t0 + ms(600)), None);
    let mut t = Throttle::new(true);
    t.on_lines(["a".to_owned()], t0);
    t.set_enabled(false);
    t.set_enabled(true);
    assert_eq!(
        t.poll(t0 + ms(600)),
        None,
        "turning off drops what was waiting"
    );
}
