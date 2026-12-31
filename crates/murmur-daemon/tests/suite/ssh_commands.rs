//! Commands that agents ask for: the Human answers each one, and the machine that
//! runs it believes nobody else.

use std::{fs, time::Duration};

use murmur_client::Client;
use murmur_proto::{
    Change, ChangeAsk, ChangeInfo, EntryId, NamedChange, PeerAsk, PeerSsh, PeerSshReply, PeerWork,
    PeerWorkReply, Ran, Reply, Request, Secret, SshAsk, SshProblem, WorkAnswer,
};
use tokio::time::timeout;

use super::{
    changes::{PIN, answer, ask, one, seen, waits},
    ssh::{allow, code, with_pin},
};
use crate::common::{
    Machine, PATIENCE,
    raw::{Raw, hear, hello, say},
};

fn run(command: &str) -> NamedChange {
    Change::Run {
        machine: "beta".parse().unwrap(),
        command: command.into(),
        folder: None,
        user: "root".into(),
    }
}

async fn ran(machine: &Machine, id: EntryId, wait_ms: u32) -> Ran {
    let result = Request::Ssh(SshAsk::Result { id, wait_ms });
    match machine.ask(result).await.unwrap() {
        Reply::Ran(ran) => ran,
        other => panic!("unexpected {other:?}"),
    }
}

/// `one` works on alpha, and beta may be opened.
async fn ready() -> (Machine, Machine, Client) {
    let (a, b) = with_pin().await;
    fs::create_dir_all(b.folder.path().join("data/home")).unwrap();
    a.enable("sa", "one").await;
    let mut human = a.unlocked(PIN).await;
    assert_eq!(a.code(ask(one(), run("ls"))).await, "ssh.not_allowed");
    human.request(&allow(None, None)).await.unwrap();
    (a, b, human)
}

/// The request as another machine shows it.
async fn shown(machine: &Machine, id: EntryId) -> ChangeInfo {
    let is_it = |change: &ChangeInfo| change.id == id;
    let status = machine
        .until("the request", |s| s.changes.iter().any(is_it))
        .await;
    status.changes.into_iter().find(is_it).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_runs_once_after_a_yes_from_any_machine() {
    let (a, b, mut human) = ready().await;
    let mark = b.folder.path().join("mark");
    let command = format!(
        "echo x >> '{}'; echo said; echo wrong >&2; exit 3",
        mark.display()
    );
    let asked = waits(a.ask(ask(one(), run(&command))).await.unwrap());
    // Who it runs as is what beta says, and not what the agent says.
    let Some(Change::Run { user, .. }) = &asked.change else {
        panic!("{asked:?}");
    };
    assert_ne!(user, "root");
    let notes = asked.outcome.as_ref().unwrap().notes.join("\n");
    assert!(
        notes.contains(&command) && notes.contains(user.as_str()),
        "{notes}"
    );
    assert_eq!(ran(&a, asked.id, 0).await, Ran::Waiting);

    let yes = answer(asked.id, true, seen(&asked));
    assert_eq!(a.code(yes.clone()).await, "control.locked");
    let there = shown(&b, asked.id).await;
    assert_eq!(seen(&there), seen(&asked));
    let mut at_beta = b.unlocked(PIN).await;
    assert_eq!(
        code(&mut at_beta, answer(asked.id, true, "x")).await,
        "change.outdated"
    );
    assert!(!mark.exists());
    at_beta.request(&yes).await.unwrap();

    let done = loop {
        match ran(&a, asked.id, 20_000).await {
            Ran::Done(done) => break done,
            Ran::Waiting | Ran::Running => {}
            other => panic!("unexpected {other:?}"),
        }
    };
    assert!(
        done.output.ends_with("said\n") && done.errors.ends_with("wrong\n"),
        "{done:?}"
    );
    assert_eq!((done.code, done.too_long), (Some(3), false));
    // A yes counts once.
    assert!(human.request(&yes).await.is_err());
    assert_eq!(fs::read_to_string(&mark).unwrap(), "x\n");
    // The result is for the machine where the agent asked.
    let result = Request::Ssh(SshAsk::Result {
        id: asked.id,
        wait_ms: 0,
    });
    assert_eq!(b.code(result).await, "ssh.gone");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_and_what_nobody_can_see_run_nothing() {
    let (a, b, mut human) = ready().await;
    for bad in ["", "ls \u{202e}", "ls\u{1b}[2K", "ls\rx", &"x".repeat(5000)] {
        assert_eq!(a.code(ask(one(), run(bad))).await, "ssh.command", "{bad:?}");
    }
    let mark = b.folder.path().join("mark");
    let command = format!("touch '{}'", mark.display());
    let asked = waits(a.ask(ask(one(), run(&command))).await.unwrap());
    a.ask(answer(asked.id, false, "")).await.unwrap();
    assert_eq!(ran(&a, asked.id, 0).await, Ran::Refused);
    assert_eq!(a.code(ask(one(), run(&command))).await, "change.refused");
    // A folder that is not there, seen only by beta.
    let Change::Run { machine, user, .. } = run("") else {
        unreachable!()
    };
    let elsewhere = Change::Run {
        machine,
        command,
        folder: Some("/no/such/folder".into()),
        user,
    };
    let asked = waits(a.ask(ask(one(), elsewhere)).await.unwrap());
    let yes = answer(asked.id, true, seen(&asked));
    assert_eq!(code(&mut human, yes.clone()).await, "ssh.command");
    // The yes was not written down, so the request is still open.
    shown(&a, asked.id).await;
    // Nor does one count after the Human took back the yes for the machine.
    let forbid = Request::Ssh(SshAsk::Allow {
        machine: "beta".parse().unwrap(),
        allowed: false,
        port: None,
        before: None,
    });
    human.request(&forbid).await.unwrap();
    assert_eq!(code(&mut human, yes).await, "ssh.not_allowed");
    assert!(!mark.exists());
}

async fn send(peer: &murmur_net::Peer, ask: PeerSsh) -> PeerSshReply {
    let json = serde_json::to_string(&PeerWork::Ssh(ask)).unwrap();
    let (mut send, mut receive) = peer.connection.open_bi().await.unwrap();
    say(&mut send, &PeerAsk::Work(json)).await;
    let answer = timeout(PATIENCE, hear::<WorkAnswer>(&mut receive)).await;
    let WorkAnswer::Given(json) = answer.unwrap().unwrap() else {
        panic!("refused");
    };
    match serde_json::from_str(&json).unwrap() {
        PeerWorkReply::Ssh(reply) => reply,
        other => panic!("unexpected {other:?}"),
    }
}

/// Somebody has alpha, and does not follow its rules. They do not know the PIN.
#[tokio::test(flavor = "multi_thread")]
async fn a_stolen_machine_opens_nothing_without_the_pin() {
    let (mut a, b, _human) = ready().await;
    let mark = b.folder.path().join("mark");
    let command = format!("touch '{}'", mark.display());
    let asked = waits(a.ask(ask(one(), run(&command))).await.unwrap());
    shown(&b, asked.id).await;
    a.stop().await;
    let raw = Raw::instead_of(&a);
    let address = b.addresses.lock().unwrap()[1];
    let peer = raw.connect(&b, address).await;
    let _streams = hello(&peer).await;
    let failed = PeerSshReply::Failed;
    let guess = |pin: &str| Secret(pin.into());
    let key = crate::common::sshd::make_key(&a.folder.path().join("one"));
    let (id, key_ask) = (asked.id, |pin| PeerSsh::Connect {
        key: key.clone(),
        pin,
    });
    let wrong = failed(SshProblem::WrongPin);
    assert_eq!(send(&peer, key_ask(guess("0000"))).await, wrong);
    let run_ask = PeerSsh::Run {
        id,
        pin: guess("0000"),
    };
    assert_eq!(send(&peer, run_ask).await, wrong);
    // Guesses are counted, and those of the Human at beta are not used up.
    let mut last = wrong.clone();
    for _ in 0..12 {
        last = send(&peer, key_ask(guess("1111"))).await;
        if last != wrong {
            break;
        }
    }
    assert!(
        matches!(last, PeerSshReply::Failed(SshProblem::PinWait(_))),
        "{last:?}"
    );
    b.unlocked(PIN).await;
    // The result of a command belongs to the machine that asked for it.
    let other = EntryId {
        author: murmur_core::MachineId([9; 32]),
        sequence: 1,
    };
    let result = PeerSsh::Result {
        id: other,
        wait_ms: 0,
    };
    assert_eq!(send(&peer, result).await, failed(SshProblem::Gone));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!mark.exists());
    let file = crate::common::sshd::keys_file(&b);
    assert!(!file.exists() || fs::read_to_string(file).unwrap().is_empty());
}

/// Two yes at the same time, from two machines.
#[tokio::test(flavor = "multi_thread")]
async fn two_answers_run_it_once() {
    let (a, b, mut human) = ready().await;
    let mark = b.folder.path().join("mark");
    let command = format!("echo x >> '{}'", mark.display());
    let asked = waits(a.ask(ask(one(), run(&command))).await.unwrap());
    shown(&b, asked.id).await;
    let mut other = b.unlocked(PIN).await;
    let yes = answer(asked.id, true, seen(&asked));
    let (one, two) = tokio::join!(human.request(&yes), other.request(&yes));
    assert!(one.is_ok() || two.is_ok(), "{one:?} {two:?}");
    loop {
        match ran(&a, asked.id, 20_000).await {
            Ran::Done(_) => break,
            Ran::Waiting | Ran::Running => {}
            other => panic!("unexpected {other:?}"),
        }
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(fs::read_to_string(&mark).unwrap(), "x\n");
    let preview = Request::Change(ChangeAsk::Preview {
        change: run("uptime\nid"),
    });
    let Reply::Outcome(outcome) = a.ask(preview).await.unwrap() else {
        panic!("no outcome");
    };
    assert!(outcome.loosens && outcome.notes[0].contains("uptime ⏎ id"));
}
