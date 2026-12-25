//! Copying and pasting through a test X server, with murmur on both sides and
//! with `xclip` on the other if it is installed.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod x;

use std::{
    io::Write,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use murmur_desktop::{
    DesktopError,
    clipboard::{Clip, Clipboard, Content, hold, read},
};
use x::Server;

fn plain(content: Content) -> Clip {
    Clip {
        content,
        sensitive: false,
    }
}

fn text(text: &str) -> Clip {
    plain(Content::Text(text.into()))
}

fn png(size: usize) -> Vec<u8> {
    let noise = (0..size).map(|n| (n * n / 7) as u8);
    b"\x89PNG\r\n\x1a\n".iter().copied().chain(noise).collect()
}

fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{what} never happened"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn everything_can_be_copied_and_read_back() {
    let server = Server::start();
    let display = Some(&*server.display);
    let mut clipboard = Clipboard::new(display).unwrap();
    let clips = [
        text("žluťoučký\nkůň 🐎"),
        text(&"long ".repeat(400_000)),
        plain(Content::Image(png(100))),
        // More than the server takes in one request, so it is sent in parts.
        plain(Content::Image(png(20_000_000))),
        plain(Content::Files(vec![
            "/tmp/a b.txt".into(),
            "/tmp/ž%20.png".into(),
        ])),
        Clip {
            content: Content::Text("hunter2".into()),
            sensitive: true,
        },
    ];
    for clip in clips {
        clipboard.write(clip.clone()).unwrap();
        // Twice, since reading must not use it up.
        for _ in 0..2 {
            assert!(read(display).unwrap() == clip, "{clip:?} changed");
        }
    }
}

#[test]
fn several_programs_can_read_large_contents_at_once() {
    let server = Server::start();
    let clip = plain(Content::Image(png(3_000_000)));
    let mut clipboard = Clipboard::new(Some(&server.display)).unwrap();
    clipboard.write(clip.clone()).unwrap();
    thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| assert!(read(Some(&server.display)).unwrap() == clip));
        }
    });
}

#[test]
fn the_helper_ends_when_something_else_is_copied() {
    let server = Server::start();
    let display = server.display.clone();
    let helper = thread::spawn(move || hold(Some(&display), text("first")));
    until("copying", || read(Some(&server.display)).is_ok());
    thread::sleep(Duration::from_millis(50));
    assert!(!helper.is_finished());

    let mut clipboard = Clipboard::new(Some(&server.display)).unwrap();
    clipboard.write(text("second")).unwrap();
    until("the end of the helper", || helper.is_finished());
    helper.join().unwrap().unwrap();
    assert_eq!(read(Some(&server.display)).unwrap(), text("second"));
}

#[test]
fn an_empty_clipboard_is_reported() {
    let server = Server::start();
    let empty = || read(Some(&server.display)) == Err(DesktopError::ClipboardEmpty);
    assert!(empty());
    let mut clipboard = Clipboard::new(Some(&server.display)).unwrap();
    clipboard.write(text("gone soon")).unwrap();
    drop(clipboard);
    until("clearing", empty);
}

#[test]
fn a_frozen_owner_does_not_hang_the_reader() {
    let server = Server::start();
    let clipboard = {
        let mut state = server.state();
        // Owned by a window that never answers.
        let clipboard = state.atom("CLIPBOARD");
        state.selections.insert(clipboard, x::OTHER);
        clipboard
    };
    let start = Instant::now();
    assert_eq!(
        read(Some(&server.display)),
        Err(DesktopError::ClipboardTimeout)
    );
    assert!(start.elapsed() < Duration::from_secs(4), "{clipboard}");
}

#[test]
fn a_missing_display_is_reported() {
    let error = read(Some("127.0.0.1:59")).unwrap_err();
    assert!(matches!(error, DesktopError::NoDisplay(_)), "{error:?}");
}

#[test]
fn relative_files_are_refused() {
    let server = Server::start();
    let mut clipboard = Clipboard::new(Some(&server.display)).unwrap();
    for files in [vec![], vec!["a.txt".into()]] {
        assert!(clipboard.write(plain(Content::Files(files))).is_err());
    }
}

/// `None` if xclip is not installed. Only ever uses the test server.
fn xclip(server: &Server, arguments: &[&str], input: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut child = Command::new("xclip")
        .args(["-selection", "clipboard", "-display", &server.display])
        .args(arguments)
        .env("DISPLAY", &server.display)
        .stdin(Stdio::piped())
        // While it owns the clipboard, xclip keeps its output open.
        .stdout(if input.is_some() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    child
        .stdin
        .take()?
        .write_all(input.unwrap_or_default())
        .ok()?;
    Some(child.wait_with_output().ok()?.stdout)
}

/// `xclip -i` returns a moment before its copy is on the clipboard.
fn becomes(display: Option<&str>, expected: &Result<Clip, DesktopError>) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while read(display) != *expected {
        if Instant::now() > end {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
    true
}

#[test]
fn works_with_xclip() {
    let server = Server::start();
    let display = Some(&*server.display);
    let mut clipboard = Clipboard::new(display).unwrap();
    let image = png(3_000_000);
    clipboard
        .write(plain(Content::Image(image.clone())))
        .unwrap();
    let Some(pasted) = xclip(&server, &["-o", "-t", "image/png"], None) else {
        eprintln!("xclip is not installed, so this was not tested");
        return;
    };
    assert!(pasted == image, "xclip read {} bytes", pasted.len());

    clipboard
        .write(plain(Content::Files(vec!["/tmp/a b".into()])))
        .unwrap();
    let list = xclip(&server, &["-o", "-t", "text/uri-list"], None).unwrap();
    assert_eq!(list, b"file:///tmp/a%20b\r\n");

    xclip(&server, &["-i"], Some("from xclip ž".as_bytes())).unwrap();
    clipboard.wait();
    assert!(becomes(display, &Ok(text("from xclip ž"))));
    xclip(&server, &["-i", "-t", "image/png"], Some(&image)).unwrap();
    assert!(becomes(display, &Ok(plain(Content::Image(image)))));
    xclip(&server, &["-i", "-t", "application/pdf"], Some(b"%PDF")).unwrap();
    let unsupported = DesktopError::ClipboardUnsupported(vec!["application/pdf".into()]);
    assert!(becomes(display, &Err(unsupported)));
    // Takes over, so that the last xclip ends as well.
    clipboard.write(text("done")).unwrap();
}
