//! The badge's window on a test X server. How it looks is tested by the
//! preview in src/badge.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod x;

use std::{
    thread,
    time::{Duration, Instant},
};

use murmur_desktop::badge::{Badge, BadgeError, BadgeEvent};
use murmur_proto::{Direction, Moving, Transfer};
use x::{OTHER, Server, State};

fn file(done: u64) -> BadgeEvent {
    BadgeEvent::Moved(Transfer {
        picture: None,
        set: None,
        cancelled: false,
        why: None,
        id: 1,
        direction: Direction::Sending,
        what: Moving::File,
        machine: "laptop".parse().unwrap(),
        name: "secret-name.pdf".into(),
        done,
        total: 100,
        failed: false,
    })
}

fn until(server: &Server, what: &str, done: impl Fn(&State) -> bool) -> Duration {
    let start = Instant::now();
    while !done(&server.state()) {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{what} never happened"
        );
        thread::sleep(Duration::from_millis(5));
    }
    start.elapsed()
}

fn lets_clicks_through(window: &x::Window) -> bool {
    window.input_shape.as_ref().is_some_and(Vec::is_empty)
}

fn compositor(server: &Server) {
    let mut state = server.state();
    let manager = state.atom("_NET_WM_CM_S0");
    state.selections.insert(manager, OTHER);
}

fn fullscreen(server: &Server, on: bool) {
    let mut state = server.state();
    // The first window closed after it was listed.
    state.set32(x::ROOT, "_NET_CLIENT_LIST", "WINDOW", &[77, OTHER]);
    let value = if on {
        state.atom("_NET_WM_STATE_FULLSCREEN")
    } else {
        0
    };
    state.set32(OTHER, "_NET_WM_STATE", "ATOM", &[value]);
    state.windows.get_mut(&OTHER).unwrap().mapped = true;
}

#[test]
fn appears_follows_the_pointer_and_disappears() {
    let server = Server::start();
    compositor(&server);
    let badge = Badge::new(Some(&server.display)).unwrap();
    badge.show(file(10)).unwrap();
    until(&server, "showing", |state| {
        state.badge().is_some_and(|w| w.mapped)
    });
    {
        let mut state = server.state();
        let window = state.badge().unwrap().clone();
        assert_eq!((window.x, window.y, window.depth), (116, 120, 32));
        assert!(lets_clicks_through(&window));
        assert!(window.bounding_shape.is_none());
        assert!(!window.image.is_empty());
        let asks_for_focus =
            |name: &String| name.contains("SetInputFocus") || name.contains("Grab");
        assert!(!state.log.iter().any(asks_for_focus));
        let bytes: Vec<u8> = window
            .properties
            .values()
            .flat_map(|p| p.2.clone())
            .collect();
        assert!(!String::from_utf8_lossy(&bytes).contains("secret"));
        state.pointer = (1900, 1070);
    }
    until(&server, "moving", |state| {
        state
            .badge()
            .is_some_and(|w| w.x + w.width as i32 <= 1900 && w.y + 28 <= 1070)
    });

    let before = server.state().badge().unwrap().image.clone();
    badge.show(file(60)).unwrap();
    until(&server, "progress", |state| {
        state.badge().is_some_and(|w| w.image != before)
    });
    badge.show(file(100)).unwrap();
    let time = until(&server, "disappearing", |state| state.badge().is_none());
    assert!((900..1600).contains(&time.as_millis()), "it took {time:?}");

    // Then nothing is left: no connection, and so no polling.
    until(&server, "disconnecting", |state| state.clients.is_empty());
    let requests = server.state().log.len();
    thread::sleep(Duration::from_millis(300));
    assert_eq!(server.state().log.len(), requests);
    // It comes back when needed.
    badge.show(file(100)).unwrap();
    assert!(server.state().badge().is_some());
}

#[test]
fn is_cut_to_shape_without_a_compositor() {
    let server = Server::start();
    let badge = Badge::new(Some(&server.display)).unwrap();
    badge.show(file(10)).unwrap();
    until(&server, "showing", |state| {
        state.badge().is_some_and(|w| w.mapped)
    });
    let window = server.state().badge().unwrap().clone();
    assert_eq!((window.depth, window.height), (24, 28));
    let shape = window.bounding_shape.clone().unwrap();
    assert_eq!(shape.len(), 28);
    assert!(shape[0].x > 5 && u32::from(shape[14].width) == window.width);
    assert!(lets_clicks_through(&window));
}

#[test]
fn stays_away_from_fullscreen_windows() {
    let server = Server::start();
    let badge = Badge::new(Some(&server.display)).unwrap();
    fullscreen(&server, true);
    assert_eq!(badge.check(), Err(BadgeError::Fullscreen));
    assert_eq!(badge.show(file(10)), Err(BadgeError::Fullscreen));
    assert!(server.state().badge().is_none());

    // On a workspace that is not visible it does not matter.
    server.state().windows.get_mut(&OTHER).unwrap().mapped = false;
    assert_eq!(badge.check(), Ok(()));
    fullscreen(&server, false);
    thread::sleep(Duration::from_millis(550));
    badge.show(file(10)).unwrap();
    until(&server, "showing", |state| state.badge().is_some());
    fullscreen(&server, true);
    until(&server, "hiding", |state| state.badge().is_none());
}

#[test]
fn uses_the_pointers_monitor_and_the_text_scale() {
    let server = Server::start();
    {
        let mut state = server.state();
        state.monitors = vec![(0, 0, 1920, 1080), (1920, 0, 2560, 1440)];
        state.pointer = (1925, 1435);
        let text = b"Xcursor.size:\t48\nXft.dpi:\t192\n".to_vec();
        let root = state.windows.get_mut(&x::ROOT).unwrap();
        root.properties.insert(23, (31, 8, text));
    }
    let badge = Badge::new(Some(&server.display)).unwrap();
    badge.show(file(10)).unwrap();
    until(&server, "showing", |state| {
        state.badge().is_some_and(|w| w.mapped)
    });
    let window = server.state().badge().unwrap().clone();
    assert_eq!(window.height, 56);
    assert!(
        window.x >= 1920 && window.y + 56 <= 1435,
        "{},{}",
        window.x,
        window.y
    );
}

#[test]
fn a_missing_display_is_reported_quickly() {
    let badge = Badge::new(Some("127.0.0.1:59")).unwrap();
    let start = Instant::now();
    assert!(matches!(
        badge.show(file(1)),
        Err(BadgeError::Unavailable(_))
    ));
    assert!(start.elapsed() < Duration::from_secs(1));
}
