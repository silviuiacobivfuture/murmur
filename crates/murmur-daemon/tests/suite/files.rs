//! Files between daemons, and what is deleted.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use crate::common::{
    Machine, all_online, items, pair,
    raw::{Raw, hear, hello, say},
};
use murmur_proto::{Attachment, Event, FileAnswer, FileRequest, Reply, Request};
use tokio::time::{sleep, timeout};

/// More than the network layer buffers for one file.
const LARGE: usize = 10_000_000;

fn contents() -> Vec<u8> {
    (0..LARGE).map(|i| (i * 7 % 253) as u8).collect()
}

async fn copy(machine: &Machine, name: &str, contents: &[u8]) -> Attachment {
    let path = machine.folder.path().join(name);
    fs::write(&path, contents).unwrap();
    let files = vec![path];
    machine.ask(Request::CopyFiles { files }).await.unwrap();
    let history = Request::History {
        before: None,
        limit: 1,
    };
    let newest = items(machine.ask(history).await.unwrap()).remove(0);
    match newest.event {
        Event::ClipFiles(mut files) => files.remove(0),
        other => panic!("unexpected {other:?}"),
    }
}

fn stored(machine: &Machine, file: &Attachment, extension: &str) -> PathBuf {
    let name: String = file.hash.iter().map(|b| format!("{b:02x}")).collect();
    let received = machine.folder.path().join("data/files/received");
    received.join(name).with_extension(extension)
}

async fn appears(path: &Path) {
    let search = async {
        while !path.exists() {
            sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(Duration::from_secs(10), search)
        .await
        .expect("the file never arrived");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_part_of_a_file_does_not_stop_it_from_arriving() {
    let (a, mut b) = pair().await;
    b.stop().await;
    let file = copy(&a, "large.bin", &contents()).await;
    // Two chunks and a bit that cannot be read back, as after a power cut.
    fs::write(stored(&b, &file, "part"), vec![0; 600_000]).unwrap();
    b.resume().await;
    appears(&stored(&b, &file, "")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_evicted_file_returns_only_when_someone_asks() {
    let (a, mut b) = pair().await;
    b.stop().await;
    let file = copy(&a, "one.txt", b"one").await;
    let marker = stored(&b, &file, "gone");
    fs::write(&marker, "").unwrap();
    b.resume().await;
    a.until("both online", all_online(2)).await;
    // The next one arrives by itself, the evicted one does not.
    let next = copy(&a, "two.txt", b"two").await;
    appears(&stored(&b, &next, "")).await;
    assert!(!stored(&b, &file, "").exists());

    let folder = b.folder.path().to_owned();
    let save = Request::SaveFile {
        hash: file.hash,
        folder,
    };
    let Reply::Saved { path } = b.ask(save).await.unwrap() else {
        panic!("not saved");
    };
    assert_eq!(fs::read(path).unwrap(), b"one");
    assert!(!marker.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_deletes_files_that_nothing_mentions() {
    let (mut a, _b) = pair().await;
    let file = copy(&a, "kept.txt", b"kept").await;
    a.stop().await;
    let kept = stored(&a, &file, "");
    let folder = kept.parent().unwrap().parent().unwrap();
    let kept = folder.join(kept.file_name().unwrap());
    let unused = folder.join("ab".repeat(32));
    fs::write(&unused, "x").unwrap();
    let old = SystemTime::now() - Duration::from_secs(3 * 24 * 60 * 60);
    for path in [&kept, &unused] {
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(old)
            .unwrap();
    }
    a.resume().await;
    let deleted = async {
        while unused.exists() {
            sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(Duration::from_secs(10), deleted).await.unwrap();
    assert!(kept.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn too_many_files_are_refused_before_they_are_copied() {
    let (a, _b) = pair().await;
    let path = a.folder.path().join("small.txt");
    fs::write(&path, "x").unwrap();
    let files = vec![path; 257];
    let code = a.code(Request::CopyFiles { files }).await;
    assert_eq!(code, "message.too_many_files");
    let stored = fs::read_dir(a.folder.path().join("data/files")).unwrap();
    assert_eq!(stored.flatten().filter(|f| f.path().is_file()).count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_machine_cannot_keep_every_file_open() {
    let (a, mut b) = pair().await;
    let file = copy(&a, "large.bin", &contents()).await;
    b.stop().await;
    let raw = Raw::instead_of(&b);
    let address = a.addresses.lock().unwrap()[0];
    let peer = raw.connect(&a, address).await;
    let _streams = hello(&peer).await;
    let mut answers = Vec::new();
    for _ in 0..12 {
        let (mut send, mut receive) = peer.connection.open_bi().await.unwrap();
        let request = FileRequest {
            hash: file.hash,
            offset: 0,
        };
        say(&mut send, &request).await;
        // Hears the answer, but never reads the file.
        answers.push(tokio::spawn(async move {
            let limit = Duration::from_secs(1);
            let answer = timeout(limit, hear::<FileAnswer>(&mut receive)).await;
            let follows = matches!(answer, Ok(Ok(FileAnswer::Follows)));
            (follows, send, receive)
        }));
    }
    // Closing one would make room for another, so all stay open until the end.
    let mut open = Vec::new();
    for answer in answers {
        open.push(answer.await.unwrap());
    }
    assert_eq!(open.iter().filter(|(follows, ..)| *follows).count(), 8);
}
