//! The MCP servers of an agent, as its Claude Code has them on that machine. `claude` is a
//! stand-in that only notes what it gets.

use std::{ffi::OsString, fs, path::PathBuf};

use murmur_client::Client;
use murmur_daemon::Timing;
use murmur_proto::{
    ClaudeChange, ClaudeParts, ClaudeScope, DriveAsk, DriveOrder, DriveReply, FoundCommand,
    LivePart, LiveParts, McpDraft, McpState, McpValue, Reply, Request, Secret, Told,
};
use serde_json::json;

use super::drive::{PIN, Plugin, drive};
use crate::common::{Machine, PASSWORD, claude::Claude, pair};

/// In no answer and on no command line.
pub const KEY: &str = "sk-of-the-shop-1";

pub struct Shop {
    pub claude: Claude,
    folder: PathBuf,
}

impl Shop {
    /// An agent in a folder of a machine whose Claude Code has some servers.
    pub async fn open(machine: &mut Machine, session: &str) -> Self {
        Self::open_around(machine, session, Vec::new()).await
    }

    /// The same, with what of a Claude is around the daemon.
    pub async fn open_around(
        machine: &mut Machine,
        session: &str,
        around: Vec<(&'static str, OsString)>,
    ) -> Self {
        let claude = Claude::install_around(machine, Timing::default(), around).await;
        let folder = machine.folder.path().join("shop");
        fs::create_dir_all(&folder).unwrap();
        let key = folder.to_str().unwrap();
        let list = json!({
            "mcpServers": {
                "db": { "command": "npx", "args": ["db", "--token", KEY], "env": { "DB_KEY": KEY } },
            },
            "projects": {
                key: {
                    "mcpServers": { "files": { "type": "http", "url": "https://shop.example/mcp" } },
                    "disabledMcpServers": ["files"],
                },
            },
        });
        let project = json!({ "mcpServers": { "ours": { "command": "ours" } } });
        fs::write(machine.folder.path().join(".claude.json"), list.to_string()).unwrap();
        fs::write(folder.join(".mcp.json"), project.to_string()).unwrap();
        let enable = Request::EnableAgent {
            claude_session: session.into(),
            name: None,
            title: Some("One".into()),
            folder: key.into(),
            switch: false,
        };
        machine.ask(enable).await.unwrap();
        Self { claude, folder }
    }
}

pub fn parts(agent: &str) -> Request {
    Request::Drive(DriveAsk::Parts {
        agent: agent.parse().unwrap(),
    })
}

pub fn change(agent: &str, change: ClaudeChange, yes: Option<Option<&str>>) -> Request {
    Request::Drive(DriveAsk::Change {
        agent: agent.parse().unwrap(),
        change: Box::new(change),
        sure: yes.is_some(),
        password: yes.flatten().map(|text| Secret(text.into())),
    })
}

pub fn put(name: &str, replaces: bool) -> ClaudeChange {
    let env = [("NEW_KEY".to_owned(), McpValue::typed("new-value"))];
    ClaudeChange::PutServer {
        name: name.into(),
        scope: ClaudeScope::All,
        server: Box::new(McpDraft {
            command: "npx".into(),
            args: vec!["new".into()],
            env: env.into(),
            ..McpDraft::default()
        }),
        replaces,
    }
}

pub fn remove(name: &str) -> ClaudeChange {
    ClaudeChange::RemoveServer {
        name: name.into(),
        scope: ClaudeScope::All,
    }
}

fn turn(name: &str, on: bool) -> ClaudeChange {
    let name = name.to_owned();
    ClaudeChange::TurnServer { name, on }
}

async fn list(machine: &Machine) -> ClaudeParts {
    match drive(machine.ask(parts("one@alpha")).await.unwrap()) {
        DriveReply::Parts(parts) => *parts,
        other => panic!("unexpected {other:?}"),
    }
}

async fn code(machine: &Machine, wish: ClaudeChange, yes: Option<Option<&str>>) -> String {
    machine.code(change("one@alpha", wish, yes)).await
}

#[tokio::test(flavor = "multi_thread")]
async fn the_servers_are_listed_without_their_keys() {
    let (mut a, _b) = pair().await;
    let shop = Shop::open(&mut a, "s1").await;
    let all = list(&a).await;
    assert!(!format!("{all:?}").contains(KEY));
    assert!(!serde_json::to_string(&all).unwrap().contains(KEY));
    assert_eq!(all.folder, shop.folder.to_str().unwrap());
    assert!(!all.is_live && all.unread.is_empty());
    let seen = |name: &str| {
        let one = all.servers.iter().find(|one| one.name == name).unwrap();
        (one.scope, one.state)
    };
    assert_eq!(seen("files"), (ClaudeScope::Folder, McpState::Disabled));
    assert_eq!(seen("ours"), (ClaudeScope::Project, McpState::Unapproved));
    assert_eq!(seen("db"), (ClaudeScope::All, McpState::Unknown));

    // Its Claude knows more.
    let (_plugin, _) = Plugin::listen(&a, "s1").await;
    let part = |name: &str, scope: &str, state: &str| LivePart {
        name: name.into(),
        scope: scope.into(),
        state: state.into(),
    };
    let servers = vec![
        part("db", "user", "connected"),
        part("plugin:shop:prices", "dynamic", "needs-auth"),
    ];
    let tools = [("db".to_owned(), vec!["find".to_owned()])].into();
    let told = Told {
        parts: Some(LiveParts {
            servers,
            tools,
            ..LiveParts::default()
        }),
        ..Told::default()
    };
    let claude_session = "s1".into();
    a.ask(Request::Drive(DriveAsk::Tell {
        claude_session,
        told,
    }))
    .await
    .unwrap();
    let all = list(&a).await;
    let find = |name: &str| all.servers.iter().find(|one| one.name == name).unwrap();
    assert!(all.is_live);
    assert_eq!(find("db").state, McpState::Connected);
    assert_eq!(find("db").tools, ["find"]);
    assert_eq!(find("plugin:shop:prices").scope, ClaudeScope::Other);
    assert!(find("plugin:shop:prices").shown.is_none());

    fs::write(a.folder.path().join(".claude.json"), "{ no json").unwrap();
    let all = list(&a).await;
    assert!(all.unread.iter().any(|file| file.ends_with(".claude.json")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_is_added_after_a_question_and_the_password() {
    let (mut a, _b) = pair().await;
    let shop = Shop::open(&mut a, "s1").await;
    let asked = a.ask(change("one@alpha", put("new", false), None)).await;
    let DriveReply::Asks { lines, password } = drive(asked.unwrap()) else {
        panic!("no question");
    };
    assert!(password && lines[0].contains("npx new"), "{lines:?}");
    assert!(lines.iter().any(|line| line.contains("NEW_KEY")));
    assert!(!lines.concat().contains("new-value"));
    assert_eq!(
        code(&a, put("new", false), Some(None)).await,
        "parts.password"
    );
    let wrong = code(&a, put("new", false), Some(Some("wrong"))).await;
    assert!(!wrong.starts_with("parts."), "{wrong}");
    assert!(shop.claude.calls("mcp").is_empty());

    let yes = change("one@alpha", put("new", false), Some(Some(PASSWORD)));
    let DriveReply::Changed { restart, text } = drive(a.ask(yes).await.unwrap()) else {
        panic!("not done");
    };
    assert!(restart && text.contains("new is saved"));
    // The key came through the input.
    assert_eq!(shop.claude.calls("mcp"), ["mcp add-json new - -s user"]);
    assert!(shop.claude.read("servers").contains("new-value"));
    assert!(!shop.claude.read("log").contains("new-value"));
    assert!(shop.claude.read("folder").trim().ends_with("shop"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mistake_keeps_the_server_of_before_and_shows_no_key() {
    let (mut a, _b) = pair().await;
    let shop = Shop::open(&mut a, "s1").await;
    shop.claude.set("refuses", "Invalid: new-value is no key");
    let yes = change("one@alpha", put("db", true), Some(Some(PASSWORD)));
    let refused = a.ask(yes).await.unwrap_err().failure();
    assert_eq!(refused.code, "parts.failed");
    assert!(refused.why.contains("Invalid") && !refused.why.contains("new-value"));
    let calls = [
        "mcp remove db -s user",
        "mcp add-json db - -s user",
        "mcp add-json db - -s user",
    ];
    assert_eq!(shop.claude.calls("mcp"), calls);
    // With its own key.
    assert!(
        shop.claude
            .read("servers")
            .trim()
            .lines()
            .last()
            .unwrap()
            .contains(KEY)
    );
}

/// It would read the sign for its input as the server, when the old one is gone already.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_claude_code_is_refused_before_anything_changes() {
    let (mut a, _b) = pair().await;
    let shop = Shop::open(&mut a, "s1").await;
    for (said, named) in [("2.1.326 (Claude Code)", "2.1.326"), ("what?", "version")] {
        shop.claude.set("version", said);
        for password in [None, Some(Some(PASSWORD))] {
            let asked = change("one@alpha", put("db", true), password);
            let refused = a.ask(asked).await.unwrap_err().failure();
            assert_eq!(refused.code, "parts.old");
            assert!(refused.message.contains(named), "{}", refused.message);
            assert!(refused.fix.contains("claude update"));
        }
    }
    assert!(shop.claude.calls("mcp").is_empty());
    shop.claude.set("version", "2.1.327 (Claude Code)");
    let yes = change("one@alpha", put("db", true), Some(Some(PASSWORD)));
    a.ask(yes).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_is_refused_before_the_question() {
    let (mut a, _b) = pair().await;
    let shop = Shop::open(&mut a, "s1").await;
    let named = ClaudeChange::PutServer {
        name: "new".into(),
        scope: ClaudeScope::All,
        server: Box::new(McpDraft {
            command: "npx".into(),
            env: [("KEY".to_owned(), McpValue::typed("~!shop-key"))].into(),
            ..McpDraft::default()
        }),
        replaces: false,
    };
    for (wish, wanted) in [
        (put("db", false), "parts.exists"),
        (put("gone", true), "parts.missing"),
        (remove("gone"), "parts.missing"),
        (put("--scope", false), "parts.name"),
        (named, "parts.secret"),
        (turn("plugin:murmur:murmur", false), "parts.murmurs"),
    ] {
        assert_eq!(code(&a, wish.clone(), None).await, wanted, "{wish:?}");
    }
    assert!(shop.claude.calls("mcp").is_empty());
}

/// To remove one lets nothing new run, so the PIN is enough.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_goes_without_the_password() {
    let (mut a, _b) = pair().await;
    let shop = Shop::open(&mut a, "s1").await;
    let yes = change("one@alpha", remove("db"), Some(None));
    a.ask(yes).await.unwrap();
    assert_eq!(shop.claude.calls("mcp"), ["mcp remove db -s user"]);
}

/// Its Claude does it, like a command that the Human typed.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_is_turned_off_by_the_claude_itself() {
    let (mut a, _b) = pair().await;
    let _shop = Shop::open(&mut a, "s1").await;
    assert_eq!(
        code(&a, turn("db", false), Some(None)).await,
        "drive.not_there"
    );
    let (mut plugin, _) = Plugin::listen(&a, "s1").await;
    let commands = Some(vec![FoundCommand {
        name: "mcp".into(),
        description: String::new(),
        source: "builtin".into(),
    }]);
    let told = Told {
        commands,
        ..Told::default()
    };
    let claude_session = "s1".into();
    let tell = DriveAsk::Tell {
        claude_session,
        told,
    };
    a.ask(Request::Drive(tell)).await.unwrap();
    for (wish, wanted) in [
        (turn("db", false), "disable db"),
        (turn("db", true), "enable db"),
        (
            ClaudeChange::ReconnectServer { name: "db".into() },
            "reconnect db",
        ),
    ] {
        let reply = a.ask(change("one@alpha", wish, Some(None))).await;
        assert!(matches!(drive(reply.unwrap()), DriveReply::Began { .. }));
        let DriveOrder::Run { command, words, .. } = plugin.next().await else {
            panic!("no command");
        };
        assert_eq!((&*command, &*words), ("mcp", wanted));
    }
}

/// What somebody pasted is only read. Any program may ask for that, since it changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_pasted_line_becomes_a_form() {
    let (a, _b) = pair().await;
    let read = |text: &str| {
        Request::Drive(DriveAsk::ReadServer {
            text: Secret(text.into()),
        })
    };
    let line = "claude mcp add -s user -e KEY=abc db -- npx db";
    let DriveReply::Server {
        name,
        scope,
        server,
    } = drive(a.ask(read(line)).await.unwrap())
    else {
        panic!("no form");
    };
    assert_eq!((&*name, scope), ("db", Some(ClaudeScope::All)));
    assert_eq!(server.command, "npx");
    assert_eq!(a.code(read("claude mcp list")).await, "parts.pasted");
}

/// A program of an agent sees no server and changes none, also with a stolen password.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_of_an_agent_reaches_no_server() {
    let (mut a, _b) = pair().await;
    let shop = Shop::open(&mut a, "s1").await;
    a.set_pin(None, Some(PIN)).await;
    for ask in [
        parts("one@alpha"),
        change("one@alpha", put("new", false), None),
        change("one@alpha", put("new", false), Some(Some(PASSWORD))),
        change("one@alpha", remove("db"), Some(None)),
        change("one@alpha", turn("db", false), Some(None)),
    ] {
        let refused = a.ask_once(&[&ask]).await.unwrap_err().failure().code;
        assert_eq!(refused, "control.locked", "{ask:?}");
        assert!(ask.command().is_none());
    }
    assert!(shop.claude.calls("mcp").is_empty());
}

pub async fn request(client: &mut Client, ask: Request) -> Result<Reply, String> {
    let reply = client.request(&ask).await;
    reply.map_err(|error| error.failure().code)
}
