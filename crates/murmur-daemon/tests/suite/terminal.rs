//! Terminals in the page, with whole daemons and a real shell: the machine that is opened
//! checks everything, and nobody but the page with the PIN gets one.

use std::{os::unix::fs::PermissionsExt, path::PathBuf, time::Duration};

use murmur_client::Client;
use murmur_proto::*;
use serde_json::{Value, json};

use super::{
    changes::PIN,
    ssh::{allow, code},
};
use crate::common::{pages::*, phone::*, thief::Thief, *};

/// As `murmur_daemon::enter_terminal` does it, which this program cannot be started for.
fn helper(machine: &Machine) -> PathBuf {
    let file = machine.folder.path().join("helper");
    let text = "#!/usr/bin/env python3\n\
        import fcntl, os, signal, sys, termios\n\
        signal.signal(signal.SIGINT, signal.SIG_DFL)\n\
        assert sys.argv[1] == 'terminal-shell'\n\
        os.setsid()\n\
        fcntl.ioctl(0, termios.TIOCSCTTY, 0)\n\
        os.environ['PS1'] = 'ready> '\n\
        os.execv('/bin/sh', ['/bin/sh'])\n";
    std::fs::write(&file, text).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700)).unwrap();
    file
}

/// The page is on alpha, and terminals on both.
async fn ready(away: Duration) -> ([Machine; 2], Browser) {
    let timing = murmur_daemon::Timing {
        terminal_away: away,
        ..quick()
    };
    let mut machines = machines_in::<2>(timing).await;
    machines[0].set_pin(None, Some(PIN)).await;
    machines[1].until("the PIN", |status| status.pin_set).await;
    for machine in &mut machines {
        machine.stop().await;
        machine.terminal = Some(helper(machine));
        std::fs::create_dir_all(machine.folder.path().join("data/home")).unwrap();
        machine.resume().await;
    }
    for machine in &machines {
        machine.until("all online", all_online(2)).await;
    }
    let mut human = machines[0].unlocked(PIN).await;
    let made = human.request(&Request::PairPhone).await.unwrap();
    let Reply::PairCode { url, .. } = made else {
        panic!("no code");
    };
    let code = url.split_once("#pair=").unwrap().1;
    let page = page_of(&machines[0]).await;
    let phone = Browser::redeem(&page, code, "pixel").await.unwrap();
    (machines, phone)
}

async fn act(phone: &Browser, machine: &str, act: Value) -> Result<Value, String> {
    let asked = json!({ "ask": "terminal", "machine": machine, "act": act });
    let (code, answer) = phone.post("/api/asks/ssh", &asked.to_string()).await;
    match code {
        204 => Ok(Value::Null),
        200 => Ok(body(&answer)),
        _ => Err(body(&answer)["code"].as_str().unwrap().into()),
    }
}

fn new() -> Value {
    json!({ "open": { "columns": 90, "rows": 20 } })
}

async fn unlock(phone: &Browser) {
    let body = json!({ "pin": PIN }).to_string();
    assert_eq!(phone.post("/api/unlock", &body).await.0, 204);
}

/// Reads until the text is there. Returns all of it and how far that is.
async fn until(phone: &Browser, machine: &str, id: &str, mut after: u64, text: &str) -> u64 {
    let mut all = String::new();
    for _ in 0..40 {
        let read = json!({ "read": { "id": id, "after": after, "wait_ms": 1000 } });
        let said = act(phone, machine, read).await.unwrap()["said"].clone();
        after = said["next"].as_u64().unwrap();
        all += said["text"].as_str().unwrap();
        if all.contains(text) {
            return after;
        }
    }
    panic!("{text:?} never came: {all:?}");
}

async fn yes(machines: &[Machine; 2]) {
    let mut human = machines[0].unlocked(PIN).await;
    human.request(&allow(None)).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_opens_a_shell_on_another_machine() {
    let (machines, phone) = ready(Duration::from_secs(3)).await;
    assert_eq!(
        act(&phone, "beta", new()).await.unwrap_err(),
        "control.locked"
    );
    unlock(&phone).await;
    assert_eq!(
        act(&phone, "beta", new()).await.unwrap_err(),
        "ssh.not_allowed"
    );
    yes(&machines).await;
    let opened = act(&phone, "beta", new()).await.unwrap()["opened"].clone();
    let id = opened["id"].as_str().unwrap();
    let at = until(&phone, "beta", id, 0, "ready> ").await;
    // The shell has a terminal of its own, with this size.
    let write = |text: &str| json!({ "write": { "id": id, "text": text } });
    act(&phone, "beta", write("stty size; tty; echo é$((6*7))\r"))
        .await
        .unwrap();
    let at = until(&phone, "beta", id, at, "é42").await;
    act(
        &phone,
        "beta",
        json!({ "size": { "id": id, "columns": 60, "rows": 9 } }),
    )
    .await
    .unwrap();
    act(&phone, "beta", write("stty size\r")).await.unwrap();
    let at = until(&phone, "beta", id, at, "9 60").await;
    // Ctrl+C reaches what runs in it.
    act(&phone, "beta", write("sleep 60; echo not\r"))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    act(&phone, "beta", write("\u{3}")).await.unwrap();
    act(&phone, "beta", write("echo af$((1+1))ter\r"))
        .await
        .unwrap();
    let at = until(&phone, "beta", id, at, "af2ter").await;

    // No other machine and no other program can use it, even with the ID.
    assert_eq!(
        act(&phone, "alpha", write("x")).await.unwrap_err(),
        "ssh.not_allowed"
    );
    let direct = Request::Ssh(SshAsk::Terminal {
        machine: "beta".parse().unwrap(),
        act: TerminalAsk::Write {
            id: id.into(),
            text: "x".into(),
        },
    });
    let mut human = machines[0].unlocked(PIN).await;
    assert_eq!(code(&mut human, direct.clone()).await, "ssh.not_the_page");
    let mut agent = Client::connect(&machines[0].socket()).await.unwrap();
    assert_eq!(code(&mut agent, direct).await, "ssh.not_the_page");

    act(&phone, "beta", write("exit\r")).await.unwrap();
    let read = json!({ "read": { "id": id, "after": at, "wait_ms": 5000 } });
    let mut said = act(&phone, "beta", read).await.unwrap()["said"].clone();
    while said["ended"] != true {
        let read = json!({ "read": { "id": id, "after": said["next"], "wait_ms": 5000 } });
        said = act(&phone, "beta", read).await.unwrap()["said"].clone();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn it_ends_when_the_page_goes_and_when_the_yes_ends() {
    let (machines, phone) = ready(Duration::from_secs(6)).await;
    unlock(&phone).await;
    yes(&machines).await;
    let opened = act(&phone, "beta", new()).await.unwrap()["opened"].clone();
    let id = opened["id"].as_str().unwrap();
    until(&phone, "beta", id, 0, "ready> ").await;
    act(&phone, "beta", new()).await.unwrap();
    assert_eq!(
        act(&phone, "beta", new()).await.unwrap_err(),
        "ssh.terminals_full"
    );
    tokio::time::sleep(Duration::from_secs(9)).await;
    let read = json!({ "read": { "id": id, "after": 0 } });
    assert_eq!(
        act(&phone, "beta", read).await.unwrap_err(),
        "ssh.terminal_gone"
    );
    let opened = act(&phone, "beta", new()).await.unwrap()["opened"].clone();
    let read = json!({ "read": { "id": opened["id"], "after": 0 } });
    act(&phone, "beta", read.clone()).await.unwrap();
    let forbid = Request::Ssh(SshAsk::Allow {
        machine: "beta".parse().unwrap(),
        allowed: false,
        port: None,
        before: None,
        password: None,
    });
    machines[0].ask(forbid).await.unwrap();
    assert_eq!(
        act(&phone, "beta", read.clone()).await.unwrap_err(),
        "ssh.not_allowed"
    );
    yes(&machines).await;
    assert_eq!(
        act(&phone, "beta", read).await.unwrap_err(),
        "ssh.terminal_gone"
    );
}

/// A member that somebody took does not know the PIN.
#[tokio::test(flavor = "multi_thread")]
async fn a_stolen_machine_gets_none() {
    let ([mut a, b], _) = ready(Duration::from_secs(3)).await;
    let mut human = a.unlocked(PIN).await;
    human.request(&allow(None)).await.unwrap();
    drop(human);
    let thief = Thief::takes(&mut a, &b).await;
    let open = PeerAsked::Ssh(PeerSsh::Terminal(TerminalAsk::Open {
        columns: 80,
        rows: 24,
    }));
    for typed in [None, Some((Knows::Pin, "0000"))] {
        let answer = thief.ask(&open, typed).await;
        assert!(
            matches!(
                answer,
                PeerAnswer::Unproven(ProofProblem::Missing | ProofProblem::WrongPin)
            ),
            "{answer:?}"
        );
    }
}
