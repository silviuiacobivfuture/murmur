//! Copying and pasting on Wayland. It replaces the clipboard, so it runs only
//! where `MURMUR_TEST_WAYLAND` says that the desktop is made for tests.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{path::PathBuf, sync::mpsc, thread, time::Duration};

use murmur_desktop::clipboard::{Clip, Clipboard, Content, read};

#[test]
fn everything_arrives_as_it_was_copied() {
    if std::env::var_os("MURMUR_TEST_WAYLAND").is_none() {
        eprintln!("there is no Wayland desktop for tests, so this was not tested");
        return;
    }
    let mut owner = Clipboard::new(None).unwrap();
    let image: Vec<u8> = b"\x89PNG\r\n\x1a\n"
        .iter()
        .copied()
        .chain((0..3_000_000_u32).map(|n| (n % 251) as u8))
        .collect();
    for (content, sensitive) in [
        (Content::Text("tschüß\n".into()), true),
        (Content::Image(image), false),
        (
            Content::Files(vec![PathBuf::from("/tmp/a b"), PathBuf::from("/tmp/ž")]),
            false,
        ),
    ] {
        let clip = Clip { content, sensitive };
        owner.write(clip.clone()).unwrap();
        assert_eq!(read(None).unwrap(), clip);
    }
    // It ends once somebody else copies something.
    let (send, ended) = mpsc::channel();
    thread::spawn(move || {
        owner.wait();
        send.send(()).unwrap();
    });
    assert!(ended.recv_timeout(Duration::from_millis(300)).is_err());
    let mut other = Clipboard::new(None).unwrap();
    let text = Content::Text("next".into());
    let clip = Clip {
        content: text,
        sensitive: false,
    };
    other.write(clip).unwrap();
    ended.recv_timeout(Duration::from_secs(5)).unwrap();
}
