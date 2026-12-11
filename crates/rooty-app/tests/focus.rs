//! T026: focus cycling and `hosts::Focus` (FR-010a).

use rooty_app::focus::{Area, Available, cycle, focus_hosts};

const ALL: Available = Available {
    notices: true,
    tabs: true,
};
const NO_NOTICES: Available = Available {
    notices: false,
    tabs: true,
};
const NOTHING_OPEN: Available = Available {
    notices: false,
    tabs: false,
};

#[test]
fn full_cycle_in_order_and_wraps() {
    let mut at = cycle(None, ALL);
    let mut seen = vec![at];
    for _ in 0..4 {
        at = cycle(Some(at), ALL);
        seen.push(at);
    }
    assert_eq!(
        seen,
        [
            Area::Notices,
            Area::Overview,
            Area::TabBar,
            Area::Terminal,
            Area::Notices
        ]
    );
}

#[test]
fn empty_notice_area_is_skipped() {
    assert_eq!(cycle(None, NO_NOTICES), Area::Overview);
    assert_eq!(cycle(Some(Area::Terminal), NO_NOTICES), Area::Overview);
}

#[test]
fn without_tabs_focus_stays_on_reachable_areas() {
    assert_eq!(cycle(Some(Area::Overview), NOTHING_OPEN), Area::Overview);
    let with_notice = Available {
        notices: true,
        tabs: false,
    };
    assert_eq!(cycle(Some(Area::Overview), with_notice), Area::Notices);
    assert_eq!(cycle(Some(Area::Notices), with_notice), Area::Overview);
}

#[test]
fn leaves_a_terminal_and_an_area_that_disappeared() {
    // Inside a terminal, the cycle moves on: focus is never trapped.
    assert_eq!(cycle(Some(Area::Terminal), ALL), Area::Notices);
    // The last notice was dismissed while focused: continue after it.
    assert_eq!(cycle(Some(Area::Notices), NO_NOTICES), Area::Overview);
    // The last tab closed while the terminal had focus.
    assert_eq!(cycle(Some(Area::Terminal), NOTHING_OPEN), Area::Overview);
}

#[test]
fn hosts_focus_goes_to_the_overview_from_anywhere() {
    assert_eq!(focus_hosts(), Area::Overview);
}
