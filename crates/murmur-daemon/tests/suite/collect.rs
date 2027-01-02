//! Several texts and files that one paste gives together.

use std::{fs, path::PathBuf, time::Duration};

use murmur_proto::{ClipAsk, Event, Pasted, Reply, Request};

use crate::common::{Machine, items, pair};

fn written(machine: &Machine, name: &str, contents: &str) -> PathBuf {
    let path = machine.folder.path().join(name);
    fs::write(&path, contents).unwrap();
    path
}

/// Returns how many texts and files there are then.
async fn add(machine: &Machine, text: &str) -> (usize, usize) {
    let text = text.into();
    counts(
        machine
            .ask(Request::Clip(ClipAsk::AddText { text }))
            .await
            .unwrap(),
    )
}

fn counts(reply: Reply) -> (usize, usize) {
    match reply {
        Reply::Added { texts, files } => (texts, files),
        other => panic!("unexpected {other:?}"),
    }
}

async fn paste(machine: &Machine) -> (Pasted, usize) {
    let paste = Request::Paste { resume: false };
    match machine.ask(paste).await.unwrap() {
        Reply::Pasted { content, texts, .. } => (content, texts),
        other => panic!("unexpected {other:?}"),
    }
}

/// The hashes of the newest clip there, once it has so many parts.
async fn parts(machine: &Machine, count: usize) -> Vec<[u8; 32]> {
    let look = async {
        loop {
            let history = Request::History {
                before: None,
                limit: 50,
                with: None,
            };
            let all = items(machine.ask(history).await.unwrap());
            let clip = all.into_iter().find_map(|item| match item.event {
                Event::ClipFiles(files) => Some(files),
                _ => None,
            });
            if let Some(clip) = clip.filter(|clip| clip.len() == count) {
                return clip.iter().map(|part| part.hash).collect();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let limit = Duration::from_secs(20);
    tokio::time::timeout(limit, look).await.expect("no clip")
}

#[tokio::test(flavor = "multi_thread")]
async fn texts_and_files_of_two_machines_are_pasted_together() {
    let (a, b) = pair().await;
    // A plain copy is the first part.
    let text = Request::CopyText {
        text: "one\n".into(),
    };
    a.ask(text).await.unwrap();
    let file = Request::AddFiles {
        files: vec![written(&a, "plan", "1")],
    };
    assert_eq!(counts(a.ask(file).await.unwrap()), (1, 1));
    parts(&b, 2).await;
    assert_eq!(add(&b, "two").await, (2, 1));
    // The same again, and all of it, as when nothing new was marked.
    assert_eq!(add(&b, "two").await, (2, 1));
    assert_eq!(add(&b, "one\n\ntwo").await, (2, 1));
    let hashes = parts(&a, 3).await;
    for machine in [&a, &b] {
        let (Pasted::Both { text, files }, 2) = paste(machine).await else {
            panic!("not both");
        };
        assert_eq!(text, "one\n\ntwo");
        assert_eq!(files.len(), 1);
        assert_eq!(fs::read_to_string(&files[0]).unwrap(), "1");
    }

    // One part goes, and the texts are left.
    let remove = || Request::Clip(ClipAsk::Remove { hash: hashes[1] });
    a.ask(remove()).await.unwrap();
    assert_eq!(a.code(remove()).await, "clipboard.no_part");
    parts(&b, 2).await;
    let (content, count) = paste(&b).await;
    assert_eq!((content, count), (Pasted::Text("one\n\ntwo".into()), 2));

    b.ask(Request::Clip(ClipAsk::Clear)).await.unwrap();
    parts(&a, 0).await;
    let paste_now = Request::Paste { resume: false };
    assert_eq!(a.code(paste_now).await, "clipboard.nothing_shared");
    // It begins again.
    assert_eq!(add(&a, "three").await, (1, 0));
    assert_eq!(paste(&a).await.0, Pasted::Text("three".into()));
    // A normal copy begins again too.
    let text = Request::CopyText { text: "new".into() };
    a.ask(text).await.unwrap();
    assert_eq!(paste(&a).await, (Pasted::Text("new".into()), 0));
}
