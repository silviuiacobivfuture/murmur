//! The Human sets the model of an agent and runs commands in it. The plugin in its Claude
//! is a client of this test.

use std::{collections::BTreeMap, time::Duration};

use murmur_client::Client;
use murmur_proto::{
    AgentState, CommandRun, DriveAsk, DriveOrder, DriveReply, DriveWay, Effort, FoundCommand,
    Reply, Request, RunAsk, RunEnd, RunState, SetAsk, Told, Tune, TuneOf, Tunes, Usable,
};
use tokio::time::timeout;

use crate::common::{Machine, asking::turn, pair};

pub const PIN: &str = "2468";

/// The Claude of an agent with the plugin in it.
pub struct Plugin {
    client: Client,
    session: String,
}

pub fn told() -> Told {
    let command = |name: &str, source: &str| FoundCommand {
        name: name.into(),
        description: format!("About {name}"),
        source: source.into(),
    };
    Told {
        own: Some(tune("sonnet", None)),
        commands: Some(vec![
            command("compact", "builtin"),
            command("model", "builtin"),
            command("clear", "builtin"),
            command("rename", "builtin"),
            command("later-than-murmur", "builtin"),
            command("shop:deploy", "plugin"),
        ]),
        ..Told::default()
    }
}

pub fn tune(model: &str, effort: Option<Effort>) -> Tune {
    Tune {
        model: Some(model.into()),
        effort,
    }
}

impl Plugin {
    /// Connects, and returns what was chosen before.
    pub async fn listen(machine: &Machine, session: &str) -> (Self, Tunes) {
        let mut client = machine.client().await;
        let listen = Request::Drive(DriveAsk::Listen {
            claude_session: session.into(),
            told: told(),
        });
        let first = client.take(&listen).await.unwrap();
        let Reply::Drive(DriveReply::Order(DriveOrder::Tune(tunes))) = first else {
            panic!("unexpected {first:?}");
        };
        let session = session.to_owned();
        (Self { client, session }, tunes)
    }

    pub async fn next(&mut self) -> DriveOrder {
        let next = timeout(Duration::from_secs(10), self.client.next()).await;
        match next.expect("no order").unwrap() {
            Reply::Drive(DriveReply::Order(order)) => order,
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Nothing comes for it.
    pub async fn silence(&mut self) {
        let next = timeout(Duration::from_millis(300), self.client.next()).await;
        assert!(next.is_err(), "{next:?}");
    }

    pub async fn ran(&self, machine: &Machine, id: &str, how: RunEnd) {
        machine.ask(ran(&self.session, id, how)).await.unwrap();
    }
}

pub fn ran(session: &str, id: &str, how: RunEnd) -> Request {
    Request::Drive(DriveAsk::Ran {
        claude_session: session.into(),
        id: id.into(),
        how,
    })
}

pub fn look(agent: &str) -> Request {
    Request::Drive(DriveAsk::Look {
        agent: agent.parse().unwrap(),
    })
}

pub fn run(agent: &str, command: &str, words: &str, conversation: &str) -> Request {
    Request::Drive(DriveAsk::Run {
        agent: agent.parse().unwrap(),
        run: RunAsk {
            command: command.into(),
            words: words.into(),
            conversation: conversation.into(),
        },
    })
}

pub fn set(agent: &str, of: TuneOf, tune: Tune, sure: bool) -> Request {
    Request::Drive(DriveAsk::Set {
        agent: agent.parse().unwrap(),
        set: SetAsk { of, tune, sure },
    })
}

pub fn drive(reply: Reply) -> DriveReply {
    match reply {
        Reply::Drive(reply) => reply,
        other => panic!("unexpected {other:?}"),
    }
}

pub async fn state(machine: &Machine, agent: &str) -> AgentState {
    match drive(machine.ask(look(agent)).await.unwrap()) {
        DriveReply::State(state) => *state,
        other => panic!("unexpected {other:?}"),
    }
}

/// Runs it in the conversation of now.
pub async fn begin(machine: &Machine, agent: &str, command: &str, words: &str) -> String {
    let conversation = state(machine, agent).await.conversation;
    let reply = machine.ask(run(agent, command, words, &conversation)).await;
    match drive(reply.unwrap()) {
        DriveReply::Began { id } => id,
        other => panic!("unexpected {other:?}"),
    }
}

pub async fn until_run(
    machine: &Machine,
    agent: &str,
    id: &str,
    done: impl Fn(&RunState) -> bool,
) -> CommandRun {
    let mut last = None;
    for _ in 0..1000 {
        let runs = state(machine, agent).await.runs;
        last = runs.into_iter().find(|run| run.id == id);
        if let Some(run) = last.as_ref().filter(|run| done(&run.state)) {
            return run.clone();
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never, but {last:?}");
}

pub fn failed(code: &str) -> impl Fn(&RunState) -> bool {
    move |state| matches!(state, RunState::Failed { failure, .. } if failure.code == code)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_runs_once_and_its_result_comes_back() {
    let (a, _b) = pair().await;
    a.enable("s1", "One").await;
    let before = state(&a, "one@alpha").await;
    assert!(before.commands.is_empty());
    assert_eq!(before.problem.unwrap().code, "drive.not_there");

    let (mut plugin, tunes) = Plugin::listen(&a, "s1").await;
    assert_eq!(tunes, Tunes::default());
    let id = begin(&a, "one@alpha", "compact", "keep the API").await;
    let order = DriveOrder::Run {
        id: id.clone(),
        command: "compact".into(),
        words: "keep the API".into(),
    };
    assert_eq!(plugin.next().await, order);
    plugin.ran(&a, &id, RunEnd::Works).await;
    let works = |state: &RunState| *state == RunState::Works;
    until_run(&a, "one@alpha", &id, works).await;
    let text = "Compacted.".to_owned();
    plugin.ran(&a, &id, RunEnd::Done { text }).await;
    // What is done stays as it is.
    plugin.ran(&a, &id, RunEnd::Moved).await;
    let done = until_run(&a, "one@alpha", &id, |state| !state.is_open()).await;
    assert!(
        matches!(&done.state, RunState::Done { text, .. } if text == "Compacted."),
        "{done:?}"
    );
    assert_eq!((done.command.as_str(), done.by), ("compact", None));
    plugin.silence().await;
}

/// Each command that does not run says why, and nothing goes to the agent.
#[tokio::test(flavor = "multi_thread")]
async fn what_murmur_cannot_run_is_refused_with_a_reason() {
    let (a, _b) = pair().await;
    a.enable("s1", "One").await;
    let (mut plugin, _) = Plugin::listen(&a, "s1").await;
    let now = state(&a, "one@alpha").await;
    let usable = |name: &str| {
        let found = now.commands.iter().find(|one| one.name == name);
        found.unwrap().usable.clone()
    };
    assert_eq!(usable("compact"), Usable::Runs);
    assert_eq!(usable("shop:deploy"), Usable::Runs);
    assert!(matches!(usable("clear"), Usable::Blocked { .. }));
    assert!(matches!(
        usable("later-than-murmur"),
        Usable::Blocked { .. }
    ));
    for (command, words, code) in [
        ("clear", "", "drive.blocked"),
        ("later-than-murmur", "", "drive.blocked"),
        ("rename", "", "drive.words_needed"),
        ("model", "", "drive.words_needed"),
        ("nothing", "", "drive.unknown"),
        ("compact", &"a".repeat(20_000), "drive.too_long"),
    ] {
        let ask = run("one@alpha", command, words, &now.conversation);
        assert_eq!(a.code(ask).await, code, "{command}");
    }
    plugin.silence().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_counts_at_once_and_is_there_again_later() {
    let (a, _b) = pair().await;
    a.enable("s1", "One").await;
    let (mut plugin, _) = Plugin::listen(&a, "s1").await;
    let high = tune("opus", Some(Effort::High));
    let reply = a
        .ask(set("one@alpha", TuneOf::Agent, high.clone(), false))
        .await;
    assert_eq!(drive(reply.unwrap()), DriveReply::Set);
    let chosen = |agent: &Tune| Tunes {
        agent: agent.clone(),
        ..Tunes::default()
    };
    assert_eq!(plugin.next().await, DriveOrder::Tune(chosen(&high)));
    let now = state(&a, "one@alpha").await;
    assert_eq!((now.way, now.now), (DriveWay::Live, high.clone()));

    // The same as in the terminal, but only for this agent.
    let id = begin(&a, "one@alpha", "model", "haiku").await;
    let haiku = tune("haiku", Some(Effort::High));
    assert_eq!(plugin.next().await, DriveOrder::Tune(chosen(&haiku)));
    until_run(&a, "one@alpha", &id, |state| !state.is_open()).await;

    drop(plugin);
    let (_plugin, tunes) = Plugin::listen(&a, "s1").await;
    assert_eq!(tunes, chosen(&haiku));

    // Somebody chose another one in the terminal.
    let dropped = DriveAsk::Tell {
        claude_session: "s1".into(),
        told: Told {
            dropped: true,
            ..Told::default()
        },
    };
    a.ask(Request::Drive(dropped)).await.unwrap();
    let now = state(&a, "one@alpha").await;
    assert_eq!(now.chosen, Tunes::default());
    assert_eq!(now.now, tune("sonnet", None));
}

/// Without the plugin in it, and started by `murmur claude`.
#[tokio::test(flavor = "multi_thread")]
async fn without_the_plugin_it_starts_again_after_a_yes_and_never_while_it_works() {
    let (a, _b) = pair().await;
    a.enable("s1", "One").await;
    let ask = |sure| set("one@alpha", TuneOf::Agent, tune("opus", None), sure);
    assert_eq!(a.code(ask(true)).await, "drive.only_there");

    let mut launcher = a.client().await;
    let launch = Request::Launch {
        launcher: "l1".into(),
    };
    let waiting = tokio::spawn(async move { launcher.request(&launch).await });
    let launched = Request::Launched {
        claude_session: "s1".into(),
        launcher: "l1".into(),
    };
    a.ask(launched).await.unwrap();
    for _ in 0..1000 {
        if state(&a, "one@alpha").await.way == DriveWay::Restart {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    a.ask(turn("s1", true)).await.unwrap();
    assert_eq!(a.code(ask(true)).await, "drive.working");
    a.ask(turn("s1", false)).await.unwrap();

    let reply = drive(a.ask(ask(false)).await.unwrap());
    assert!(matches!(reply, DriveReply::Restarts { .. }), "{reply:?}");
    assert!(!waiting.is_finished());
    assert!(state(&a, "one@alpha").await.chosen.agent.is_empty());
    assert_eq!(drive(a.ask(ask(true)).await.unwrap()), DriveReply::Set);
    let restart = timeout(Duration::from_secs(5), waiting).await.unwrap();
    let wanted = Reply::Restart {
        claude_session: Some("s1".into()),
        tune: tune("opus", None),
    };
    assert_eq!(restart.unwrap().unwrap(), wanted);
    // Subagents cannot be set from outside at all.
    let subagents = set("one@alpha", TuneOf::Subagents, tune("haiku", None), true);
    assert_eq!(a.code(subagents).await, "drive.only_live");
}

#[tokio::test(flavor = "multi_thread")]
async fn subagents_have_a_model_of_their_own() {
    let (a, _b) = pair().await;
    a.enable("s1", "One").await;
    let (mut plugin, _) = Plugin::listen(&a, "s1").await;
    let haiku = tune("haiku", None);
    let one = TuneOf::Subagent("x1".into());
    let ask = || set("one@alpha", one.clone(), haiku.clone(), false);
    assert_eq!(a.code(ask()).await, "drive.subagent_gone");
    let take = murmur_proto::SubagentAsk::Take {
        claude_session: "s1".into(),
        id: "x1".into(),
        kind: "Explore".into(),
    };
    let mut hook = a.client().await;
    hook.take(&Request::Subagents(take)).await.unwrap();
    hook.received().await;
    a.ask(ask()).await.unwrap();
    let chosen = Tunes {
        each: BTreeMap::from([("x1".into(), haiku)]),
        ..Tunes::default()
    };
    assert_eq!(plugin.next().await, DriveOrder::Tune(chosen));
}

/// What new agents of the room start with is the same on each own machine.
#[tokio::test(flavor = "multi_thread")]
async fn a_room_has_a_model_for_new_agents() {
    let (a, b) = pair().await;
    // Also with one part, and with none.
    for wanted in [
        tune("opus", Some(Effort::High)),
        tune("haiku", None),
        Tune::default(),
    ] {
        let set = DriveAsk::SetRoom {
            tune: wanted.clone(),
        };
        a.ask(Request::Drive(set)).await.unwrap();
        let wanted = DriveReply::Room { tune: wanted };
        let mut tries = 0;
        while drive(b.ask(Request::Drive(DriveAsk::Room)).await.unwrap()) != wanted {
            tries += 1;
            assert!(tries < 1000, "beta never heard of {wanted:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}
