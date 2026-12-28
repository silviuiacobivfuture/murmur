//! Questions of Claude Code, as its hooks see them.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::Fake;
use murmur_agent::{Context, HookEvent, Output, handle_hook};
use murmur_client::{Lines, Listener};
use murmur_proto::{Ask, DialogReply, Failure, Pick, Reply, Request};
use serde_json::{Value, json};
use tokio::task::JoinHandle;

const BOTH: [HookEvent; 2] = [HookEvent::Question, HookEvent::Answered];

/// As Claude Code gives it to the hook. The last field is one murmur does not know.
fn input() -> Value {
    json!({
        "session_id": "s1",
        "hook_event_name": "PermissionRequest",
        "tool_name": "AskUserQuestion",
        "tool_input": {
            "questions": [
                {
                    "question": "Which colour?",
                    "header": "Colour",
                    "options": [
                        {"label": "Red, dark", "description": "Like wine"},
                        {"label": "Blue", "description": "Like the sea", "preview": "~~~"},
                    ],
                    "multiSelect": false,
                },
                {
                    "question": "Which sizes?",
                    "header": "Size",
                    "options": [
                        {"label": "Small", "description": ""},
                        {"label": "12\", large", "description": ""},
                    ],
                    "multiSelect": true,
                },
            ],
            "metadata": {"source": "test"},
        },
    })
}

async fn run(event: HookEvent, input: &Value, context: &Context) -> Output {
    handle_hook(event, input.to_string().as_bytes(), context).await
}

fn start(context: &Context) -> JoinHandle<Output> {
    let context = context.clone();
    tokio::spawn(async move { run(HookEvent::Question, &input(), &context).await })
}

fn pick(options: &[u8], other: &str, notes: &str) -> Pick {
    Pick {
        options: options.to_vec(),
        other: other.into(),
        notes: notes.into(),
    }
}

fn opened(fake: &Fake) -> Vec<(String, Ask)> {
    let open = |request: &Request| match request.clone() {
        Request::OpenDialog { key, ask, .. } => Some((key, ask)),
        _ => None,
    };
    fake.state().requests.iter().filter_map(open).collect()
}

async fn until_opened(fake: &Fake, count: usize) {
    for _ in 0..1000 {
        if opened(fake).len() >= count {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no dialog was opened");
}

#[tokio::test]
async fn an_answer_from_murmur_is_given_to_claude() {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    let hook = start(&fake.context);
    until_opened(&fake, 1).await;
    assert!(!hook.is_finished());
    let Ask::Questions(asked) = opened(&fake).remove(0).1 else {
        panic!("not questions")
    };
    assert_eq!((asked[0].several, asked[1].several), (false, true));
    assert_eq!(asked[0].text, "Which colour?");
    assert_eq!(asked[0].options[0].description, "Like wine");
    // Everything that the terminal shows is there.
    assert_eq!(asked[0].options[1].description, "Like the sea\n\n~~~");

    let picks = vec![
        pick(&[0], "", " It fits \n"),
        pick(&[0, 1], "Say \"hi\"", ""),
    ];
    fake.state().dialog_ends = Some(Some(DialogReply::Picks(picks)));
    let output = hook.await.unwrap();
    assert_eq!((output.code, output.stderr.as_str()), (0, ""));
    let mut updated = input()["tool_input"].clone();
    updated["answers"] = json!({
        "Which colour?": "Red, dark",
        "Which sizes?": r#"Small, "12\", large", "Say \"hi\"""#,
    });
    updated["annotations"] = json!({"Which colour?": {"notes": "It fits"}});
    let expected = json!({"hookSpecificOutput": {
        "hookEventName": "PermissionRequest",
        "decision": {"behavior": "allow", "updatedInput": updated},
    }});
    let printed: Value = serde_json::from_str(&output.stdout).unwrap();
    assert_eq!(printed, expected);
}

#[tokio::test]
async fn the_hook_says_nothing_unless_murmur_was_first() {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    let unfit = |picks| Some(DialogReply::Picks(picks));
    for end in [
        None,
        Some(DialogReply::Allow(true)),
        unfit(vec![]),
        unfit(vec![pick(&[0], "", ""), pick(&[7], "", "")]),
        unfit(vec![pick(&[0], "", ""), pick(&[], " ", "")]),
    ] {
        fake.state().dialog_ends = Some(end);
        assert_eq!(start(&fake.context).await.unwrap(), Output::default());
    }
}

#[tokio::test]
async fn the_daemon_hears_what_the_terminal_answered() {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    fake.state().dialog_ends = Some(None);
    start(&fake.context).await.unwrap();
    let mut after = input();
    let answers = json!({"Which colour?": "Blue", "Which sizes?": "Small"});
    // It has the answers here as well if murmur gave them.
    after["tool_input"]["answers"] = answers.clone();
    after["tool_response"] = json!({"questions": [], "answers": answers, "annotations": {}});
    let output = run(HookEvent::Answered, &after, &fake.context).await;
    assert_eq!(output, Output::default());
    let last = fake.state().requests.last().cloned().unwrap();
    let Request::DialogDone {
        ask,
        answers,
        claude_session,
    } = last
    else {
        panic!("unexpected {last:?}")
    };
    assert_eq!((claude_session.as_str(), &ask), ("s1", &opened(&fake)[0].1));
    assert_eq!(answers["Which colour?"], "Blue");
}

/// Claude Code shows the question while the hook runs, but no process may be
/// left behind for a Claude that does not use murmur.
#[tokio::test]
async fn both_hooks_end_at_once_for_a_claude_that_is_not_enabled() {
    let stopped = Fake::stopped();
    let running = Fake::start().await;
    for fake in [&stopped, &running] {
        for event in BOTH {
            let started = Instant::now();
            let output = run(event, &input(), &fake.context).await;
            assert_eq!(output, Output::default(), "{event:?}");
            assert!(started.elapsed() < Duration::from_millis(200), "{event:?}");
        }
        let folder = fake.context.socket.parent().unwrap();
        assert!(!folder.join("instances").exists(), "left a trace");
    }
    assert!(opened(&running).is_empty(), "sent what it asks");
}

#[tokio::test]
async fn other_tools_and_unknown_forms_are_left_alone() {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    let mut other = input();
    other["tool_name"] = "Bash".into();
    let mut unknown = input();
    unknown["tool_input"]["questions"][0]["options"] = json!(["Red", "Blue"]);
    let mut nothing = input();
    nothing["tool_input"] = Value::Null;
    for input in [other, unknown, nothing] {
        for event in BOTH {
            assert_eq!(run(event, &input, &fake.context).await, Output::default());
        }
    }
    assert!(fake.state().requests.is_empty());
}

#[tokio::test]
async fn a_daemon_that_hangs_holds_up_nobody() {
    let fake = Fake::stopped();
    let _silent = Listener::bind(&fake.context.socket).await.unwrap();
    for event in BOTH {
        let started = Instant::now();
        assert_eq!(run(event, &input(), &fake.context).await, Output::default());
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}

/// One from before dialogs knows the agent, but not the request, and says so.
#[tokio::test]
async fn an_older_daemon_ends_the_hook() {
    let fake = Fake::stopped();
    let mut listener = Listener::bind(&fake.context.socket).await.unwrap();
    let daemon = tokio::spawn(async move {
        loop {
            let mut lines = Lines::new(listener.accept().await.unwrap());
            while let Ok(Some(request)) = lines.read::<Value>().await {
                let text = request.to_string();
                let reply = if text.contains("find_agent") || text.contains("FindAgent") {
                    let address = "builder@desk".parse().unwrap();
                    Reply::Enabled { address }
                } else {
                    Reply::Failed(Failure {
                        code: "local.malformed".into(),
                        message: String::new(),
                        why: String::new(),
                        fix: String::new(),
                    })
                };
                lines.write(&reply).await.unwrap();
            }
        }
    });
    for event in BOTH {
        let started = Instant::now();
        assert_eq!(run(event, &input(), &fake.context).await, Output::default());
        assert!(started.elapsed() < Duration::from_secs(1), "{event:?}");
    }
    daemon.abort();
}

#[tokio::test]
async fn a_question_survives_a_restart_of_the_daemon() {
    let mut fake = Fake::start().await;
    fake.enable("s1", "builder");
    let hook = start(&fake.context);
    until_opened(&fake, 1).await;
    fake.stop().await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!hook.is_finished());
    fake.restart().await;
    until_opened(&fake, 2).await;
    let all = opened(&fake);
    assert_eq!(all[0], all[1], "the daemon cannot know it again");
    // The agent is still in its turn.
    assert_eq!(fake.turns(), [(true, false, String::new(), None)]);
    let picks = vec![pick(&[1], "", ""), pick(&[0], "", "")];
    fake.state().dialog_ends = Some(Some(DialogReply::Picks(picks)));
    assert!(
        hook.await
            .unwrap()
            .stdout
            .contains(r#""Which colour?":"Blue""#)
    );

    // Every question has a key of its own.
    start(&fake.context).await.unwrap();
    assert_ne!(opened(&fake)[2].0, all[0].0);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn the_hook_ends_with_claude() {
    let mut fake = Fake::start().await;
    fake.enable("s1", "builder");
    let mut claude = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .unwrap();
    fake.context.claude_pid = Some(claude.id());
    let hook = start(&fake.context);
    until_opened(&fake, 1).await;
    claude.kill().unwrap();
    claude.wait().unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(5), hook).await;
    assert_eq!(ended.unwrap().unwrap(), Output::default());
}
