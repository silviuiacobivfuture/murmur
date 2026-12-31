//! Commands that agents ask for: the Human answers each one, and the machine that
//! runs it believes nobody else.

use std::{fs, time::Duration};

use murmur_client::Client;
use murmur_proto::{
    Author, Change, ChangeAsk, ChangeInfo, EntryId, Event, Knows, NamedChange, Packed, PeerAnswer,
    PeerAsked, PeerSsh, PeerSshReply, ProofProblem, Ran, Reply, Request, SshAsk, SshProblem,
};

use super::{
    changes::{PIN, answer, ask, one, seen, waits},
    ssh::{allow, code, with_pin},
};
use crate::common::{Machine, PASSWORD, all_online, raw, thief::Thief};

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
    human.request(&allow(None)).await.unwrap();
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
        password: None,
    });
    human.request(&forbid).await.unwrap();
    assert_eq!(code(&mut human, yes).await, "ssh.not_allowed");
    assert!(!mark.exists());
}

/// Somebody has alpha, and does not follow its rules. They do not know the PIN.
#[tokio::test(flavor = "multi_thread")]
async fn a_stolen_machine_opens_nothing_without_the_pin() {
    let (mut a, b, _human) = ready().await;
    let mark = b.folder.path().join("mark");
    let command = format!("touch '{}'", mark.display());
    let asked = waits(a.ask(ask(one(), run(&command))).await.unwrap());
    shown(&b, asked.id).await;
    let thief = Thief::takes(&mut a, &b).await;
    let key = crate::common::sshd::make_key(&a.folder.path().join("one"));
    let connect = PeerAsked::Ssh(PeerSsh::Connect { key });
    let change = Change::Run {
        machine: raw::Raw::id_of(&b),
        command,
        folder: None,
        user: "me".into(),
    };
    let run = PeerAsked::Ssh(PeerSsh::Run {
        id: asked.id,
        change,
    });
    for ask in [&connect, &run] {
        let missing = PeerAnswer::Unproven(ProofProblem::Missing);
        assert_eq!(thief.ask(ask, None).await, missing);
        let wrong = PeerAnswer::Unproven(ProofProblem::WrongPin);
        assert_eq!(thief.ask(ask, Some((Knows::Pin, "0000"))).await, wrong);
    }
    // Guesses are counted, and those of the Human at beta are not used up.
    let mut last = PeerAnswer::Done;
    for _ in 0..12 {
        last = thief.ask(&connect, Some((Knows::Pin, "1111"))).await;
        if last != PeerAnswer::Unproven(ProofProblem::WrongPin) {
            break;
        }
    }
    let is_wait = matches!(last, PeerAnswer::Unproven(ProofProblem::Wait(_)));
    assert!(is_wait, "{last:?}");
    b.unlocked(PIN).await;
    // The result of a command belongs to the machine that asked for it.
    let id = EntryId {
        author: murmur_core::MachineId([9; 32]),
        sequence: 1,
    };
    let result = PeerAsked::Ssh(PeerSsh::Result { id, wait_ms: 0 });
    let gone = PeerAnswer::Ssh(PeerSshReply::Failed(SshProblem::Gone));
    assert_eq!(thief.ask(&result, None).await, gone);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!mark.exists());
    let file = crate::common::sshd::keys_file(&b);
    assert!(!file.exists() || fs::read_to_string(file).unwrap().is_empty());
}

/// Alpha was taken. It signs two requests with one number: beta gets one that does harm,
/// and gamma, where the Human sits, gets a harmless one.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_counts_only_for_the_command_that_was_shown() {
    let (mut a, b, _human) = ready().await;
    let c = Machine::start(&a.addresses).await;
    c.join("gamma", PASSWORD).await.unwrap();
    for machine in [&a, &b, &c] {
        machine.until("all online", all_online(3)).await;
    }
    c.until("the PIN", |status| status.pin_set).await;
    let mut human = c.unlocked(PIN).await;
    let look = Request::Ssh(SshAsk::Look {
        machine: "beta".parse().unwrap(),
    });
    let Reply::Ssh(info) = human.request(&look).await.unwrap() else {
        panic!("no answer");
    };
    let mark = b.folder.path().join("mark");
    let asks = |command: String| Event::ChangeAsked {
        by: Author::Agent("one".parse().unwrap()),
        why: "w".into(),
        change: Packed::new(&Change::Run {
            machine: raw::Raw::id_of(&b),
            command,
            folder: None,
            user: info.user.clone(),
        })
        .unwrap(),
    };
    let dangerous = format!("touch '{}'", mark.display());
    let harm = [asks(dangerous.clone())];
    let harmless = [asks("true".into())];
    let mut to_beta = Thief::takes(&mut a, &b).await;
    let mut to_gamma = Thief::connects(&a, &c).await;
    let after = to_beta.last().max(to_gamma.last());
    let command = |info: &ChangeInfo| match &info.change {
        Some(Change::Run { command, .. }) => command.clone(),
        other => panic!("unexpected {other:?}"),
    };
    // One of the two can tell the other before the thief does. Then it needs another try.
    let mut split = None;
    for after in after..after + 10 {
        tokio::join!(
            to_beta.writes_after(&a, after, &harm),
            to_gamma.writes_after(&a, after, &harmless)
        );
        let id = EntryId {
            author: raw::Raw::id_of(&a),
            sequence: after + 1,
        };
        let at_beta = shown(&b, id).await;
        let at_gamma = shown(&c, id).await;
        if command(&at_beta) == dangerous && command(&at_gamma) == "true" {
            split = Some((id, at_gamma));
            break;
        }
    }
    let (id, at_gamma) = split.expect("both always had the same command");
    let yes = answer(id, true, seen(&at_gamma));
    assert_eq!(code(&mut human, yes).await, "ssh.other_request");
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!mark.exists());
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
