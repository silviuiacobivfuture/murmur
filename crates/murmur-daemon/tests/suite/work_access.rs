//! Who may read what an agent did, and which files that can be. These machines do
//! not follow the rules.

use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

use murmur_proto::{
    Actor, Event, FileAnswer, FileRequest, PeerAsk, PeerWork, PeerWorkReply, Request, WorkAnswer,
    WorkAsk, WorkPage, WorkRefusal, WorkState,
};
use serde_json::json;
use tokio::time::timeout;

use super::{
    humans::office,
    work::{
        UNKNOWN, after, append, code, line, newest, set_pin, texts, transcript, unlocked, work_on,
        write,
    },
};
use crate::common::{
    Machine, PATIENCE, items, pair,
    raw::{Raw, hear, hello, say},
};

/// Asks as another machine does, without a daemon that would refuse first.
pub async fn ask_raw(peer: &murmur_net::Peer, ask: &str) -> Option<WorkAnswer> {
    let (mut send, mut receive) = peer.connection.open_bi().await.ok()?;
    let bytes = murmur_proto::encode(&PeerAsk::Work(ask.into())).unwrap();
    murmur_net::write_frame(&mut send, &bytes).await.ok()?;
    let answer = timeout(PATIENCE, hear::<WorkAnswer>(&mut receive)).await;
    answer.expect("no answer").ok()
}

fn as_json(ask: WorkAsk) -> String {
    serde_json::to_string(&PeerWork::Work(ask)).unwrap()
}

fn given(answer: Option<WorkAnswer>) -> WorkPage {
    let Some(WorkAnswer::Given(json)) = answer else {
        panic!("unexpected {answer:?}");
    };
    match serde_json::from_str(&json).unwrap() {
        PeerWorkReply::Work(page) => page,
        other => panic!("unexpected {other:?}"),
    }
}

/// Takes the place of `machine` in its connection to `other`.
pub async fn instead_of(machine: &mut Machine, other: &Machine) -> (Raw, murmur_net::Peer) {
    machine.stop().await;
    let raw = Raw::instead_of(machine);
    let address = other.addresses.lock().unwrap()[0];
    let peer = raw.connect(other, address).await;
    (raw, peer)
}

/// Whatever a guest asks, the answer is the one for an agent that is not there.
#[tokio::test(flavor = "multi_thread")]
async fn guests_learn_nothing() {
    let (a, _b, mut c) = office().await;
    work_on(&a).await;
    c.enable("sc", "theirs").await;
    a.until("their agent", |s| {
        s.machines
            .iter()
            .any(|m| m.is_foreign && !m.agents.is_empty())
    })
    .await;
    // Nor does their Human show anything to this one.
    let mut client = a.client().await;
    assert_eq!(code(&mut client, newest("theirs@gamma")).await, UNKNOWN);
    let mut client = c.client().await;
    assert_eq!(code(&mut client, newest("one@alpha")).await, UNKNOWN);

    let (_raw, peer) = instead_of(&mut c, &a).await;
    let _streams = hello(&peer).await;
    let refused = Some(WorkAnswer::Refused(WorkRefusal::Unknown));
    let asks = [
        as_json(newest("one@alpha")),
        as_json(newest("nobody@alpha")),
        "nonsense".into(),
    ];
    // Without a PIN and with one.
    for has_pin in [false, true] {
        if has_pin {
            set_pin(&a).await;
        }
        for ask in &asks {
            assert_eq!(ask_raw(&peer, ask).await, refused, "{ask}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_machine_reads_no_more_even_if_it_waits() {
    let (a, mut b) = pair().await;
    let path = work_on(&a).await;
    let (_raw, peer) = instead_of(&mut b, &a).await;
    let _streams = hello(&peer).await;
    let refused = |refusal| Some(WorkAnswer::Refused(refusal));
    let ask = as_json(newest("one@alpha"));
    assert_eq!(ask_raw(&peer, &ask).await, refused(WorkRefusal::PinNeeded));
    set_pin(&a).await;
    let start = given(ask_raw(&peer, &ask).await);
    assert_eq!(texts(&start), ["first", "second"]);
    // Other agents and other questions do not exist for it either.
    for ask in [
        as_json(newest("one@beta")),
        as_json(newest("two@alpha")),
        "{}".into(),
    ] {
        assert_eq!(ask_raw(&peer, &ask).await, refused(WorkRefusal::Unknown));
    }

    let remove = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let machine = "beta".parse().unwrap();
        let mut client = unlocked(&a).await;
        client
            .request(&Request::RemoveMachine { machine })
            .await
            .unwrap();
        append(&path, "after it was removed");
    };
    let waiting = as_json(after("one@alpha", &start, 20_000));
    let (answer, ()) = tokio::join!(ask_raw(&peer, &waiting), remove);
    let is_refused = |answer| match answer {
        None => true,
        answer => answer == refused(WorkRefusal::Unknown),
    };
    assert!(is_refused(answer));
    assert!(is_refused(ask_raw(&peer, &ask).await));
}

/// Neither a hook nor a request can point to another file.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_transcript_itself_is_read() {
    let (a, mut b) = pair().await;
    let secret = a.folder.path().join("claude/projects/secret.jsonl");
    let path = write(&a, "sa.jsonl", &["first"]);
    fs::write(&secret, line("secret")).unwrap();
    assert_eq!(a.code(transcript(&path)).await, "agent.not_enabled");
    a.enable("sa", "one").await;
    let mut client = a.client().await;
    assert_eq!(code(&mut client, newest("one@alpha")).await, "work.missing");
    let outside = a.folder.path().join("sa.jsonl");
    fs::write(&outside, line("secret")).unwrap();
    for wrong in [&secret, &outside, Path::new("projects/sa.jsonl")] {
        assert_eq!(a.code(transcript(wrong)).await, "work.missing");
    }
    a.ask(transcript(&path)).await.unwrap();

    // One of its subagents, which begins with the task from the agent.
    let task = json!({"type": "user", "message": {"content": "Look"}});
    let folder = path.with_extension("").join("subagents");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("agent-a1.jsonl"), format!("{task}\n")).unwrap();
    set_pin(&a).await;
    unlocked(&b).await;
    let (_raw, peer) = instead_of(&mut b, &a).await;
    let _streams = hello(&peer).await;
    let subagent = |id: &str| {
        as_json(WorkAsk {
            subagent: Some(id.into()),
            ..newest("one@alpha")
        })
    };
    let found = given(ask_raw(&peer, &subagent("a1")).await);
    assert_eq!(
        (texts(&found), found.entries[0].actor),
        (vec!["Look"], Actor::Agent)
    );
    for id in [
        "",
        "b1",
        "../a1",
        "../../../secret",
        "a1/../a1",
        "/etc/passwd",
        "A1",
    ] {
        let found = given(ask_raw(&peer, &subagent(id)).await);
        assert_eq!((found.state, found.entries.len()), (WorkState::Missing, 0));
    }

    #[cfg(unix)]
    for make in [std::os::unix::fs::symlink::<&Path, &Path>, fs::hard_link] {
        let ask = as_json(newest("one@alpha"));
        assert_eq!(given(ask_raw(&peer, &ask).await).state, WorkState::Ok);
        fs::rename(&path, path.with_extension("away")).unwrap();
        make(&secret, &path).unwrap();
        let found = given(ask_raw(&peer, &ask).await);
        assert_eq!((found.state, found.entries.len()), (WorkState::Missing, 0));
        fs::rename(path.with_extension("away"), &path).unwrap();
    }
}

/// Waiting takes no place from files, and has an end itself.
#[tokio::test(flavor = "multi_thread")]
async fn many_who_wait_hold_up_nobody() {
    let (a, mut b) = pair().await;
    let path = work_on(&a).await;
    set_pin(&a).await;
    let note = a.folder.path().join("note.txt");
    fs::write(&note, "hello").unwrap();
    let files = vec![note];
    a.ask(Request::CopyFiles { files }).await.unwrap();
    let history = Request::History {
        before: None,
        limit: 1,
        with: None,
    };
    let newest_item = items(a.ask(history).await.unwrap()).remove(0);
    let Event::ClipFiles(files) = newest_item.event else {
        panic!("no files");
    };
    let (_raw, peer) = instead_of(&mut b, &a).await;
    let _streams = hello(&peer).await;
    let ask = as_json(newest("one@alpha"));
    let start = given(ask_raw(&peer, &ask).await);

    let waiting = as_json(after("one@alpha", &start, 20_000));
    let mut all = tokio::task::JoinSet::new();
    for _ in 0..17 {
        let (peer, waiting) = (peer.clone(), waiting.clone());
        all.spawn(async move { ask_raw(&peer, &waiting).await });
    }
    // One too many.
    let first = timeout(Duration::from_secs(10), all.join_next()).await;
    let busy = Some(WorkAnswer::Refused(WorkRefusal::Busy));
    assert_eq!(first.unwrap().unwrap().unwrap(), busy);

    let started = Instant::now();
    assert_eq!(given(ask_raw(&peer, &ask).await), start);
    let (mut send, mut receive) = peer.connection.open_bi().await.unwrap();
    let request = FileRequest {
        hash: files[0].hash,
        offset: 0,
    };
    say(&mut send, &PeerAsk::File(request)).await;
    let answer = timeout(PATIENCE, hear::<FileAnswer>(&mut receive)).await;
    assert!(matches!(answer.unwrap(), Ok(FileAnswer::Follows)));
    assert!(started.elapsed() < Duration::from_secs(8));

    append(&path, "third");
    while let Some(answer) = all.join_next().await {
        assert_eq!(texts(&given(answer.unwrap())), ["third"]);
    }
}
