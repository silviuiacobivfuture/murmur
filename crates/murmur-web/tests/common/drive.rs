//! What can be set and run in an agent, as its machine answers about it. Also used by the
//! tests of the window, so that both show the same.

use murmur_proto::{
    AccountKind, AgentAbout, AgentCommand, AgentSpent, AgentState, ClaudeChange, ClaudeParts,
    ClaudeScope, ClaudeScreen, CommandRun, CommandSource, ContextUse, CostTold, DriveAsk,
    DriveReply, DriveWay, Effort, McpServer, McpShown, McpState, MemoryFile, MemoryInfo, Reply,
    RunState, Spending, Tokens, Tune, TuneOf, Usable, read_server, usable,
};

pub struct Driving {
    pub state: AgentState,
    pub room: Tune,
    pub parts: ClaudeParts,
    /// In the `CLAUDE.md` of its folder.
    pub text: String,
    /// Answers all but a look with this.
    pub refuse: Option<murmur_proto::Failure>,
}

impl Default for Driving {
    fn default() -> Self {
        Self {
            state: state(),
            room: Tune::default(),
            parts: parts(),
            text: "Use tabs.\n".into(),
            refuse: None,
        }
    }
}

pub fn tune(model: &str, effort: Option<Effort>) -> Tune {
    Tune {
        model: Some(model.into()),
        effort,
    }
}

/// An agent with a few commands of each kind, and one that ran.
pub fn state() -> AgentState {
    let command = |(name, about, source): (&str, &str, CommandSource)| AgentCommand {
        name: name.into(),
        about: about.into(),
        source,
        usable: usable(name, source),
        screen: (source == CommandSource::BuiltIn)
            .then(|| ClaudeScreen::of_command(name))
            .flatten(),
    };
    let all = [
        ("clear", "Start a new conversation", CommandSource::BuiltIn),
        (
            "compact",
            "Free up context by a summary",
            CommandSource::BuiltIn,
        ),
        (
            "context",
            "Show what fills the context",
            CommandSource::BuiltIn,
        ),
        ("effort", "Set how hard it thinks", CommandSource::BuiltIn),
        ("mcp", "Manage MCP servers", CommandSource::BuiltIn),
        ("model", "Set the model", CommandSource::BuiltIn),
        ("memory", "Edit CLAUDE.md files", CommandSource::BuiltIn),
        ("rename", "Rename the conversation", CommandSource::BuiltIn),
        ("release", "Prepare a release", CommandSource::Own),
        (
            "shop:prices",
            "Check all prices of the shop",
            CommandSource::Plugin,
        ),
    ];
    let ran = CommandRun {
        id: "r0".into(),
        command: "context".into(),
        words: String::new(),
        at: super::now() - 2 * super::MINUTE,
        by: None,
        state: RunState::Done {
            text: "81k of 200k tokens are used.".into(),
            is_cut: false,
            at: super::now() - 2 * super::MINUTE,
        },
    };
    AgentState {
        conversation: "ab12".into(),
        way: DriveWay::Live,
        now: tune("sonnet", Some(Effort::High)),
        commands: all.into_iter().map(command).collect(),
        runs: vec![ran],
        used: Some(Box::new(spent())),
        about: Some(Box::new(about())),
        ..AgentState::default()
    }
}

pub fn spent() -> AgentSpent {
    let tokens = |read| Tokens {
        input: 900,
        output: 8_000,
        cache_read: read,
        cache_write: 12_000,
    };
    let of = |read, micros| Spending {
        models: [("claude-sonnet".into(), tokens(read))].into(),
        subagents: Tokens {
            input: 400,
            output: 2_000,
            ..Tokens::default()
        },
        turns: 4,
        since: 5,
        cost: Some(CostTold {
            micros,
            unsure: false,
        }),
        ..Spending::default()
    };
    AgentSpent {
        context: Some(ContextUse {
            tokens: Tokens {
                output: 0,
                ..tokens(155_000)
            },
            model: "claude-sonnet".into(),
            window: Some(200_000),
            at: super::now() - super::MINUTE,
        }),
        talk: of(400_000, 1_200_000),
        today: of(900_000, 2_700_000),
        all: of(8_000_000, 19_400_000),
    }
}

pub fn about() -> AgentAbout {
    AgentAbout {
        folder: "/home/ann/shop".into(),
        version: "2.1.358".into(),
        account: AccountKind::Plan,
        servers: vec![
            ("murmur".into(), McpState::Connected),
            ("prices".into(), McpState::NeedsAuth),
        ],
        knows_servers: true,
    }
}

/// Three MCP servers: one that works, one that wants a login, and one that is off.
pub fn parts() -> ClaudeParts {
    let server = |name: &str, scope, state| McpServer {
        name: name.into(),
        scope,
        state,
        ..McpServer::default()
    };
    let shown = McpShown {
        kind: "stdio".into(),
        command: "npx".into(),
        args: vec!["-y".into(), "shop-db".into()],
        env: vec!["DB_KEY".into()],
        ..McpShown::default()
    };
    ClaudeParts {
        conversation: "ab12".into(),
        folder: "/home/ann/shop".into(),
        is_live: true,
        servers: vec![
            McpServer {
                shown: Some(shown.clone()),
                tools: vec!["find".into(), "count".into()],
                ..server("db", ClaudeScope::All, McpState::Connected)
            },
            server("prices", ClaudeScope::Other, McpState::NeedsAuth),
            McpServer {
                shown: Some(shown),
                ..server("old-db", ClaudeScope::Folder, McpState::Disabled)
            },
        ],
        memory: vec![
            MemoryInfo {
                file: MemoryFile::Project,
                path: "/home/ann/shop/CLAUDE.md".into(),
                bytes: Some(10),
            },
            MemoryInfo {
                file: MemoryFile::Local,
                path: "/home/ann/shop/CLAUDE.local.md".into(),
                bytes: None,
            },
        ],
        ..ClaudeParts::default()
    }
}

/// As a machine does it, without a look at the password.
fn change(parts: &mut ClaudeParts, change: &ClaudeChange, sure: bool) -> DriveReply {
    if !sure && !change.is_live() {
        return DriveReply::Asks {
            lines: change.effects(),
            password: change.needs_password(),
        };
    }
    match change {
        ClaudeChange::PutMemory { .. } => {}
        ClaudeChange::RemoveServer { name, .. } => parts.servers.retain(|one| one.name != *name),
        ClaudeChange::PutServer {
            name,
            scope,
            server,
            ..
        } => {
            parts.servers.retain(|one| one.name != *name);
            parts.servers.push(McpServer {
                name: name.clone(),
                scope: *scope,
                shown: Some(server.shown()),
                ..McpServer::default()
            });
        }
        _ => return DriveReply::Began { id: "m1".into() },
    }
    DriveReply::Changed {
        text: change.done(),
        restart: change.waits_for_start(),
    }
}

pub fn answer(driving: &mut Driving, ask: &DriveAsk) -> Reply {
    let state = &mut driving.state;
    let is_look = matches!(
        ask,
        DriveAsk::Look { .. } | DriveAsk::Room | DriveAsk::Parts { .. } | DriveAsk::Memory { .. }
    );
    if let Some(failure) = driving.refuse.clone().filter(|_| !is_look) {
        return Reply::Failed(failure);
    }
    Reply::Drive(match ask {
        DriveAsk::Look { .. } => DriveReply::State(Box::new(state.clone())),
        DriveAsk::Set { agent, set } => {
            if state.way == DriveWay::Restart && !set.sure {
                let lines = vec![restarts(agent)];
                return Reply::Drive(DriveReply::Restarts { lines });
            }
            match &set.of {
                TuneOf::Agent => {
                    state.chosen.agent = set.tune.clone();
                    state.now = set.tune.or(&state.now);
                }
                TuneOf::Subagents => state.chosen.subagents = set.tune.clone(),
                TuneOf::Subagent(id) => {
                    state.chosen.each.insert(id.clone(), set.tune.clone());
                }
            }
            DriveReply::Set
        }
        DriveAsk::Run { agent, run }
            if state.way == DriveWay::Restart && run.command == "model" =>
        {
            DriveReply::Restarts {
                lines: vec![restarts(agent)],
            }
        }
        DriveAsk::Run { run, .. } => {
            let id = format!("r{}", state.runs.len());
            state.runs.push(CommandRun {
                id: id.clone(),
                command: run.command.clone(),
                words: run.words.clone(),
                at: super::now(),
                by: None,
                state: RunState::Waits,
            });
            DriveReply::Began { id }
        }
        DriveAsk::Fresh { agent, fresh } if !fresh.sure => DriveReply::Asks {
            lines: vec![
                format!("{agent} forgets this conversation and begins an empty one."),
                "It keeps its name, its room, its roles, its tasks and its notes.".into(),
            ],
            password: false,
        },
        DriveAsk::Fresh { .. } => {
            state.conversation = "cd34".into();
            state.used = None;
            DriveReply::Began { id: "f1".into() }
        }
        DriveAsk::Room => DriveReply::Room {
            tune: driving.room.clone(),
        },
        DriveAsk::SetRoom { tune } => {
            driving.room = tune.clone();
            DriveReply::Set
        }
        DriveAsk::Parts { .. } => DriveReply::Parts(Box::new(driving.parts.clone())),
        DriveAsk::Memory { file, .. } if *file == MemoryFile::Project => DriveReply::Memory {
            text: driving.text.clone(),
            mark: Some(driving.text.len().to_string()),
            path: "/home/ann/shop/CLAUDE.md".into(),
        },
        DriveAsk::Memory { .. } => DriveReply::Memory {
            text: String::new(),
            mark: None,
            path: "/home/ann/shop/CLAUDE.local.md".into(),
        },
        DriveAsk::ReadServer { text } => match read_server(&text.0) {
            Ok((name, scope, server)) => DriveReply::Server {
                name,
                scope,
                server: Box::new(server),
            },
            Err(_) => return Reply::Done,
        },
        DriveAsk::Change {
            change: what, sure, ..
        } => change(&mut driving.parts, what, *sure),
        _ => return Reply::Done,
    })
}

fn restarts(agent: &murmur_core::Address) -> String {
    format!("{agent} starts again for this. It keeps its conversation.")
}

/// Whether a command is in the list and does not run from murmur.
pub fn is_blocked(state: &AgentState, name: &str) -> bool {
    let mut all = state.commands.iter();
    all.any(|one| {
        one.name == name && matches!(one.usable, Usable::Blocked { .. }) && one.screen.is_none()
    })
}
