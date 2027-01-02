//! The clipboard that all machines of the Human share.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use murmur_proto::{
    Attachment, Event, FileLimits, PasteState, Pasted, Reply, Request, Secret, Status,
};

use crate::common::{Machine, PASSWORD, items, pair};

const PASTE: Request = Request::Paste { resume: false };
const CONTINUE: Request = Request::Paste { resume: true };

fn path(machine: &Machine, name: &str) -> PathBuf {
    machine.folder.path().join(name)
}

fn written(machine: &Machine, name: &str, contents: &str) -> PathBuf {
    let path = path(machine, name);
    fs::write(&path, contents).unwrap();
    path
}

async fn copy(machine: &Machine, files: Vec<PathBuf>) {
    machine.ask(Request::CopyFiles { files }).await.unwrap();
}

async fn add(machine: &Machine, file: PathBuf) -> usize {
    let files = vec![file];
    match machine.ask(Request::AddFiles { files }).await.unwrap() {
        Reply::Added { files, .. } => files,
        other => panic!("unexpected {other:?}"),
    }
}

async fn paste(machine: &Machine, request: Request) -> Vec<PathBuf> {
    match machine.ask(request).await.unwrap() {
        Reply::Pasted {
            content: Pasted::Files(files),
            ..
        } => files,
        other => panic!("unexpected {other:?}"),
    }
}

async fn clip(machine: &Machine) -> Vec<Attachment> {
    let history = Request::History {
        before: None,
        limit: 50,
        with: None,
    };
    let all = items(machine.ask(history).await.unwrap()).into_iter();
    let mut clips = all.filter_map(|item| match item.event {
        Event::ClipFiles(files) => Some(files),
        _ => None,
    });
    clips.next().unwrap_or_default()
}

/// Waits until this many files are on the clipboard there.
async fn until_clip(machine: &Machine, count: usize) {
    let arrived = async {
        while clip(machine).await.len() != count {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let limit = Duration::from_secs(20);
    tokio::time::timeout(limit, arrived).await.expect("no clip");
}

fn texts(paths: &[PathBuf]) -> Vec<String> {
    let mut texts: Vec<_> = paths
        .iter()
        .map(|path| fs::read_to_string(path).unwrap())
        .collect();
    texts.sort();
    texts
}

/// Nothing is fetched before the Human pastes it.
async fn wait_for_paste(machine: &Machine) {
    let limits = FileLimits {
        automatic: 0,
        ..FileLimits::default()
    };
    let request = Request::SetFileLimits { limits };
    machine.ask(request).await.unwrap();
}

fn state(status: &Status) -> Option<PasteState> {
    status.paste.as_ref().map(|paste| paste.state)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_is_pasted_with_everything_in_it() {
    let (a, b) = pair().await;
    let project = path(&a, "project");
    fs::create_dir_all(project.join("src/empty")).unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}").unwrap();
    fs::write(project.join(".env"), "x").unwrap();
    let note = written(&a, "note.txt", "note");
    copy(&a, vec![project, note]).await;
    until_clip(&b, 2).await;
    let files = clip(&b).await;
    assert!(files[0].is_folder() && !files[1].is_folder());

    let pasted = paste(&b, PASTE).await;
    let there = |name: &str| fs::read_to_string(pasted[0].join(name)).unwrap();
    assert!(pasted[0].ends_with("project") && pasted[0].join("src/empty").is_dir());
    assert_eq!(
        (there("src/main.rs"), there(".env")),
        ("fn main() {}".into(), "x".into())
    );
    assert_eq!(texts(&pasted[1..]), ["note"]);
    // Pasting twice makes no second copy.
    assert_eq!(paste(&b, PASTE).await, pasted);
    assert_eq!(b.status().await.paste, None);

    // A phone gets one file instead.
    let folder = b.folder.path().to_owned();
    let packed = Request::SaveFile {
        hash: files[0].hash,
        folder,
        packed: true,
    };
    let Reply::Saved { path } = b.ask(packed).await.unwrap() else {
        panic!("not saved");
    };
    assert!(path.is_file() && path.ends_with("project.tar"));
}

#[tokio::test(flavor = "multi_thread")]
async fn files_add_up_on_whichever_machine_they_are_copied() {
    let (a, b) = pair().await;
    assert_eq!(a.code(PASTE).await, "clipboard.nothing_shared");
    // The first one starts a new set.
    assert_eq!(add(&a, written(&a, "one", "1")).await, 1);
    until_clip(&b, 1).await;
    assert_eq!(add(&b, written(&b, "two", "2")).await, 2);
    // Adding the same again changes nothing.
    assert_eq!(add(&b, path(&b, "two")).await, 2);
    until_clip(&a, 2).await;
    // Two files with one name are both kept.
    let folder = path(&a, "other");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("one"), "3").unwrap();
    assert_eq!(add(&a, folder.join("one")).await, 3);
    until_clip(&b, 3).await;
    for machine in [&a, &b] {
        assert_eq!(texts(&paste(machine, PASTE).await), ["1", "2", "3"]);
    }
    // A normal copy begins again.
    copy(&a, vec![path(&a, "one")]).await;
    until_clip(&b, 1).await;
    assert_eq!(texts(&paste(&b, PASTE).await), ["1"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_interrupted_paste_continues_even_after_a_restart() {
    let (mut a, mut b) = pair().await;
    wait_for_paste(&b).await;
    let files = vec![written(&a, "one", "1"), written(&a, "two", "2")];
    copy(&a, files).await;
    until_clip(&b, 2).await;
    assert_eq!(b.code(CONTINUE).await, "clipboard.nothing_to_continue");
    // What was copied counts, not what is there later.
    fs::remove_file(path(&a, "one")).unwrap();
    fs::write(path(&a, "two"), "changed").unwrap();
    a.stop().await;
    b.until("alone", |s| s.machines.iter().any(|m| !m.online))
        .await;
    assert_eq!(b.code(PASTE).await, "clipboard.interrupted");
    let status = b.status().await;
    let paste_info = status.paste.clone().unwrap();
    assert_eq!(state(&status), Some(PasteState::Waiting));
    assert_eq!(paste_info.names, ["one", "two"]);
    assert_eq!((paste_info.done, paste_info.total), (0, 2));
    assert_eq!(paste_info.from.as_str(), "alpha");

    // As after a power cut.
    b.stop().await;
    b.resume().await;
    assert_eq!(state(&b.status().await), Some(PasteState::Waiting));
    a.resume().await;
    let status = b
        .until("ready", |s| state(s) == Some(PasteState::Ready))
        .await;
    assert!(!status.paste.unwrap().is_old);
    // It is still that paste, whatever was copied since.
    let text = Request::CopyText { text: "new".into() };
    b.ask(text).await.unwrap();
    assert!(b.status().await.paste.unwrap().is_old);
    assert_eq!(texts(&paste(&b, CONTINUE).await), ["1", "2"]);
    assert_eq!(b.status().await.paste, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paste_ends_if_its_files_are_gone_or_nobody_wants_it() {
    let (mut a, b) = pair().await;
    wait_for_paste(&b).await;
    copy(&a, vec![written(&a, "one", "1")]).await;
    until_clip(&b, 1).await;
    a.stop().await;
    b.until("alone", |s| s.machines.iter().any(|m| !m.online))
        .await;
    assert_eq!(b.code(PASTE).await, "clipboard.interrupted");
    b.ask(Request::ForgetPaste).await.unwrap();
    assert_eq!(b.status().await.paste, None);
    assert_eq!(
        b.code(Request::ContinuePaste).await,
        "clipboard.nothing_to_continue"
    );
    assert_eq!(b.code(PASTE).await, "clipboard.interrupted");
    remove_files(&path(&a, "data/files"));
    a.resume().await;
    b.until("ready", |s| state(s) == Some(PasteState::Ready))
        .await;
    assert_eq!(b.code(CONTINUE).await, "clipboard.gone");
    assert_eq!(b.status().await.paste, None);
}

fn remove_files(folder: &Path) {
    for entry in fs::read_dir(folder).unwrap().flatten() {
        if entry.path().is_file() {
            fs::remove_file(entry.path()).unwrap();
        }
    }
}

/// `alpha` is in one room with `beta` and in another with `gamma`.
#[tokio::test(flavor = "multi_thread")]
async fn the_clipboard_reaches_every_machine_in_any_room() {
    let (a, b) = pair().await;
    let create = Request::CreateRoom {
        room: "office".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Some(Secret(PASSWORD.into())),
        another: true,
        pin: murmur_proto::FirstPin::None,
    };
    a.ask(create).await.unwrap();
    let c = Machine::start(&a.addresses).await;
    let Reply::Rooms { rooms, .. } = c.ask(Request::FindRooms).await.unwrap() else {
        panic!("no rooms");
    };
    let office = rooms.iter().find(|s| s.name.as_str() == "office");
    let office = office.unwrap();
    let join = Request::Join {
        through: office.address,
        machine: "gamma".parse().unwrap(),
        password: Secret(PASSWORD.into()),
        room: Some(office.id),
        another: false,
    };
    c.ask(join).await.unwrap();
    a.until("both", |s| s.rooms.iter().all(|s| s.online == 2))
        .await;

    copy(&a, vec![written(&a, "one", "1")]).await;
    for machine in [&b, &c] {
        until_clip(machine, 1).await;
        assert_eq!(texts(&paste(machine, PASTE).await), ["1"]);
    }
    // What gamma copies is the newest on alpha, though it shows another room.
    copy(&c, vec![written(&c, "two", "2")]).await;
    let pasted = async {
        while texts(&paste(&a, PASTE).await) != ["2"] {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let limit = Duration::from_secs(20);
    tokio::time::timeout(limit, pasted).await.unwrap();
    // And alpha can add to it for all of them.
    assert_eq!(add(&a, path(&a, "one")).await, 2);
    for machine in [&b, &c] {
        until_clip(machine, 2).await;
        assert_eq!(texts(&paste(machine, PASTE).await), ["1", "2"]);
    }
}
