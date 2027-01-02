//! Something on the clipboard for a moment, on a real X server with xclip as the other program:
//! after it, everything is as it was.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    io::Write,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use murmur_desktop::{
    DesktopError,
    clipboard::{Clip, Clipboard, Content, Passing, Source, latest, read, stamp},
};

/// Stopped even if a check fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn screen(number: u32) -> Option<(Running, String)> {
    let number = number + std::process::id() % 400;
    let display = format!(":{number}");
    let server = Command::new("Xvfb")
        .args([&display, "-nolisten", "tcp", "-noreset"])
        .stderr(Stdio::null())
        .spawn();
    let (Ok(server), Ok(_)) = (server, Command::new("xclip").arg("-version").output()) else {
        eprintln!("Xvfb or xclip is missing, so this was not tested");
        return None;
    };
    let server = Running(server);
    let socket = format!("/tmp/.X11-unix/X{number}");
    until(|| Path::new(&socket).exists());
    Some((server, display))
}

fn until(mut done: impl FnMut() -> bool) {
    let begun = Instant::now();
    while !done() {
        assert!(
            begun.elapsed() < Duration::from_secs(20),
            "it never happened"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// Another program copies or marks this.
fn take(display: &str, selection: &str, format: &str, bytes: &[u8]) {
    let mut xclip = Command::new("xclip")
        .args(["-display", display, "-selection", selection])
        .args(["-i", "-t", format])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    xclip.stdin.take().unwrap().write_all(bytes).unwrap();
    assert!(xclip.wait().unwrap().success());
    until(|| given(display, selection, format) == bytes);
}

/// Another program pastes it.
fn given(display: &str, selection: &str, format: &str) -> Vec<u8> {
    let output = Command::new("xclip")
        .args(["-display", display, "-selection", selection])
        .args(["-o", "-t", format])
        .output();
    output.unwrap().stdout
}

fn text(text: &str) -> Clip {
    Clip {
        content: Content::Text(text.into()),
        sensitive: false,
    }
}

#[test]
fn every_format_comes_back_with_its_bytes() {
    let Some((_server, display)) = screen(4100) else {
        return;
    };
    let large: Vec<u8> = (0..3_000_000_u32).map(|n| (n * 7 / 5) as u8).collect();
    for (format, bytes) in [
        ("text/html", b"<b>a \xc5\xbe</b>\0".as_slice()),
        ("image/png", &large),
        ("chromium/x-web-custom-data", b"\x01\x00\xff"),
        ("text/uri-list", b"file:///tmp/a%20b\r\n"),
    ] {
        take(&display, "clipboard", format, bytes);
        let mut passing = Passing::new(Some(&display), false).unwrap();
        assert_eq!(passing.save(), Ok(true));
        passing.offer(text("new")).unwrap();
        assert_eq!(read(Some(&display)), Ok(text("new")));
        assert_eq!(passing.put_back(None), Ok(true));
        assert!(given(&display, "clipboard", format) == bytes, "{format}");
        assert_eq!(given(&display, "clipboard", "UTF8_STRING"), b"", "{format}");
    }
}

#[test]
fn several_formats_and_an_empty_clipboard_come_back() {
    let Some((_server, display)) = screen(4500) else {
        return;
    };
    let mut passing = Passing::new(Some(&display), false).unwrap();
    assert_eq!(passing.save(), Ok(true));
    passing.offer(text("new")).unwrap();
    assert_eq!(passing.put_back(None), Ok(true));
    assert_eq!(read(Some(&display)), Err(DesktopError::ClipboardEmpty));

    let files = Content::Files(vec!["/tmp/a b".into(), "/tmp/c".into()]);
    let clip = Clip {
        content: files,
        sensitive: false,
    };
    let mut other = Clipboard::new(Some(&display)).unwrap();
    other.write(clip.clone()).unwrap();
    let gnome = || given(&display, "clipboard", "x-special/gnome-copied-files");
    let before = gnome();
    let mut passing = Passing::new(Some(&display), false).unwrap();
    passing.save().unwrap();
    passing.offer(text("new")).unwrap();
    passing.put_back(None).unwrap();
    assert_eq!(read(Some(&display)), Ok(clip));
    assert_eq!(gnome(), before);
}

#[test]
fn what_was_copied_meanwhile_wins() {
    let Some((_server, display)) = screen(4900) else {
        return;
    };
    take(&display, "clipboard", "UTF8_STRING", b"old");
    let mut passing = Passing::new(Some(&display), false).unwrap();
    passing.save().unwrap();
    passing.offer(text("new")).unwrap();
    take(&display, "clipboard", "UTF8_STRING", b"by the Human");
    assert_eq!(passing.put_back(None), Ok(false));
    assert_eq!(read(Some(&display)), Ok(text("by the Human")));

    // The copy of a program after murmur pressed its key is replaced, but no later one.
    for (later, expected) in [(false, "old"), (true, "later")] {
        take(&display, "clipboard", "UTF8_STRING", b"old");
        let mut passing = Passing::new(Some(&display), false).unwrap();
        passing.save().unwrap();
        take(&display, "clipboard", "UTF8_STRING", b"by the key");
        let seen = stamp(Some(&display));
        if later {
            take(&display, "clipboard", "UTF8_STRING", b"later");
        }
        assert_eq!(passing.put_back(seen), Ok(!later));
        assert_eq!(read(Some(&display)), Ok(text(expected)));
    }
}

#[test]
fn marked_text_stays_the_newest_and_can_be_put_back_too() {
    let Some((_server, display)) = screen(5300) else {
        return;
    };
    // murmur itself says when it copied, and xclip does not.
    let mut other = Clipboard::new(Some(&display)).unwrap();
    other.write(text("copied")).unwrap();
    take(&display, "primary", "UTF8_STRING", b"marked");
    let mut passing = Passing::new(Some(&display), true).unwrap();
    passing.save().unwrap();
    passing.offer(text("new")).unwrap();
    assert_eq!(given(&display, "primary", "UTF8_STRING"), b"new");
    passing.put_back(None).unwrap();
    assert_eq!(given(&display, "primary", "UTF8_STRING"), b"marked");
    assert_eq!(given(&display, "clipboard", "UTF8_STRING"), b"copied");

    // It was copied again in a way, but the Human did not do that.
    drop((passing, other));
    take(&display, "clipboard", "UTF8_STRING", b"copied");
    let mut marking = Passing::new(Some(&display), false).unwrap();
    marking.save().unwrap();
    marking.offer(text("new")).unwrap();
    take(&display, "primary", "UTF8_STRING", b"marked");
    marking.put_back(None).unwrap();
    let source = latest(Some(&display)).unwrap().1;
    assert_eq!(source, Source::Copied, "nobody knows when xclip marked it");
}

#[test]
fn only_the_program_in_front_counts_as_a_reader() {
    let Some((_server, display)) = screen(5700) else {
        return;
    };
    let mut passing = Passing::new(Some(&display), false).unwrap();
    passing.save().unwrap();
    let nobody = passing.reads(Some(1)).unwrap();
    passing.offer(text("new")).unwrap();
    assert_eq!(given(&display, "clipboard", "UTF8_STRING"), b"new");
    // As a clipboard manager does.
    assert!(nobody.recv_timeout(Duration::from_millis(300)).is_err());
    let anyone = passing.reads(None).unwrap();
    given(&display, "clipboard", "TARGETS");
    assert!(anyone.recv_timeout(Duration::from_millis(300)).is_err());
    given(&display, "clipboard", "UTF8_STRING");
    assert!(anyone.recv_timeout(Duration::from_secs(5)).is_ok());
}

#[test]
fn a_secret_stays_marked_and_ends_soon() {
    let Some((_server, display)) = screen(6100) else {
        return;
    };
    let secret = Clip {
        sensitive: true,
        ..text("hunter2")
    };
    let mut other = Clipboard::new(Some(&display)).unwrap();
    other.write(secret.clone()).unwrap();
    let mut passing = Passing::new(Some(&display), false).unwrap();
    passing.save().unwrap();
    passing.offer(text("new")).unwrap();
    passing.put_back(None).unwrap();
    assert_eq!(read(Some(&display)), Ok(secret));
    let begun = Instant::now();
    passing.wait(true);
    assert!(begun.elapsed() > Duration::from_secs(9));
    until(|| read(Some(&display)) == Err(DesktopError::ClipboardEmpty));
}
