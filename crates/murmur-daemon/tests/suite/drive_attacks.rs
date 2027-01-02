//! Who must not set an agent or run a command in it: a program of an agent, another machine
//! without the PIN, a guest with less than full access, and another conversation.

use murmur_proto::*;

use super::{
    drive::{PIN, Plugin, begin, drive, failed, look, ran, run, set, state, told, tune, until_run},
    drive_fresh::fresh,
    humans::{office, send},
};
use crate::common::*;

/// All that only the Human may do with an agent.
fn acts(agent: &str) -> [Request; 5] {
    [
        look(agent),
        run(agent, "compact", "", "any"),
        set(agent, TuneOf::Agent, tune("opus", None), true),
        set(agent, TuneOf::Subagents, tune("opus", None), true),
        fresh(agent, "any", "", true),
    ]
}

/// A program on the machine, as an agent can start one, has neither PIN nor login.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_of_an_agent_can_do_none_of_it() {
    let (a, _b) = pair().await;
    a.enable("s1", "One").await;
    a.enable("s2", "Two").await;
    let (mut plugin, _) = Plugin::listen(&a, "s1").await;
    let conversation = state(&a, "one@alpha").await.conversation;
    a.set_pin(None, Some(PIN)).await;
    let rooms = Request::Drive(DriveAsk::SetRoom {
        tune: tune("opus", None),
    });
    let real = run("one@alpha", "compact", "", &conversation);
    for act in acts("one@alpha").iter().chain([&rooms, &real]) {
        let refused = a.ask_once(&[act]).await.unwrap_err().failure().code;
        assert_eq!(refused, "control.locked", "{act:?}");
        // It cannot even wait for a yes, except for what only new agents get.
        assert!(act.command().is_none(), "{act:?}");
    }
    plugin.silence().await;
}

/// The other machine decides itself, so a changed murmur here opens nothing there.
#[tokio::test(flavor = "multi_thread")]
async fn another_machine_wants_to_see_the_pin() {
    let (a, b) = pair().await;
    b.enable("s1", "One").await;
    let (mut plugin, _) = Plugin::listen(&b, "s1").await;
    a.until("the agent", |status| {
        status.machines.iter().any(|one| !one.agents.is_empty())
    })
    .await;
    for act in acts("one@beta") {
        let code = a.code(act.clone()).await;
        assert!(code.starts_with("control."), "{code} for {act:?}");
    }
    plugin.silence().await;
}

/// What begins with a slash in a message stays text, whoever wrote it.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_is_never_a_command() {
    let (a, _b) = pair().await;
    a.enable("s1", "One").await;
    a.enable("s2", "Two").await;
    let (mut plugin, _) = Plugin::listen(&a, "s1").await;
    for from in [Sender::Agent("two".parse().unwrap()), Sender::User] {
        a.ask(send(from, "one@alpha", "/compact")).await.unwrap();
    }
    plugin.silence().await;
    assert!(state(&a, "one@alpha").await.runs.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_reaches_only_its_agent_and_its_conversation() {
    let (a, _b) = pair().await;
    a.enable("s1", "One").await;
    a.enable("s2", "Two").await;
    let (mut one, _) = Plugin::listen(&a, "s1").await;
    let (mut two, _) = Plugin::listen(&a, "s2").await;
    let other = state(&a, "two@alpha").await.conversation;
    let stale = run("one@alpha", "compact", "", &other);
    assert_eq!(a.code(stale).await, "drive.moved");
    one.silence().await;

    let id = begin(&a, "one@alpha", "compact", "").await;
    one.next().await;
    two.silence().await;
    // Another Claude cannot say what came of it.
    let text = "Not true.".to_owned();
    two.ran(&a, &id, RunEnd::Done { text }).await;
    let runs = state(&a, "one@alpha").await.runs;
    assert!(runs.iter().all(|run| run.state.is_open()), "{runs:?}");
    // The Claude is in another conversation when its turn comes.
    one.ran(&a, &id, RunEnd::Moved).await;
    until_run(&a, "one@alpha", &id, failed("drive.moved")).await;
}

/// The Claude ends before it took the command. Nothing runs later, in whatever is there.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_for_a_claude_that_ended_never_runs_later() {
    let (a, _b) = pair().await;
    a.enable("s1", "One").await;
    let (plugin, _) = Plugin::listen(&a, "s1").await;
    let id = begin(&a, "one@alpha", "compact", "").await;
    let conversation = state(&a, "one@alpha").await.conversation;
    drop(plugin);
    until_run(&a, "one@alpha", &id, failed("drive.lost")).await;
    let again = run("one@alpha", "compact", "", &conversation);
    assert_eq!(a.code(again).await, "drive.not_there");
    let (mut plugin, _) = Plugin::listen(&a, "s1").await;
    plugin.silence().await;
    // It had run, and could not say so before.
    let text = "Compacted.".to_owned();
    plugin.ran(&a, &id, RunEnd::Done { text }).await;
    let is_done = |state: &RunState| matches!(state, RunState::Done { .. });
    until_run(&a, "one@alpha", &id, is_done).await;
}

/// A Claude that is no agent gets no orders and leaves nothing behind.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_that_is_no_agent_is_told_so() {
    let (a, _b) = pair().await;
    let listen = Request::Drive(DriveAsk::Listen {
        claude_session: "stranger".into(),
        told: told(),
    });
    let reply = a.ask_once(&[&listen]).await.unwrap();
    assert_eq!(drive(reply), DriveReply::Nobody);
    let ran = ran("stranger", "x", RunEnd::Works);
    assert_eq!(a.code(ran).await, "agent.not_enabled");
}

/// Only who has full access, and then without a new start and without the commands that
/// change settings of the owner.
#[tokio::test(flavor = "multi_thread")]
async fn a_guest_needs_full_access() {
    let (a, _b, c) = office().await;
    a.enable("s1", "one").await;
    let (mut plugin, _) = Plugin::listen(&a, "s1").await;
    let conversation = state(&a, "one@alpha").await.conversation;
    let agent = || "one".parse().unwrap();
    let act = |command: &str| {
        GuestAsk::Act(GuestAct::Run {
            agent: agent(),
            run: RunAsk {
                command: command.into(),
                words: String::new(),
                conversation: conversation.clone(),
            },
        })
    };
    let ask = async |guest: GuestAsk| {
        let machine = "alpha".parse().unwrap();
        match c
            .ask(Request::Share(ShareAsk::Guest { machine, guest }))
            .await
        {
            Ok(Reply::Share(ShareReply::Answer(answer))) => answer,
            other => panic!("{other:?}"),
        }
    };
    let give = |level| {
        Request::Share(ShareAsk::Give {
            with: "bo".parse().unwrap(),
            level,
            machines: vec!["alpha".parse().unwrap()],
            millis: None,
            trusted: vec![],
        })
    };
    let refused = |refusal| GuestAnswer::Refused(refusal);
    assert_eq!(ask(act("compact")).await, refused(ShareRefusal::NoAccess));
    for level in [ShareLevel::View, ShareLevel::Answer] {
        a.ask(give(level)).await.unwrap();
        let full = || refused(ShareRefusal::Level(ShareLevel::Full));
        assert_eq!(ask(act("compact")).await, full());
        assert_eq!(ask(GuestAsk::Drive { agent: agent() }).await, full());
    }
    plugin.silence().await;

    a.ask(give(ShareLevel::Full)).await.unwrap();
    let GuestAnswer::Drive(seen) = ask(GuestAsk::Drive { agent: agent() }).await else {
        panic!("no state");
    };
    assert_eq!(seen.conversation, conversation);
    // What the owner used, and where it runs, is not for them.
    assert!(seen.used.is_none() && seen.about.is_none());
    assert!(seen.commands.iter().all(|one| one.screen.is_none()));
    // It renames the conversation of the owner, so it is not among those for guests.
    for command in ["clear", "rename"] {
        let refused = Request::Share(ShareAsk::Guest {
            machine: "alpha".parse().unwrap(),
            guest: act(command),
        });
        assert_eq!(c.code(refused).await, "drive.blocked", "{command}");
    }
    assert_eq!(ask(act("compact")).await, GuestAnswer::Done);
    let order = plugin.next().await;
    assert!(matches!(order, DriveOrder::Run { .. }), "{order:?}");
    let runs = state(&a, "one@alpha").await.runs;
    assert!(runs.iter().all(|run| run.by.is_some()), "{runs:?}");
    plugin.silence().await;
}
