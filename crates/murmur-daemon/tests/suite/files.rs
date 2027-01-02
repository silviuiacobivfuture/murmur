//! Files between daemons, and what is deleted.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use crate::common::{
    Machine, PATIENCE, all_online, items, pair,
    raw::{Raw, hear, hello, say},
};
use murmur_net::Peer;
use murmur_proto::{
    Attachment, Event, FileAnswer, FileRequest, PeerAsk, PeerMessage, Reply, Request, encode,
};
use quinn::{RecvStream, SendStream};
use tokio::{
    task::JoinSet,
    time::{sleep, timeout},
};

/// More than the network layer buffers for one file.
const LARGE: usize = 10_000_000;

pub fn contents() -> Vec<u8> {
    (0..LARGE).map(|i| (i * 7 % 253) as u8).collect()
}

pub async fn copy(machine: &Machine, name: &str, contents: &[u8]) -> Attachment {
    let path = machine.folder.path().join(name);
    fs::write(&path, contents).unwrap();
    let files = vec![path];
    machine.ask(Request::CopyFiles { files }).await.unwrap();
    let history = Request::History {
        before: None,
        limit: 1,
        with: None,
    };
    let newest = items(machine.ask(history).await.unwrap()).remove(0);
    match newest.event {
        Event::ClipFiles(mut files) => files.remove(0),
        other => panic!("unexpected {other:?}"),
    }
}

pub fn stored(machine: &Machine, file: &Attachment, extension: &str) -> PathBuf {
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
    fs::write(stored(&b, &file, "part"), vec![7; 600_000]).unwrap();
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
        packed: false,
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

type Opened = (bool, SendStream, RecvStream);

/// Asks for a file several times. Hears the answers, but never reads the file.
async fn ask_without_reading(peer: &Peer, file: &Attachment, times: usize) -> JoinSet<Opened> {
    let mut answers = JoinSet::new();
    for _ in 0..times {
        let (mut send, mut receive) = peer.connection.open_bi().await.unwrap();
        let request = FileRequest {
            hash: file.hash,
            offset: 0,
        };
        say(&mut send, &PeerAsk::File(request)).await;
        answers.spawn(async move {
            let answer = hear::<FileAnswer>(&mut receive).await;
            let follows = matches!(answer, Ok(FileAnswer::Follows));
            (follows, send, receive)
        });
    }
    answers
}

#[tokio::test(flavor = "multi_thread")]
async fn unread_files_leave_room_for_messages_but_not_for_more_files() {
    let (a, mut b) = pair().await;
    let file = copy(&a, "large.bin", &contents()).await;
    b.stop().await;
    let raw = Raw::instead_of(&b);
    let address = a.addresses.lock().unwrap()[0];
    let peer = raw.connect(&a, address).await;
    let (_send, mut messages) = hello(&peer).await;
    let mut answers = ask_without_reading(&peer, &file, 12).await;
    // Closing one would make room for another, so all stay open until the end.
    let mut open = Vec::new();
    while open.len() < 8 {
        let answer = timeout(PATIENCE, answers.join_next()).await;
        let answer = answer.expect("fewer than 8 files").unwrap().unwrap();
        assert!(answer.0);
        open.push(answer);
    }
    // By then the files have filled all the space they can get.
    let ninth = timeout(Duration::from_secs(1), answers.join_next()).await;
    assert!(ninth.is_err(), "a ninth file was opened");

    let text = "still arrives";
    a.ask(Request::CopyText { text: text.into() })
        .await
        .unwrap();
    let arrives = async {
        loop {
            let message: PeerMessage = hear(&mut messages).await.unwrap();
            let bytes = encode(&message).unwrap();
            if bytes
                .windows(text.len())
                .any(|part| part == text.as_bytes())
            {
                return;
            }
        }
    };
    let waited = timeout(PATIENCE, arrives).await;
    waited.expect("the message waits behind the files");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_from_another_machine_can_be_looked_at() {
    let (a, b) = pair().await;
    // One white pixel.
    let png = b"\x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x00\x00\x00\x00:~\x9bU\x00\x00\x00\x0aIDATx\x9cc\xf8\x0f\x00\x01\x01\x01\x00\xb18\xf6\x14\x00\x00\x00\x00IEND\xaeB`\x82";
    let picture = copy(&a, "dot.png", png).await;
    let fake = copy(&a, "fake.png", b"no picture").await;
    let text = copy(&a, "notes.txt", b"hello").await;
    let look = async |file: &Attachment| {
        let started = std::time::Instant::now();
        loop {
            match b
                .ask(Request::Preview {
                    hash: file.hash,
                    side: 960,
                })
                .await
            {
                Ok(Reply::Preview { picture }) => return picture,
                // The clip itself may still be on its way.
                other => assert!(started.elapsed() < PATIENCE, "{other:?}"),
            }
            sleep(Duration::from_millis(50)).await;
        }
    };
    let seen = look(&picture).await.unwrap();
    assert_eq!((seen.width, seen.height), (1, 1));
    assert_eq!(look(&fake).await, None);
    assert_eq!(look(&text).await, None);
}
