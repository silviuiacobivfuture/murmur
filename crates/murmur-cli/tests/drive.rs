//! The model, the effort and the / commands of an agent in the terminal.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{World, refuse};
use murmur_proto::{
    AgentCommand, AgentState, CommandRun, CommandSource, DriveAsk, DriveReply, DriveWay, Effort,
    Reply, Request, RouteAsk, RunAsk, RunState, SetAsk, Tune, TuneOf, Usable,
};

const API: &str = "api@laptop";

fn tune(model: Option<&str>, effort: Option<Effort>) -> Tune {
    Tune {
        model: model.map(Into::into),
        effort,
    }
}

fn command(name: &str, usable: Usable) -> AgentCommand {
    AgentCommand {
        name: name.into(),
        about: format!("About {name}"),
        source: CommandSource::BuiltIn,
        usable,
    }
}

fn state(way: DriveWay, run: Option<RunState>) -> AgentState {
    let run_of = |state| CommandRun {
        id: "r1".into(),
        command: "compact".into(),
        words: String::new(),
        at: 5,
        by: None,
        state,
    };
    let blocked = Usable::Blocked {
        why: "It ends the conversation.".into(),
        instead: "Start a new agent.".into(),
    };
    AgentState {
        conversation: "ab12".into(),
        way,
        now: tune(Some("sonnet"), Some(Effort::High)),
        commands: vec![command("compact", Usable::Runs), command("clear", blocked)],
        runs: Vec::from_iter(run.map(run_of)),
        ..AgentState::default()
    }
}

/// An agent in which a command ends with `end`.
fn agent(way: DriveWay, end: Option<RunState>) -> impl FnMut(&Request) -> Reply + Send {
    move |request| {
        let Request::Drive(ask) = request else {
            return Reply::Done;
        };
        Reply::Drive(match ask {
            DriveAsk::Look { .. } => DriveReply::State(Box::new(state(way, end.clone()))),
            DriveAsk::Set { set, .. } if way == DriveWay::Restart && !set.sure => {
                DriveReply::Restarts {
                    lines: vec!["api@laptop starts again for this.".into()],
                }
            }
            DriveAsk::Run { .. } => DriveReply::Began { id: "r1".into() },
            DriveAsk::Room => DriveReply::Room {
                tune: tune(Some("sonnet"), None),
            },
            _ => DriveReply::Set,
        })
    }
}

fn set(of: TuneOf, tune: Tune, sure: bool) -> Request {
    Request::Drive(DriveAsk::Set {
        agent: API.parse().unwrap(),
        set: SetAsk { of, tune, sure },
    })
}

#[tokio::test]
async fn a_model_is_shown_and_set() {
    let mut world = World::new();
    let line = ["agents", "model", API];
    assert_eq!(world.run(&line, agent(DriveWay::Live, None)).await, 0);
    let shown = world.out.text();
    assert!(shown.contains("sonnet, high"), "{shown}");
    assert!(world.changes().is_empty());

    for (more, wanted) in [
        (
            vec!["opus", "--effort", "max"],
            set(TuneOf::Agent, tune(Some("opus"), Some(Effort::Max)), false),
        ),
        (
            vec!["haiku", "--subagents"],
            set(TuneOf::Subagents, tune(Some("haiku"), None), false),
        ),
        (vec!["--usual"], set(TuneOf::Agent, Tune::default(), false)),
    ] {
        let mut world = World::new();
        let line: Vec<_> = line.iter().copied().chain(more).collect();
        let code = world.run(&line, agent(DriveWay::Live, None)).await;
        assert_eq!(code, 0, "{}", world.err.text());
        assert_eq!(world.changes(), [wanted]);
    }
}

#[tokio::test]
async fn a_new_start_needs_a_yes() {
    let line = ["agents", "model", API, "opus"];
    let opus = |sure| set(TuneOf::Agent, tune(Some("opus"), None), sure);
    let mut world = World::new();
    world.person(&["n"]);
    assert_ne!(world.run(&line, agent(DriveWay::Restart, None)).await, 0);
    assert_eq!(world.changes(), [opus(false)]);
    assert!(world.err.text().contains("starts again for this"));
    let mut world = World::new();
    world.person(&["y"]);
    assert_eq!(world.run(&line, agent(DriveWay::Restart, None)).await, 0);
    assert_eq!(world.changes(), [opus(false), opus(true)]);
}

#[tokio::test]
async fn commands_say_why_they_do_not_run() {
    let mut world = World::new();
    let line = ["agents", "commands", API];
    assert_eq!(world.run(&line, agent(DriveWay::Live, None)).await, 0);
    let shown = world.out.text();
    for part in ["/compact", "/clear", "It ends the conversation."] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let mut world = World::new();
    let line = ["agents", "commands", API, "/comp"];
    assert_eq!(world.run(&line, agent(DriveWay::Live, None)).await, 0);
    assert!(!world.out.text().contains("/clear"));
}

#[tokio::test]
async fn a_command_waits_for_its_result() {
    let done = RunState::Done {
        text: "Compacted.".into(),
        is_cut: false,
        at: 6,
    };
    let Reply::Failed(failure) = refuse("drive.lost") else {
        panic!("no failure");
    };
    let lost = RunState::Failed { failure, at: 6 };
    for (end, code, said) in [(done, 0, "Compacted."), (lost, 1, "drive.lost")] {
        let mut world = World::new();
        let line = ["agents", "run", API, "/compact", "keep", "--all"];
        let ended = world.run(&line, agent(DriveWay::Live, Some(end))).await;
        assert_eq!(ended, code, "{}", world.err.text());
        let all = world.out.text() + &world.err.text();
        assert!(all.contains(said), "{all}");
        let run = Request::Drive(DriveAsk::Run {
            agent: API.parse().unwrap(),
            run: RunAsk {
                command: "compact".into(),
                words: "keep --all".into(),
                conversation: "ab12".into(),
            },
        });
        assert_eq!(world.changes(), [run]);
    }
    // Text is no command, and nothing is sent.
    let mut world = World::new();
    let line = ["agents", "run", API, "compact"];
    assert_eq!(world.run(&line, agent(DriveWay::Live, None)).await, 2);
    assert!(world.changes().is_empty());
}

/// An agent that runs murmur gets no further than this.
#[tokio::test]
async fn an_agent_cannot_use_any_of_it() {
    for line in [
        vec!["agents", "model", API, "opus"],
        vec!["agents", "commands", API],
        vec!["agents", "run", API, "/compact"],
        vec!["room", "model", "opus"],
    ] {
        let mut world = World::new();
        world.env.inside_claude = true;
        let code = world.run(&line, agent(DriveWay::Live, None)).await;
        assert_ne!(code, 0, "{line:?}");
        assert!(world.changes().is_empty(), "{line:?}");
    }
}

#[tokio::test]
async fn the_room_and_the_router_have_a_model_too() {
    let mut world = World::new();
    let line = ["room", "model", "opus"];
    assert_eq!(world.run(&line, agent(DriveWay::Live, None)).await, 0);
    let opus = tune(Some("opus"), None);
    let wanted = Request::Drive(DriveAsk::SetRoom { tune: opus.clone() });
    assert_eq!(world.changes(), [wanted]);

    let mut world = World::new();
    let line = ["router", "--model", "opus"];
    let router = |request: &Request| match request {
        Request::Route(RouteAsk::Show) => Reply::Router {
            always_ask: false,
            tune: Tune::default(),
            router: Default::default(),
        },
        _ => Reply::Done,
    };
    assert_eq!(world.run(&line, router).await, 0, "{}", world.err.text());
    let wanted = Request::Route(RouteAsk::Tune { tune: opus });
    assert_eq!(world.changes(), [wanted]);
}
