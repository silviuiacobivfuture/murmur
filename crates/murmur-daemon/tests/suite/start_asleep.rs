//! Claude Code puts a Claude without a terminal to sleep. murmur wakes it.

use std::time::Duration;

use murmur_core::Recipient;
use murmur_proto::{AgentStatus, Leading, Request, Sender};
use tokio::task::JoinHandle;

use crate::common::{
    Machine,
    claude::{Claude, NEW, human, is_away, led, offline, quick, status_of, turn},
};

const NAME: &str = "lead";

fn say(text: &str) -> Request {
    Request::Send {
        from: Sender::User,
        to: Recipient::Agent("lead@beta".parse().unwrap()),
        text: text.into(),
        files: vec![],
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: false,
    }
}

/// The hook that waits for messages.
async fn waiting(machine: &Machine) -> JoinHandle<()> {
    let mut client = machine.client().await;
    let request = Request::Wait {
        claude_session: NEW.into(),
    };
    let hook = tokio::spawn(async move {
        let _ = client.request(&request).await;
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    hook
}

fn woken(claude: &Claude) -> usize {
    claude.calls(&format!("--resume {NEW} --bg")).len()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_wakes_one_that_sleeps_and_never_copies_one_that_runs() {
    let (a, b, claude) = led().await;
    let hook = waiting(&b).await;
    claude.is_running(false);
    hook.abort();
    // Its hook is gone, and it is not.
    claude.until_called("agents", 1).await;
    tokio::time::sleep(quick().missing * 3).await;
    for machine in [&a, &b] {
        let status = machine.status().await;
        assert_eq!(status.roles.leading, Leading::Here);
        assert_eq!(status_of(&status, NAME), Some(AgentStatus::Idle));
    }
    assert_eq!(woken(&claude), 0, "nothing waits for it");

    let text = "deploy with the key 1234";
    human(&a, say(text)).await.unwrap();
    claude
        .until_called(&format!("--resume {NEW} --bg"), 1)
        .await;
    claude.is_running(true);
    let call = &claude.calls("--resume")[0];
    assert!(
        !call.contains(text) && !call.contains("--settings"),
        "{call}"
    );
    b.ask(turn(NEW, true)).await.unwrap();
    assert_eq!(b.receive(NEW).await.len(), 1);
    b.ask(turn(NEW, false)).await.unwrap();

    // It runs, and its hook only did not come back yet.
    let looked = claude.calls("agents").len();
    human(&a, say("again")).await.unwrap();
    claude.until_called("agents", looked + 1).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(woken(&claude), 1);
    assert_eq!(b.receive(NEW).await.len(), 1);
}

/// To wake one starts a Claude, so it ends with the yes for that.
#[tokio::test(flavor = "multi_thread")]
async fn none_wakes_after_the_human_took_back_the_yes() {
    let (a, b, claude) = led().await;
    claude.is_running(false);
    let allow = |allowed| Request::AllowStart { allowed };
    human(&b, allow(false)).await.unwrap();
    human(&a, say("hello")).await.unwrap();
    tokio::time::sleep(quick().missing * 2 + Duration::from_secs(4)).await;
    assert_eq!(woken(&claude), 0);
    // It still gets the message, once that is allowed again.
    human(&b, allow(true)).await.unwrap();
    claude.until_called("--resume", 1).await;
}

/// Seen with the real one: for a moment, its list has another long ID for it.
#[tokio::test(flavor = "multi_thread")]
async fn one_that_wakes_up_is_not_taken_for_a_copy() {
    let (a, b, claude) = led().await;
    claude.is_running(false);
    let other = r#"[{"pid":7,"id":"1a2b3c4d","sessionId":"bcb439a1-0","status":"idle"}]"#;
    claude.set("sessions.next", other);
    human(&a, say("hello")).await.unwrap();
    claude.until_called("--resume", 1).await;
    // The message still waits, so murmur looks again, and must know it.
    let looked = claude.calls("agents").len();
    claude.until_called("agents", looked + 1).await;
    tokio::time::sleep(quick().missing * 2).await;
    assert!(claude.calls("stop").is_empty(), "{}", claude.read("log"));
    assert_eq!(woken(&claude), 1);
    assert_eq!(b.status().await.roles.leading, Leading::Here);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_that_was_made_after_all_is_ended() {
    let (a, b, claude) = led().await;
    claude.set("id", "99887766");
    // Between the look and the start, somebody opened it in a terminal.
    claude.set(
        "sessions",
        &format!(
            r#"[{{"id":"1a2b3c4d","sessionId":"{NEW}"}},
                {{"id":"99887766","sessionId":"99887766-1","pid":8}}]"#
        ),
    );
    human(&a, say("hello")).await.unwrap();
    claude.until_called("stop 99887766", 1).await;
    assert!(claude.calls("stop 1a2b3c4d").is_empty());
    assert_eq!(b.receive(NEW).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_was_ended_stays_so_until_the_human_wants_it_back() {
    let (a, b, claude) = led().await;
    claude.is_running(false);
    b.ask(offline(NEW)).await.unwrap();
    human(&a, say("hello")).await.unwrap();
    let status = a.until("it is gone", is_away).await;
    let Leading::Away { restartable, .. } = status.roles.leading else {
        panic!("it is there");
    };
    assert!(restartable);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(woken(&claude), 0);

    let restart = Request::RestartAgent {
        agent: "lead@beta".parse().unwrap(),
    };
    human(&a, restart).await.unwrap();
    claude
        .until_called(&format!("--resume {NEW} --bg"), 1)
        .await;
    a.until("it is back", |s| s.roles.leading == Leading::Here)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_restart_murmur_finds_out_what_became_of_it() {
    let (a, mut b, claude) = led().await;
    claude.is_running(false);
    b.stop().await;
    b.resume().await;
    b.until("it sleeps", |s| {
        status_of(s, NAME) == Some(AgentStatus::Idle)
    })
    .await;
    assert_eq!(woken(&claude), 0);

    // Claude Code does not know it any more, so nobody can wake it.
    claude.set("sessions", "[]");
    b.stop().await;
    b.resume().await;
    a.until("it is gone", is_away).await;
    human(&a, say("hello")).await.unwrap();
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(woken(&claude), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_is_given_up_after_some_attempts() {
    let (a, b, claude) = led().await;
    claude.is_running(false);
    claude.set("broken", "");
    human(&a, say("hello")).await.unwrap();
    let is_off = |s: &murmur_proto::Status| status_of(s, NAME) == Some(AgentStatus::Offline);
    b.until("it is given up", is_off).await;
    assert_eq!(woken(&claude), 3);
    a.until("the Human is asked", is_away).await;
}

/// Its process ends when it is put to sleep, which does not close it.
#[tokio::test(flavor = "multi_thread")]
async fn one_whose_process_ended_is_asked_for_and_not_closed() {
    use murmur_client::instances::{Note, folder, started};

    let (_a, b, claude) = led().await;
    let mut process = std::process::Command::new("sleep")
        .arg("600")
        .spawn()
        .unwrap();
    let note = Note {
        claude_session: NEW.into(),
        title: None,
        started: started(process.id()),
    };
    let folder = folder(&b.socket()).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{}.json", process.id()));
    std::fs::write(file, serde_json::to_vec(&note).unwrap()).unwrap();
    b.ask(turn(NEW, true)).await.unwrap();
    tokio::time::sleep(Duration::from_secs(5)).await;
    let looked = claude.calls("agents").len();
    assert_eq!(
        status_of(&b.status().await, NAME),
        Some(AgentStatus::Working)
    );

    claude.is_running(false);
    process.kill().unwrap();
    process.wait().unwrap();
    claude.until_called("agents", looked + 1).await;
    b.until("it sleeps", |s| {
        status_of(s, NAME) == Some(AgentStatus::Idle)
    })
    .await;
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert_eq!(status_of(&b.status().await, NAME), Some(AgentStatus::Idle));
}
