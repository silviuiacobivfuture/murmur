//! What was marked or copied last, on a real X server, with programs that do not say when.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    io::Write,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use murmur_desktop::clipboard::{Clip, Clipboard, Content, Source, latest, watch};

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

fn take(display: &str, selection: &str, text: &str) {
    let mut xclip = Command::new("xclip")
        .args(["-display", display, "-selection", selection, "-i"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = xclip.stdin.take().unwrap();
    input.write_all(text.as_bytes()).unwrap();
    drop(input);
    assert!(xclip.wait().unwrap().success());
}

fn is(display: &str, text: &str, source: Source) -> bool {
    let clip = Clip {
        content: Content::Text(text.into()),
        sensitive: false,
    };
    latest(Some(display)) == Ok((clip, source))
}

#[test]
fn the_newer_one_is_taken_if_murmur_watches() {
    let Some((_server, display)) = screen(3300) else {
        return;
    };
    let watched = display.clone();
    thread::spawn(move || watch(Some(&watched)));
    // It watches from some moment on.
    until(|| {
        take(&display, "clipboard", "copied");
        take(&display, "primary", "marked");
        is(&display, "marked", Source::Marked)
    });
    take(&display, "clipboard", "copied later");
    until(|| is(&display, "copied later", Source::Copied));
    take(&display, "primary", "marked last");
    until(|| is(&display, "marked last", Source::Marked));
}

#[test]
fn without_a_time_the_copy_wins_and_marks_alone_are_found() {
    let Some((_server, display)) = screen(3700) else {
        return;
    };
    take(&display, "primary", "marked");
    until(|| is(&display, "marked", Source::Marked));
    take(&display, "clipboard", "copied");
    until(|| is(&display, "copied", Source::Copied));
    // murmur itself says when, so old marks do not hide what it pasted.
    let mut clipboard = Clipboard::new(Some(&display)).unwrap();
    let content = Content::Text("pasted".into());
    clipboard
        .write(Clip {
            content,
            sensitive: false,
        })
        .unwrap();
    until(|| is(&display, "pasted", Source::Copied));
}
