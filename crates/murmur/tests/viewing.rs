//! The process that looks into files, as the real program starts it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../murmur-view/src/samples.rs"]
mod samples;

use std::{
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use murmur_view::{Content, ViewError, Viewer};

fn viewer() -> Viewer {
    Viewer::at(env!("CARGO_BIN_EXE_murmur").into())
}

fn file(name: &str, content: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(name);
    fs::write(&path, content).unwrap();
    (folder, path)
}

#[test]
fn a_pdf_is_described_and_drawn() {
    let content = samples::pdf(2, 200.0, 100.0);
    // Looks like an option, and has a space.
    let (_folder, path) = file("--help me.pdf", &content);
    let view = viewer().view(&path).unwrap();
    assert_eq!(
        (view.name.as_str(), view.size),
        ("--help me.pdf", content.len() as u64)
    );
    let pages = vec![[200.0, 100.0]; 2];
    assert_eq!(view.content, Content::Pdf { pages });
    let page = viewer().page(&path, 2, 500).unwrap();
    assert!(page.starts_with(b"\x89PNG"));
    assert_eq!(page[16..24], [0, 0, 1, 0xf4, 0, 0, 0, 0xfa]);
    assert_eq!(viewer().page(&path, 3, 500), Err(ViewError::NoPage));
}

#[test]
fn files_that_attack_end_only_their_own_process() {
    for (index, content) in samples::loops().iter().enumerate() {
        let (_folder, path) = file("loop.pdf", content);
        let start = Instant::now();
        // Some loops are found, and then the page is only empty.
        let (view, page) = (viewer().view(&path), viewer().page(&path, 1, 100));
        for error in [view.err(), page.err()].into_iter().flatten() {
            let usual = [ViewError::Unreadable, ViewError::NoPage];
            assert!(usual.contains(&error), "{index}: {error:?}");
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{index}");
    }
}

#[test]
fn one_that_takes_too_long_is_stopped() {
    let (_folder, path) = file("slow.pdf", &samples::slow());
    let start = Instant::now();
    let soon = viewer().with_patience(Duration::from_millis(1500));
    assert_eq!(soon.page(&path, 1, 100), Err(ViewError::TooSlow));
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn folders_and_missing_files_say_what_they_are() {
    let (folder, path) = file("a.txt", b"x");
    let view = viewer().view(folder.path()).unwrap();
    assert_eq!(view.content, Content::Other);
    let nowhere = Viewer::at(path.with_file_name("no program"));
    assert!(matches!(nowhere.view(&path), Err(ViewError::Io(_))));
    fs::remove_file(&path).unwrap();
    assert!(matches!(viewer().view(&path), Err(ViewError::Io(_))));
}

/// It also needs no home, no daemon, and writes nothing beside its output.
#[test]
fn it_only_reads_its_input_and_writes_its_output() {
    let (folder, path) = file("a.pdf", &samples::pdf(1, 99.0, 99.0));
    let home = folder.path().join("home");
    fs::create_dir(&home).unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_murmur"))
        .args(["view-file", "page", "1", "200"])
        .env("HOME", &home)
        .env("XDG_DATA_HOME", &home)
        .env("XDG_RUNTIME_DIR", &home)
        .current_dir(&home)
        .stdin(fs::File::open(&path).unwrap())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert!(run.status.success() && run.stderr.is_empty(), "{run:?}");
    assert!(run.stdout.starts_with(b"\x89PNG"));
    assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
}
