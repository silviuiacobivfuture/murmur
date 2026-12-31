//! Claude helps to write a text: here, on the machine of the agent, or where there is a
//! Claude. A stand-in answers instead of it.

use std::time::Duration;

use murmur_client::ClientError;
use murmur_proto::*;
use tokio::time::timeout;

use super::contexts::{agent, info, set, show, until_agent, until_text};
use crate::common::{claude::*, *};

const ANSWER: &str =
    r#"{"is_error":false,"structured_output":{"text":"You test first.","note":"Done."}}"#;

fn help(id: &str, of: ContextOf, folder: bool) -> HelpAsk {
    HelpAsk {
        id: id.into(),
        of,
        text: "Be brief.".into(),
        wish: "a private wish".into(),
        turns: vec![HelpTurn {
            wish: "before".into(),
            text: "Be".into(),
        }],
        facts: true,
        folder,
    }
}

fn helped(reply: Result<Reply, ClientError>) -> HelpText {
    match reply {
        Ok(Reply::Context(ContextReply::Help(text))) => text,
        other => panic!("unexpected {other:?}"),
    }
}

async fn ask(machine: &Machine, ask: HelpAsk) -> Result<Reply, ClientError> {
    human(machine, Request::Context(ContextAsk::Help(ask))).await
}

/// `alpha` has no Claude Code. `beta` has one, and the agent `two`. There is a PIN.
async fn machines() -> (Machine, Machine, Claude) {
    let (a, mut b) = pair().await;
    let claude = Claude::install(&mut b, quick()).await;
    claude.set("choice", ANSWER);
    a.enable("sa", "one").await;
    b.until("a lead", |status| status.lead.is_some()).await;
    let folder = b.folder.path().join("project");
    std::fs::create_dir(&folder).unwrap();
    let enable = Request::EnableAgent {
        claude_session: "sb".into(),
        name: None,
        title: Some("two".into()),
        folder,
        switch: false,
    };
    b.ask(enable).await.unwrap();
    until_agent(&a, "two").await;
    a.ask(set(ContextOf::Global, "the global text", None))
        .await
        .unwrap();
    until_text(&b, ContextOf::Global, "the global text").await;
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    a.until("both online", all_online(2)).await;
    human(&b, Request::AllowStart { allowed: true })
        .await
        .unwrap();
    (a, b, claude)
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_writes_on_the_right_machine_and_nothing_is_saved() {
    let (a, b, claude) = machines().await;
    let locked = Request::Context(ContextAsk::Help(help("h", ContextOf::Room, false)));
    assert_eq!(b.code(locked).await, "control.locked");
    assert!(claude.calls("-p").is_empty());

    // `alpha` has no Claude, so the other machine is asked.
    for machine in [&b, &a] {
        let text = helped(ask(machine, help("h", ContextOf::Room, false)).await);
        assert_eq!(
            (text.text.as_str(), text.note.as_str()),
            ("You test first.", "Done.")
        );
        assert_eq!(text.machine.as_str(), "beta");
        let asked: serde_json::Value = serde_json::from_str(&claude.read("asked")).unwrap();
        assert_eq!(asked["wish"], "a private wish");
        assert_eq!(asked["present_text"], "Be brief.");
        assert_eq!(asked["earlier"][0]["wish"], "before");
        assert_eq!(asked["facts"]["text_for_all_agents"], "the global text");
        let agents = asked["facts"]["agents"].as_array().unwrap().iter();
        let agents: Vec<_> = agents.map(|agent| &agent["address"]).collect();
        assert!(agents.contains(&&"two@beta".into()), "{agents:?}");
    }
    let calls = claude.read("log");
    assert!(!calls.contains("private wish"), "{calls}");
    assert!(calls.contains("--safe-mode") && !calls.contains("Read,Glob,Grep"));
    assert!(info(a.ask(show(ContextOf::Room)).await).versions.is_empty());

    // The folder of an agent is read where it is, and only there.
    let text = helped(ask(&a, help("h", agent("two@beta"), true)).await);
    assert_eq!(text.machine.as_str(), "beta");
    assert!(claude.read("folder").trim().ends_with("project"));
    let calls = claude.read("log");
    assert!(calls.contains("--restricted --tools Read,Glob,Grep"));
    let code = async |of, folder| {
        let refused = ask(&a, help("h", of, folder)).await;
        refused.unwrap_err().failure().code
    };
    assert_eq!(code(ContextOf::Room, true).await, "context.no_folder");
    assert_eq!(code(agent("one@alpha"), true).await, "context.no_claude");

    claude.set(
        "choice",
        r#"{"is_error":true,"result":"Not logged in · Please run /login"}"#,
    );
    assert_eq!(code(agent("two@beta"), true).await, "context.not_logged_in");
    claude.set("broken", "");
    let refused = ask(&b, help("h", ContextOf::Room, false)).await;
    let failure = refused.unwrap_err().failure();
    assert_eq!(failure.code, "context.help_failed");
    assert!(failure.message.contains("no space left"));
}

/// By another client, or by leaving. Both also end it on the other machine.
#[tokio::test(flavor = "multi_thread")]
async fn help_ends_when_nobody_wants_it_any_more() {
    let (a, _b, claude) = machines().await;
    claude.set("slow", "");
    let began = async |count: usize| {
        let began = async {
            while claude.read("began").lines().count() < count {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        timeout(PATIENCE, began).await.unwrap();
    };
    let stop = async {
        began(1).await;
        let id = "one".into();
        a.ask(Request::Context(ContextAsk::StopHelp { id }))
            .await
            .unwrap();
    };
    let long = ask(&a, help("one", ContextOf::Room, false));
    let (stopped, ()) = tokio::join!(long, stop);
    assert_eq!(stopped.unwrap_err().failure().code, "context.help_stopped");

    let gone = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::select! {
            reply = ask(&a, help("two", ContextOf::Room, false)) => panic!("{reply:?}"),
            () = began(2) => {}
        }
    });
    gone.await.unwrap();
    // It would be refused as long as the one before runs there.
    claude.unset("slow");
    let again = async {
        loop {
            match ask(&a, help("two", ContextOf::Room, false)).await {
                Err(error) if error.failure().code == "context.help_busy" => {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                reply => return helped(reply),
            }
        }
    };
    assert_eq!(
        timeout(Duration::from_secs(10), again).await.unwrap().note,
        "Done."
    );
}

/// It runs Claude there, with the login and at the cost of the Human.
#[tokio::test(flavor = "multi_thread")]
async fn help_on_another_machine_needs_what_a_start_needs() {
    let (mut a, b, claude) = machines().await;
    let runs = || claude.calls("-p").len();
    let allow = |allowed| Request::AllowStart { allowed };
    human(&b, allow(false)).await.unwrap();
    for (of, folder) in [(ContextOf::Room, false), (agent("two@beta"), true)] {
        let refused = ask(&a, help("h", of, folder)).await.unwrap_err();
        assert_eq!(refused.failure().code, "start.not_allowed");
    }
    assert_eq!(runs(), 0);
    // On the machine itself it stays as it is.
    helped(ask(&b, help("h", ContextOf::Room, false)).await);
    assert_eq!(runs(), 1);

    // With the yes, a stolen machine still needs the PIN.
    human(&b, allow(true)).await.unwrap();
    let thief = thief::Thief::takes(&mut a, &b).await;
    let asked = PeerAsked::Help(PeerHelp {
        ask: help("h", ContextOf::Room, false),
        facts: None,
    });
    for typed in [None, Some((Knows::Pin, "0000"))] {
        let answer = thief.ask(&asked, typed).await;
        assert!(matches!(answer, PeerAnswer::Unproven(_)), "{answer:?}");
    }
    assert_eq!(runs(), 1);
    let answer = thief.ask(&asked, Some((Knows::Pin, PIN))).await;
    assert!(matches!(answer, PeerAnswer::Help(_)), "{answer:?}");
}
