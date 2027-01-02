//! The MCP servers of an agent in the terminal.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::World;
use murmur_proto::{
    ClaudeChange, ClaudeParts, ClaudeScope, DriveAsk, DriveReply, McpDraft, McpKind, McpServer,
    McpShown, McpState, McpValue, Reply, Request, Secret, read_server,
};

const API: &str = "api@laptop";

fn parts() -> ClaudeParts {
    let server = |name: &str, scope, state, shown| McpServer {
        name: name.into(),
        scope,
        state,
        shown,
        tools: vec!["find".into()],
    };
    let db = McpShown {
        kind: "stdio".into(),
        command: "npx".into(),
        args: vec!["db".into(), "--token".into(), "•••".into()],
        env: vec!["DB_KEY".into(), "MODE".into()],
        ..McpShown::default()
    };
    ClaudeParts {
        folder: "/w/shop".into(),
        is_live: true,
        servers: vec![
            server("db", ClaudeScope::All, McpState::Connected, Some(db)),
            server("prices", ClaudeScope::Other, McpState::NeedsAuth, None),
        ],
        ..ClaudeParts::default()
    }
}

/// Needs a yes, and for some the password.
fn machine(request: &Request) -> Reply {
    let Request::Drive(ask) = request else {
        return Reply::Done;
    };
    Reply::Drive(match ask {
        DriveAsk::Parts { .. } => DriveReply::Parts(Box::new(parts())),
        DriveAsk::ReadServer { text } => {
            let (name, scope, server) = read_server(&text.0).unwrap();
            let server = Box::new(server);
            DriveReply::Server {
                name,
                scope,
                server,
            }
        }
        DriveAsk::Change {
            change,
            sure: false,
            ..
        } => DriveReply::Asks {
            lines: change.effects(),
            password: change.needs_password(),
        },
        _ => DriveReply::Changed {
            text: "Done.".into(),
            restart: true,
        },
    })
}

/// What was asked with a yes.
fn done(world: &World) -> Vec<(ClaudeChange, Option<String>)> {
    let all = world.changes().into_iter();
    all.filter_map(|request| match request {
        Request::Drive(DriveAsk::Change {
            change,
            sure: true,
            password,
            ..
        }) => Some((*change, password.map(|Secret(text)| text))),
        _ => None,
    })
    .collect()
}

fn put(name: &str, scope: ClaudeScope, server: McpDraft, replaces: bool) -> ClaudeChange {
    ClaudeChange::PutServer {
        name: name.into(),
        scope,
        server: Box::new(server),
        replaces,
    }
}

#[tokio::test]
async fn the_servers_are_listed_with_what_to_do() {
    for line in [
        vec!["agents", "mcp", API],
        vec!["agents", "run", API, "/mcp"],
    ] {
        let mut world = World::new();
        assert_eq!(world.run(&line, machine).await, 0);
        let shown = world.out.text();
        for word in [
            "db",
            "Connected",
            "prices",
            "It needs a login",
            "log in with a browser",
        ] {
            assert!(shown.contains(word), "{word}: {shown}");
        }
        assert!(world.changes().is_empty());
    }
}

#[tokio::test]
async fn a_key_is_asked_for_and_never_shown() {
    let mut world = World::new();
    world.person(&["y"]);
    world.pins(&["secret-key", "the password"]);
    let line = [
        "agents",
        "mcp",
        API,
        "add",
        "new",
        "--for",
        "all",
        "--env",
        "KEY",
        "--env",
        "MODE=fast",
        "--",
        "npx",
        "-y",
        "new",
    ];
    assert_eq!(world.run(&line, machine).await, 0, "{}", world.err.text());
    let server = McpDraft {
        command: "npx".into(),
        args: vec!["-y".into(), "new".into()],
        env: [
            ("KEY".to_owned(), McpValue::typed("secret-key")),
            ("MODE".to_owned(), McpValue::typed("fast")),
        ]
        .into(),
        ..McpDraft::default()
    };
    let wanted = put("new", ClaudeScope::All, server, false);
    assert_eq!(done(&world), [(wanted, Some("the password".to_owned()))]);
    let said = world.out.text() + &world.err.text();
    assert!(
        said.contains("This program runs on that machine: npx -y new"),
        "{said}"
    );
    assert!(!said.contains("secret-key") && said.contains("murmur agents restart"));
}

#[tokio::test]
async fn a_no_and_a_missing_password_change_nothing() {
    let line = ["agents", "mcp", API, "add", "new", "--", "npx"];
    let mut world = World::new();
    world.person(&["n"]);
    world.pins(&["the password"]);
    assert_ne!(world.run(&line, machine).await, 0);
    assert!(done(&world).is_empty());
    // A yes on the command line is no password.
    let mut world = World::new();
    let line = ["agents", "mcp", API, "add", "new", "--yes", "--", "npx"];
    assert_ne!(world.run(&line, machine).await, 0);
    assert!(done(&world).is_empty());
}

#[tokio::test]
async fn an_edit_keeps_what_was_not_typed() {
    let mut world = World::new();
    world.person(&["y"]);
    world.pins(&["new-key", "the password"]);
    let line = [
        "agents",
        "mcp",
        API,
        "edit",
        "db",
        "--env",
        "DB_KEY",
        "--without",
        "MODE",
    ];
    assert_eq!(world.run(&line, machine).await, 0, "{}", world.err.text());
    let server = McpDraft {
        command: "npx".into(),
        args: vec!["db".into(), "--token".into(), "•••".into()],
        env: [("DB_KEY".to_owned(), McpValue::typed("new-key"))].into(),
        ..McpDraft::default()
    };
    let wanted = put("db", ClaudeScope::All, server, true);
    assert_eq!(done(&world)[0].0, wanted);
    // One that a plugin brought has no form.
    let mut world = World::new();
    let line = [
        "agents",
        "mcp",
        API,
        "edit",
        "prices",
        "--url",
        "https://x.example",
    ];
    assert_ne!(world.run(&line, machine).await, 0);
    assert!(world.changes().is_empty());
}

#[tokio::test]
async fn a_pasted_line_is_added() {
    let mut world = World::new();
    world.stdin(
        "claude mcp add --transport http prices https://shop.example/mcp \\\n --header \"Key: abc\"\n",
    );
    world.pins(&["the password"]);
    let line = ["agents", "mcp", API, "paste", "--yes"];
    assert_eq!(world.run(&line, machine).await, 0, "{}", world.err.text());
    let server = McpDraft {
        kind: McpKind::Http,
        url: "https://shop.example/mcp".into(),
        headers: [("Key".to_owned(), McpValue::typed("abc"))].into(),
        ..McpDraft::default()
    };
    let wanted = put("prices", ClaudeScope::Folder, server, false);
    assert_eq!(done(&world)[0].0, wanted);
}

#[tokio::test]
async fn to_remove_and_to_turn_off_need_no_password() {
    let mut world = World::new();
    world.person(&["y"]);
    let line = ["agents", "mcp", API, "remove", "db"];
    assert_eq!(world.run(&line, machine).await, 0);
    let scope = ClaudeScope::All;
    let name = "db".to_owned();
    assert_eq!(
        done(&world),
        [(ClaudeChange::RemoveServer { name, scope }, None)]
    );

    let mut world = World::new();
    let line = ["agents", "mcp", API, "off", "db"];
    assert_eq!(world.run(&line, machine).await, 0);
    let (name, on) = ("db".to_owned(), false);
    assert_eq!(
        done(&world),
        [(ClaudeChange::TurnServer { name, on }, None)]
    );
}

#[tokio::test]
async fn a_login_is_a_command_for_that_machine() {
    let mut world = World::new();
    let line = ["agents", "mcp", API, "login", "prices"];
    assert_eq!(world.run(&line, machine).await, 0);
    let wanted = "cd /w/shop && claude mcp login prices";
    assert!(world.out.text().contains(wanted));
}

#[tokio::test]
async fn an_agent_cannot_use_any_of_it() {
    for more in [
        vec![],
        vec!["off", "db"],
        vec!["add", "x", "--yes", "--", "npx"],
    ] {
        let mut world = World::new();
        world.env.inside_claude = true;
        let line: Vec<_> = ["agents", "mcp", API].into_iter().chain(more).collect();
        assert_ne!(world.run(&line, machine).await, 0, "{line:?}");
        assert!(world.changes().is_empty());
    }
}

/// A wrong word on this line can be a key.
#[tokio::test]
async fn a_mistake_on_the_line_does_not_repeat_it() {
    let mut world = World::new();
    let line = ["agents", "mcp", API, "off", "db", "secret-key"];
    assert_ne!(world.run(&line, machine).await, 0);
    assert!(!world.err.text().contains("secret-key"));
}
