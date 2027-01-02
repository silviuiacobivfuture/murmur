//! murmur's own boxes and the card with the files, on a test X server. How they look is
//! tested by the preview in src/overlay.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod x;

use std::{
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::{Receiver, channel},
    },
    thread,
    time::{Duration, Instant},
};

use murmur_desktop::{
    notify::{CursorMode, Notifier, Options},
    overlay::CardOptions,
};
use murmur_proto::{
    Activity, BoxStyle, Direction, Moving, OnMonitor, ScreenPlace, ScreenSettings, Spot, Transfer,
    TransferAsk,
};
use x::{OTHER, Server, State, Window};

const SANS: &[u8] = include_bytes!("../../murmur-window/assets/AdwaitaSans-Regular.ttf");

struct Setup {
    server: Server,
    notifier: Notifier,
    opened: Arc<AtomicUsize>,
    asked: Receiver<(String, TransferAsk)>,
    _folder: tempfile::TempDir,
}

fn settings(spot: Spot) -> ScreenSettings {
    let place = ScreenPlace {
        spot,
        monitor: OnMonitor::Pointer,
        edge: 20,
    };
    ScreenSettings {
        style: BoxStyle::Murmur,
        progress: true,
        paste: true,
        streams: true,
        boxes: place,
        files: place,
    }
}

fn setup(spot: Spot) -> Setup {
    let server = Server::start();
    let folder = tempfile::tempdir().unwrap();
    let opened = Arc::new(AtomicUsize::new(0));
    let (count, (ask, asked)) = (opened.clone(), channel());
    let options = Options {
        display: Some(server.display.clone()),
        cursor: CursorMode::Off,
        folder: folder.path().into(),
        window: Some(Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        })),
        cards: Some(CardOptions {
            font: SANS,
            settings: settings(spot),
            program: || Ok(Command::new("false")),
            files: Arc::new(move |room, what| {
                let _ = ask.send((room, what));
            }),
        }),
    };
    Setup {
        server,
        notifier: Notifier::new(options, |_| {}),
        opened,
        asked,
        _folder: folder,
    }
}

fn until<T>(server: &Server, what: &str, look: impl Fn(&State) -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = look(&server.state()) {
            return found;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{what} never happened"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

fn card(state: &State) -> Option<(u32, Window)> {
    let id = *state.cards().first()?;
    let window = state.windows[&id].clone();
    (window.mapped && !window.image.is_empty()).then_some((id, window))
}

fn file(done: u64) -> Activity {
    Activity::Moved(Transfer {
        id: 4,
        direction: Direction::Receiving,
        what: Moving::File,
        machine: "laptop".parse().unwrap(),
        name: "report.pdf".into(),
        done,
        total: 100,
        failed: false,
        picture: None,
        cancelled: false,
        why: None,
        set: None,
    })
}

#[test]
fn a_box_is_where_the_human_wants_it_and_a_press_opens_murmur() {
    let mut setup = setup(Spot::BottomRight);
    assert!(
        setup
            .notifier
            .show_for("api answered you", "All done.", false)
    );
    let (id, window) = until(&setup.server, "a card", card);
    assert_eq!(window.x + window.width as i32, 1920 - 20);
    assert_eq!(window.y + window.height as i32, 1080 - 20);
    // No window manager, so no keyboard.
    assert!(window.override_redirect);
    // Presses beside the card reach what is below.
    assert!(!window.input_shape.unwrap().is_empty());

    // Not in the first moment.
    setup.server.state().press(id, 40, 20);
    thread::sleep(Duration::from_millis(700));
    assert_eq!(setup.opened.load(Ordering::SeqCst), 0);
    setup.server.state().press(id, 40, 20);
    until(&setup.server, "going away", |state| {
        state.cards().is_empty().then_some(())
    });
    assert_eq!(setup.opened.load(Ordering::SeqCst), 1);
}

#[test]
fn the_screen_with_the_pointer_has_it() {
    let mut setup = setup(Spot::TopLeft);
    {
        let mut state = setup.server.state();
        state.monitors = vec![(0, 0, 1920, 1080), (1920, 200, 1280, 720)];
        state.pointer = (2500, 400);
    }
    assert!(setup.notifier.show_for("murmur", "Copied.", false));
    let (_, window) = until(&setup.server, "a card", card);
    assert_eq!((window.x, window.y), (1940, 220));
}

#[test]
fn nothing_lies_on_a_locked_screen_or_on_a_film() {
    let mut setup = setup(Spot::Top);
    {
        let mut state = setup.server.state();
        let lock = state.windows.get_mut(&OTHER).unwrap();
        (lock.width, lock.height) = (1920, 1080);
        (lock.override_redirect, lock.mapped) = (true, true);
    }
    assert!(
        !setup
            .notifier
            .show_for("api answered you", "All done.", false)
    );
    assert!(setup.server.state().cards().is_empty());
}

#[test]
fn files_have_a_card_until_the_daemon_ends() {
    let mut setup = setup(Spot::Bottom);
    setup.notifier.in_room("home");
    setup.notifier.notify(&file(10)).unwrap();
    thread::sleep(Duration::from_millis(300));
    assert!(setup.server.state().cards().is_empty());
    until(&setup.server, "showing", card);
    setup.notifier.lost();
    until(&setup.server, "going away", |state| {
        state.cards().is_empty().then_some(())
    });
    assert!(setup.asked.try_recv().is_err());
}

#[test]
fn nothing_stays_when_murmur_ends() {
    let mut setup = setup(Spot::Bottom);
    assert!(setup.notifier.show_for("murmur", "Copied.", false));
    assert_eq!(setup.server.state().cards().len(), 1);
    drop(setup.notifier);
    until(&setup.server, "going away", |state| {
        state.cards().is_empty().then_some(())
    });
}

#[test]
fn without_a_display_the_program_tells_it_in_another_way() {
    let folder = tempfile::tempdir().unwrap();
    let options = Options {
        display: Some("127.0.0.1:59".into()),
        cursor: CursorMode::Off,
        folder: folder.path().into(),
        window: None,
        cards: Some(CardOptions {
            font: SANS,
            settings: settings(Spot::Top),
            program: || Ok(Command::new("false")),
            files: Arc::new(|_, _| {}),
        }),
    };
    let mut notifier = Notifier::new(options, |_| {});
    assert!(!notifier.show_for("murmur", "Copied.", false));
    assert!(notifier.sample().is_err());
}
