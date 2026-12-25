#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{LAPTOP, World, daemon, empty, file, item, label, message, refuse, status};
use murmur_core::Policy;
use murmur_proto::{Delivery, EntryId, Event, Reply, Request, Scope, Sender, Sent, Status};

fn sent(state: Delivery) -> Reply {
    let to = "reviewer@laptop".parse().unwrap();
    let id = message(9, "").id;
    Reply::Sent {
        messages: vec![Sent { id, to, state }],
    }
}

#[tokio::test]
async fn send_takes_text_files_and_teams() {
    let mut world = World::new();
    std::fs::write(world.folder.path().join("a b.png"), "x").unwrap();
    let line = [
        "send",
        "@core",
        "look at this",
        "--file",
        "a b.png",
        "-f",
        "a b.png",
    ];
    let code = world.run(&line, |_| sent(Delivery::Queued)).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let Request::Send {
        from,
        to,
        text,
        files,
        ..
    } = &world.changes()[0]
    else {
        panic!()
    };
    assert_eq!((from, to.to_string().as_str()), (&Sender::User, "@core"));
    assert_eq!(text, "look at this");
    assert_eq!(files, &vec![world.folder.path().join("a b.png"); 2]);
    assert!(
        world
            .out
            .text()
            .contains("goes out when laptop is reachable")
    );
}

#[tokio::test]
async fn send_reads_standard_input_and_reports_rejection() {
    let mut world = World::new();
    world.stdin("line one\nline two\n");
    let line = ["send", "reviewer@laptop"];
    assert_eq!(world.run(&line, |_| sent(Delivery::Rejected)).await, 1);
    let Request::Send { text, .. } = &world.changes()[0] else {
        panic!()
    };
    assert_eq!(text, "line one\nline two\n");
    assert!(world.out.text().contains("✗ rejected"));
}

#[tokio::test]
async fn send_stops_silly_mistakes_before_the_daemon() {
    for (line, code) in [
        (&["send", "reviewer", "hi"][..], "address.invalid"),
        (&["send", "a@b", "  "], "message.empty"),
        (&["send", "a@b"], "message.empty"),
        (&["send", "a@b", "hi", "--file", "missing"], "file.unusable"),
        (&["send", "a@b", "hi", "--file", "."], "file.unusable"),
        (&["send"], "cli.usage"),
        (&["sned", "a@b"], "cli.usage"),
    ] {
        let mut world = World::new();
        assert_ne!(world.run(line, |_| Reply::Done).await, 0, "{line:?}");
        let shown = world.err.text();
        assert!(shown.contains(code), "{line:?}: {shown}");
        assert!(shown.contains("why:") && shown.contains("fix:"));
        assert_eq!(world.changes(), []);
    }
}

#[tokio::test]
async fn an_agent_cannot_send_as_the_user_by_accident() {
    let mut world = World::new();
    world.env.inside_claude = true;
    let line = ["send", "reviewer@laptop", "hi"];
    assert_eq!(world.run(&line, |_| sent(Delivery::Ready)).await, 2);
    assert!(world.err.text().contains("agent.unnamed"));
    let line = ["send", "reviewer@laptop", "hi", "--as", "builder"];
    assert_eq!(world.run(&line, |_| sent(Delivery::Ready)).await, 0);
    let Request::Send { from, .. } = &world.changes()[0] else {
        panic!()
    };
    assert_eq!(*from, Sender::Agent(label("builder")));
}

#[tokio::test]
async fn text_from_other_machines_cannot_control_the_terminal() {
    let items = vec![
        item(
            3,
            Event::ClipText("clip\x1b]0;title\x07\u{202e}x".into()),
            None,
        ),
        item(
            2,
            Event::ClipFiles(vec![file(1, "../\x1b[2Jevil.png")]),
            None,
        ),
        message(1, "hello\x1b[31m\r\nsecond"),
    ];
    let mut state = status();
    state.machines[0].agents[0].title = "bad\x1b[2Jtitle".into();
    state.machines[0].agents[0].activity = "bad\x07\nactivity".into();
    for line in [
        "history",
        "inbox",
        "clip",
        "files",
        "approvals",
        "status",
        "agents",
    ] {
        for width in [None, Some(60)] {
            let mut world = World::new();
            world.env.width = width;
            let reply = daemon(state.clone(), items.clone());
            assert_eq!(world.run(&[line], reply).await, 0);
            let text = world.out.text();
            let bad = |c: char| c.is_control() && c != '\n' || c == '\u{202e}';
            assert!(!text.chars().any(bad), "{line}: {text:?}");
        }
    }
}

#[tokio::test]
async fn every_view_has_json_and_fits_a_narrow_terminal() {
    let items = vec![
        message(2, "a message"),
        item(1, Event::ClipText("clip".into()), None),
    ];
    for line in [
        "status",
        "agents",
        "machines",
        "teams",
        "policy",
        "history",
        "inbox",
        "clip",
        "files",
        "transfers",
        "approvals",
        "web",
        "service",
        "explain",
    ] {
        let mut world = World::new();
        let reply = daemon(status(), items.clone());
        assert_eq!(world.run(&["--json", line], reply).await, 0, "{line}");
        assert!(!world.json().is_null());
        for width in [44, 80] {
            let mut world = World::new();
            world.env.width = Some(width);
            let reply = daemon(status(), items.clone());
            assert_eq!(world.run(&[line], reply).await, 0, "{line}");
            for shown in world.out.text().lines() {
                assert!(shown.chars().count() <= width, "{line} at {width}: {shown}");
            }
        }
    }
}

#[tokio::test]
async fn without_a_session_views_say_how_to_start() {
    for line in [
        "status", "agents", "machines", "teams", "policy", "history", "inbox",
    ] {
        let mut world = World::new();
        assert_eq!(world.run(&[line], daemon(empty(), vec![])).await, 0);
        assert!(world.out.text().contains("murmur setup"), "{line}");
    }
}

#[tokio::test]
async fn agents_on_unreachable_machines_are_never_shown_as_working() {
    let mut world = World::new();
    world.run(&["agents"], daemon(status(), vec![])).await;
    let text = world.out.text();
    let line = text
        .lines()
        .find(|l| l.contains("reviewer@laptop"))
        .unwrap();
    assert!(
        line.contains("unreachable") && !line.contains("● working"),
        "{line}"
    );
    assert!(text.contains("Build the parser  builder@desk"), "{text}");
    // Without a title, the name takes its place.
    assert!(
        text.lines()
            .any(|l| l.starts_with("notes ") && l.contains("notes@desk"))
    );
}

#[tokio::test]
async fn approvals_are_answered_by_short_id() {
    let mut world = World::new();
    let line = ["approvals", "allow", "bbbbbb-7"];
    let mut state = status();
    let Event::Message(message) = &mut state.approvals[0].event else {
        panic!()
    };
    message.to = "reviewer@laptop".parse().unwrap();
    assert_eq!(world.run(&line, daemon(state, vec![])).await, 0);
    let message = EntryId {
        author: LAPTOP,
        sequence: 7,
    };
    assert_eq!(
        world.changes(),
        [Request::Decide {
            message,
            allow: true,
            note: String::new()
        }]
    );
    assert!(
        world.out.text().contains("laptop is offline"),
        "{}",
        world.out.text()
    );

    // One wrong ID changes nothing.
    let mut world = World::new();
    let line = ["approvals", "deny", "bbbbbb-7", "bbbbbb-8"];
    assert_eq!(world.run(&line, daemon(status(), vec![])).await, 1);
    assert_eq!(world.changes(), []);
}

#[tokio::test]
async fn policies_apply_to_any_machine_or_agent() {
    let machine = |name: &str| Scope::Machine(label(name));
    let agent = |name: &str| Scope::Agent(name.parse().unwrap());
    for (line, scope, policy) in [
        (
            &["policy", "set", "auto"][..],
            machine("desk"),
            Some(Policy::Auto),
        ),
        (
            &["policy", "set", "block", "laptop"],
            machine("laptop"),
            Some(Policy::Block),
        ),
        (
            &["policy", "clear", "reviewer@laptop"],
            agent("reviewer@laptop"),
            None,
        ),
    ] {
        let mut world = World::new();
        assert_eq!(world.run(line, daemon(status(), vec![])).await, 0);
        assert_eq!(world.changes(), [Request::SetPolicy { scope, policy }]);
        let offline = line.last().unwrap().contains("laptop");
        assert_eq!(world.out.text().contains("is offline"), offline);
    }
    let mut world = World::new();
    assert_eq!(world.alone(&["policy", "set", "yolo"]).await, 2);
    assert!(world.err.text().contains("policy.unknown"));
}

#[tokio::test]
async fn destructive_commands_ask_first() {
    for line in [
        &["leave"][..],
        &["machines", "remove", "laptop"],
        &["agents", "remove", "reviewer@laptop"],
        &["web", "revoke", "phone"],
    ] {
        // Nobody can answer.
        let mut world = World::new();
        assert_eq!(world.run(line, daemon(status(), vec![])).await, 2);
        assert!(world.err.text().contains("use --yes"));
        // The default answer is no.
        world.person(&[""]);
        assert_eq!(world.run(line, daemon(status(), vec![])).await, 4);
        assert_eq!(world.changes(), []);
        world.person(&["y"]);
        assert_eq!(world.run(line, daemon(status(), vec![])).await, 0);
        assert_eq!(world.changes().len(), 1, "{line:?}");
        // The flag works without a terminal.
        world.env.ask = None;
        let with_flag = [line, &["--yes"]].concat();
        assert_eq!(world.run(&with_flag, daemon(status(), vec![])).await, 0);
    }
}

#[tokio::test]
async fn errors_keep_their_form_and_exit_code() {
    let mut world = World::new();
    assert_eq!(world.alone(&["status"]).await, 3);
    let expected = "error[daemon.not_running]: the murmur daemon is not running\n  why: ";
    assert!(
        world.err.text().starts_with(expected),
        "{}",
        world.err.text()
    );

    let mut world = World::new();
    assert_eq!(
        world
            .run(&["leave", "-y", "--json"], |_| refuse("x.y"))
            .await,
        1
    );
    assert_eq!(world.json()["error"]["code"], "x.y");
    assert_eq!(world.err.text(), "");

    let mut world = World::new();
    assert_eq!(world.alone(&["--json", "nonsense"]).await, 2);
    assert_eq!(world.json()["error"]["code"], "cli.usage");
}

#[tokio::test]
async fn a_message_after_two_dashes_is_not_an_option() {
    let mut world = World::new();
    let line = ["send", "reviewer@laptop", "--", "--json"];
    assert_eq!(world.run(&line, |_| sent(Delivery::Delivered)).await, 0);
    assert!(world.out.text().starts_with("✓ delivered"));
}

#[tokio::test]
async fn pairing_shows_a_code_only_where_it_can_be_scanned() {
    let reply = |request: &Request| match request {
        Request::PairPhone => Reply::PairCode {
            url: "https://desk.example.ts.net:8443/pair#abcdef".into(),
            expires: common::NOW + 300_000,
        },
        _ => Reply::Status(Status { ..status() }),
    };
    for (width, scannable) in [(None, false), (Some(20), false), (Some(80), true)] {
        let mut world = World::new();
        world.env.width = width;
        assert_eq!(world.run(&["web", "pair"], reply).await, 0);
        let text = world.out.text();
        assert_eq!(text.contains('█'), scannable, "{width:?}");
        assert!(text.contains("/pair#abcdef") && text.contains("expires in 5m"));
    }
}

#[tokio::test]
async fn status_shows_lasting_problems_and_their_fix() {
    let mut world = World::new();
    let problem = murmur_proto::Failure {
        code: "net.not_member".into(),
        message: "laptop refused this machine".into(),
        why: "it was probably removed".into(),
        fix: "run `murmur leave`".into(),
    };
    let state = Status {
        problems: vec![problem],
        ..status()
    };
    world.run(&["status"], daemon(state, vec![])).await;
    let shown = world.out.text();
    assert!(shown.contains("laptop refused this machine"), "{shown}");
    assert!(shown.contains("fix: run `murmur leave`"), "{shown}");
}
