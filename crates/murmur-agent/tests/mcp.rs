#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{
    DESK, Fake, file, from_agent, item,
    mcp::{Client, meta},
};
use murmur_proto::{Delivery, Event, MachineVersion, Request, Sender, Versions};
use serde_json::{Value, json};
use tokio::io::{BufReader, split};

const TOOLS: [&str; 26] = [
    "status",
    "send",
    "ask_human",
    "inbox",
    "history",
    "save_file",
    "activity",
    "room",
    "context",
    "context_propose",
    "room_change",
    "ask_change",
    "run_on_machine",
    "run_result",
    "templates",
    "template_use",
    "tasks",
    "task_new",
    "task_answer",
    "lead_notes",
    "task_plan",
    "task_check",
    "task_give",
    "task_move",
    "logs",
    "system",
];

#[tokio::test]
async fn modern_clients_are_served_without_a_handshake() {
    let fake = Fake::start().await;
    let mut client = Client::start(&fake.context);
    let found = client.modern("server/discover", json!({})).await;
    let result = &found["result"];
    assert_eq!(result["resultType"], "complete");
    let versions = result["supportedVersions"].as_array().unwrap();
    assert!(versions.contains(&"2026-07-28".into()) && versions.contains(&"2025-11-25".into()));
    let info = &result["_meta"]["io.modelcontextprotocol/serverInfo"];
    assert_eq!(info["name"], "murmur");

    let listed = client.modern("tools/list", json!({})).await;
    let result = &listed["result"];
    assert_eq!(result["resultType"], "complete");
    assert_eq!(
        (&result["ttlMs"], &result["cacheScope"]),
        (&json!(3_600_000), &json!("public"))
    );
    let names: Vec<_> = result["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["name"])
        .collect();
    assert_eq!(names, TOOLS);
    println!("{listed:#}");

    // Metadata is needed on every request, and the version must be known.
    let answer = client.raw("tools/list", json!({})).await;
    assert_eq!(answer["error"]["code"], -32602);
    let meta = json!({"_meta": {
        "io.modelcontextprotocol/protocolVersion": "1900-01-01",
        "io.modelcontextprotocol/clientCapabilities": {},
    }});
    let answer = client.raw("tools/list", meta).await;
    assert_eq!(answer["error"]["code"], -32022);
    assert_eq!(answer["error"]["data"]["requested"], "1900-01-01");
}

#[tokio::test]
async fn older_clients_are_served_after_initialize() {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    let mut client = Client::start(&fake.context);
    let hello = json!({
        "protocolVersion": "2025-11-25", "capabilities": {},
        "clientInfo": {"name": "old", "version": "1"},
    });
    let result = client.raw("initialize", hello).await["result"].clone();
    assert_eq!(result["protocolVersion"], "2025-11-25");
    assert_eq!(result["serverInfo"]["name"], "murmur");
    client
        .write(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
        .await;
    let result = client.raw("tools/list", json!({})).await["result"].clone();
    assert_eq!(result["tools"].as_array().unwrap().len(), TOOLS.len());
    for modern in ["resultType", "ttlMs", "cacheScope"] {
        assert!(result.get(modern).is_none(), "{modern}");
    }
    let call = json!({"name": "status", "arguments": {}});
    let result = client.raw("tools/call", call).await["result"].clone();
    let text = result["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("You are builder@desk."), "{text}");
    assert_eq!(client.raw("ping", json!({})).await["result"], json!({}));

    // Closing stdin is how a client ends the server.
    client.input = None;
    client.output = BufReader::new(split(tokio::io::duplex(1).0).0);
    client.server.await.unwrap().unwrap();
}

/// An agent that waits for an answer, or tries again, helps nobody.
#[tokio::test]
async fn an_agent_is_told_that_a_teammate_waits_for_an_update() {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    let machine = |name: &str, version: &str| MachineVersion {
        machine: name.parse().unwrap(),
        version: Some(version.into()),
        is_newest: version == "0.4.0",
        online: true,
        since: 0,
        waiting: 0,
        human: None,
        update: None,
        went_back: false,
    };
    fake.state().versions = Some(Versions {
        target: "0.4.0".into(),
        machines: vec![machine("desk", "0.4.0"), machine("laptop", "0.3.1")],
        later: false,
        running: false,
    });
    let mut client = Client::start(&fake.context);
    let arguments = json!({"to": "reviewer@laptop", "text": "Look", "why": "It blocks me"});
    let (text, failed) = client.call("send", arguments).await;
    assert!(!failed, "{text}");
    for part in ["until laptop has 0.4.0", "do not send it again"] {
        assert!(text.contains(part), "{text}");
    }
    let (text, _) = client.call("status", json!({})).await;
    let waits = "What you send to it waits until laptop has 0.4.0";
    assert!(text.contains(waits), "{text}");
}

#[tokio::test]
async fn messages_are_sent_as_this_agent() {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    let mut client = Client::start(&fake.context);
    let arguments = json!({
        "to": "reviewer@laptop", "text": "Look", "files": ["a.txt", "/b.txt"],
        "reply_to": "1a1a1a-9", "why": "It blocks the release", "next": "I merge it",
    });
    let (text, failed) = client.call("send", arguments).await;
    assert!(!failed, "{text}");
    assert_eq!(
        text,
        "d0d0d0-7 to reviewer@laptop: awaiting approval by the Human\n"
    );
    let sent = fake.state().requests.pop().unwrap();
    let expected = Request::Send {
        from: Sender::Agent("builder".parse().unwrap()),
        to: "reviewer@laptop".parse().unwrap(),
        text: "Look".into(),
        files: vec!["/work/app/a.txt".into(), "/b.txt".into()],
        reply_to: Some(common::id(common::LAPTOP, 9)),
        why: "It blocks the release".into(),
        next: "I merge it".into(),
        together: false,
    };
    assert_eq!(sent, expected);
    // Asking for the address must not change what others see.
    assert_eq!(fake.state().agents["s1"].activity, "Earlier work");

    for (arguments, code) in [
        (
            json!({"to": "reviewer", "text": "x", "why": "y"}),
            "address.invalid",
        ),
        // The Human could not decide about it.
        (json!({"to": "a@b", "text": "x"}), "tool.arguments"),
        (
            json!({"to": "a@b", "text": "x", "why": " "}),
            "tool.arguments",
        ),
        (json!({"to": "a@b"}), "tool.arguments"),
        (
            json!({"to": "a@b", "text": "x", "why": "y", "sender": "user"}),
            "tool.arguments",
        ),
        (
            json!({"to": "a@b", "text": "x", "why": "y", "reply_to": "nope"}),
            "message.unknown",
        ),
    ] {
        let (text, failed) = client.call("send", arguments).await;
        assert!(
            failed && text.starts_with(&format!("error[{code}]")),
            "{text}"
        );
        assert!(text.contains("\n  fix: "));
    }
}

#[tokio::test]
async fn an_instance_that_is_not_enabled_can_only_look() {
    let mut fake = Fake::start().await;
    let mut client = Client::start(&fake.context);
    let (text, failed) = client.call("status", json!({})).await;
    assert!(!failed && text.contains("not in the murmur room"), "{text}");
    for (tool, arguments) in [
        (
            "send",
            json!({"to": "reviewer@laptop", "text": "x", "why": "y"}),
        ),
        ("ask_human", json!({"question": "x", "why": "y"})),
        ("inbox", json!({})),
        ("history", json!({})),
        ("save_file", json!({"hash": "ab", "folder": "."})),
        ("activity", json!({"activity": "x"})),
        ("room", json!({})),
        ("room_change", json!({"purpose": "x"})),
        ("ask_change", json!({"why": "y", "tasks": true})),
        (
            "run_on_machine",
            json!({"machine": "laptop", "command": "ls", "why": "y"}),
        ),
        ("run_result", json!({"id": "3f2a91c0-7"})),
        ("templates", json!({})),
        ("template_use", json!({"template": "build"})),
        ("tasks", json!({})),
        ("task_give", json!({"task": "SHOP-1", "to": "api@desk"})),
        ("task_move", json!({"task": "SHOP-1", "to": "accept"})),
        ("logs", json!({})),
        ("system", json!({})),
    ] {
        let (text, failed) = client.call(tool, arguments).await;
        assert!(
            failed && text.starts_with("error[agent.not_enabled]"),
            "{tool}: {text}"
        );
    }
    assert!(fake.state().agents.is_empty());
    for forbidden in ["copy", "decide", "set_policy", "approve", "dismiss_agent"] {
        let params = json!({"name": forbidden, "arguments": {}});
        let answer = client.modern("tools/call", params).await;
        assert_eq!(answer["error"]["code"], -32602);
    }
    fake.stop().await;
    let (text, failed) = client.call("status", json!({})).await;
    assert!(failed && text.contains("murmur service start"), "{text}");
}

#[tokio::test]
async fn history_hides_what_the_user_has_not_approved() {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    let mut waiting = from_agent(3, "secret plan");
    waiting.state = Some(Delivery::AwaitingApproval);
    if let Event::Message(message) = &mut waiting.event {
        message.attachments = vec![file("secret.txt")];
    }
    let mut clip = from_agent(1, "");
    clip.event = Event::ClipText("a private clip".into());
    let mut progress = from_agent(2, "");
    progress.event = Event::Progress {
        message: common::id(DESK, 1),
        state: Delivery::Delivered,
    };
    fake.state().approvals = vec![waiting.clone()];
    fake.state().history = vec![waiting, item(2, Sender::User, "hello"), progress, clip];
    let mut client = Client::start(&fake.context);
    let (text, _) = client.call("history", json!({})).await;
    println!("{text}");
    assert!(!text.contains("secret"));
    assert!(text.contains("not shown: waiting for the Human's approval"));
    assert!(text.contains("| hello") && !text.contains("private clip"));
    assert!(text.contains("This is the start of the history."));
    let (text, _) = client.call("history", json!({"limit": 2})).await;
    assert!(text.contains("before \"1798061999002.0\""), "{text}");
    let (text, _) = client.call("status", json!({})).await;
    println!("{text}");
    assert!(
        text.contains("approval: 1") && !text.contains("secret"),
        "{text}"
    );
    // Nor may its file be found by a guessed hash.
    let (text, failed) = client
        .call("save_file", json!({"hash": "ab", "folder": "."}))
        .await;
    assert!(failed && text.starts_with("error[file.hash]"), "{text}");
}

#[tokio::test]
async fn the_other_tools_do_what_they_say() {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    let mut shared = from_agent(1, "");
    if let Event::Message(message) = &mut shared.event {
        message.attachments = vec![file("a.txt")];
    }
    fake.state().history = vec![shared];
    fake.state().ready = vec![from_agent(1, "hi")];
    let mut client = Client::start(&fake.context);
    let (text, _) = client.call("inbox", json!({})).await;
    assert!(text.contains("| hi"), "{text}");
    let (text, _) = client.call("inbox", json!({})).await;
    assert!(text.starts_with("No new messages."), "{text}");
    let (text, _) = client
        .call("save_file", json!({"hash": "abab", "folder": "out"}))
        .await;
    assert!(
        text.starts_with("Saved to \"/work/app/out/a.txt\""),
        "{text}"
    );
    client
        .call("activity", json!({"activity": "Testing"}))
        .await;
    assert_eq!(fake.state().agents["s1"].activity, "Testing");
}

/// Claude Code stopped reading before it had the whole answer.
#[tokio::test]
async fn messages_that_claude_did_not_get_from_a_tool_come_again() {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    fake.state().ready = vec![from_agent(1, "do not lose this")];
    let mut client = Client::with_space(&fake.context, 300);
    let call = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "inbox", "arguments": {}, "_meta": meta()},
    });
    client.call("status", json!({})).await;
    client.write(&call).await;
    let is_asked = |state: &common::State| {
        let mut requests = state.requests.iter();
        requests.any(|request| matches!(request, Request::Receive { .. }))
    };
    let started = std::time::Instant::now();
    while !is_asked(&fake.state()) {
        assert!(started.elapsed().as_secs() < 30, "never asked");
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    // Long enough for the answer to be on its way.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    drop(client);
    let mut client = Client::start(&fake.context);
    let mut text = String::new();
    while !text.contains("| do not lose this") {
        assert!(started.elapsed().as_secs() < 30, "lost: {text}");
        text = client.call("inbox", json!({})).await.0;
    }
}

#[tokio::test]
async fn tools_follow_the_session_of_the_running_claude() {
    let fake = Fake::start().await;
    fake.enable("s1", "builder");
    fake.enable("s2", "docs");
    let mut client = Client::start(&fake.context);
    let hook = |event, input: Value| {
        let context = fake.context.clone();
        async move { murmur_agent::handle_hook(event, input.to_string().as_bytes(), &context).await }
    };
    use murmur_agent::HookEvent::{SessionEnd, SessionStart};
    // The server still has s1 in its environment, but /resume went to s2.
    hook(
        SessionStart,
        json!({"session_id": "s2", "source": "resume"}),
    )
    .await;
    let (text, _) = client.call("status", json!({})).await;
    assert!(text.contains("You are docs@desk."), "{text}");
    // After /clear there is a new session, which nobody enabled.
    hook(SessionEnd, json!({"session_id": "s2", "reason": "clear"})).await;
    hook(SessionStart, json!({"session_id": "s3", "source": "clear"})).await;
    let (text, _) = client.call("status", json!({})).await;
    assert!(text.contains("not in the murmur room"), "{text}");
}

/// Its Claude reads texts of others. So it has no tool that could do harm with them.
#[tokio::test]
async fn the_router_has_two_tools_and_cannot_call_others() {
    let fake = Fake::start().await;
    fake.enable("s1", "router");
    let mut client = Client::for_router(&fake.context);
    let listed = client.modern("tools/list", json!({})).await;
    let tools = listed["result"]["tools"].as_array().unwrap();
    let names: Vec<_> = tools.iter().map(|tool| tool["name"].as_str()).collect();
    assert_eq!(names, [Some("places"), Some("hand_on")]);
    for name in ["send", "ask_change", "task_new", "room_change", "logs"] {
        let params = json!({"name": name, "arguments": {}});
        let answer = client.modern("tools/call", params).await;
        assert!(answer["error"].is_object(), "{name}: {answer}");
    }
}
