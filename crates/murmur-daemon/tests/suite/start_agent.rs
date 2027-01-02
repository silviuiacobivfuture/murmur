//! A new agent from anywhere: in a window, without one, and what stops it.

use std::time::Duration;

use murmur_client::{Client, place::Place};
use murmur_proto::*;

use crate::common::{claude::*, *};

fn beta() -> murmur_core::Label {
    "beta".parse().unwrap()
}

pub(super) fn new(agent: NewAgent) -> Request {
    Request::Start(StartAsk::New {
        machine: beta(),
        agent,
    })
}

pub(super) fn named(name: &str) -> NewAgent {
    NewAgent {
        name: Some(name.parse().unwrap()),
        ..NewAgent::default()
    }
}

fn started(reply: Reply) -> StartReply {
    match reply {
        Reply::Start(reply) => reply,
        other => panic!("unexpected {other:?}"),
    }
}

pub(super) async fn begin(machine: &Machine, request: Request) -> String {
    match started(human(machine, request).await.unwrap()) {
        StartReply::Begun { id } => id,
        other => panic!("unexpected {other:?}"),
    }
}

fn info(status: &Status, id: &str) -> Option<StartInfo> {
    let machine = status.machines.iter().find(|one| one.name == beta())?;
    let now = machine.facts.as_ref()?.starts.clone()?.now;
    now.into_iter().find(|one| one.id == id)
}

pub(super) async fn until(
    machine: &Machine,
    id: &str,
    done: impl Fn(&StartInfo) -> bool,
) -> StartInfo {
    let is_done = |status: &Status| info(status, id).is_some_and(|one| done(&one));
    let status = machine.until("a step of the start", is_done).await;
    info(&status, id).unwrap()
}

async fn fails(machine: &Machine, id: &str) -> String {
    let info = until(machine, id, |one| one.failure.is_some()).await;
    info.failure.unwrap().code
}

/// The desktop part, with the terminal that it would open.
pub(super) struct Desktop(Client);

impl Desktop {
    pub(super) async fn new(machine: &Machine, terminal: Option<&str>) -> Self {
        let mut client = machine.client().await;
        let offered = Request::Start(StartAsk::Desktop {
            terminal: terminal.map(Into::into),
        });
        // It answers only when a window is wanted.
        let first = client.request(&offered);
        let first = tokio::time::timeout(Duration::from_millis(100), first).await;
        assert!(first.is_err(), "{first:?}");
        Self(client)
    }

    pub(super) async fn opens(
        &mut self,
        machine: &Machine,
        locked: bool,
        failure: Option<Failure>,
    ) -> String {
        let next = tokio::time::timeout(PATIENCE, self.0.next()).await;
        let StartReply::Open { id } = started(next.unwrap().unwrap()) else {
            panic!("no window is wanted");
        };
        let opened = StartAsk::Opened {
            id: id.clone(),
            locked,
            failure,
        };
        machine.ask(Request::Start(opened)).await.unwrap();
        id
    }
}

pub(super) async fn take(machine: &Machine, id: &str) -> StartRun {
    let take = Request::Start(StartAsk::Take { id: id.into() });
    match started(machine.ask(take).await.unwrap()) {
        StartReply::Run(run) => run,
        other => panic!("unexpected {other:?}"),
    }
}

pub(super) async fn runs(machine: &Machine, id: &str) {
    let ran = Request::Start(StartAsk::Ran {
        id: id.into(),
        failure: None,
    });
    machine.ask(ran).await.unwrap();
}

/// An agent called `api` in a window on `beta`, and its `murmur claude`.
async fn in_window(a: &Machine, b: &Machine, desktop: &mut Desktop) -> Client {
    let id = begin(a, new(named("api"))).await;
    assert_eq!(desktop.opens(b, false, None).await, id);
    let run = take(b, &id).await;
    runs(b, &id).await;
    report(b, NEW, &run.key.0).await;
    let launched = Request::Launched {
        claude_session: NEW.into(),
        launcher: "7-1".into(),
    };
    let mut launcher = b.client().await;
    let launch = Request::Launch {
        launcher: "7-1".into(),
    };
    let first = tokio::time::timeout(Duration::from_millis(100), launcher.request(&launch)).await;
    assert!(first.is_err());
    b.ask(launched).await.unwrap();
    b.ask(turn(NEW, false)).await.unwrap();
    until(a, &id, |one| one.step == StartStep::Joined).await;
    launcher
}

pub(super) fn api() -> murmur_core::Address {
    "api@beta".parse().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_opens_there_and_its_claude_joins_as_the_human_asked() {
    let (a, b, claude) = leaderless().await;
    let mut desktop = Desktop::new(&b, Some("kitty")).await;
    let agent = NewAgent {
        roles: vec![WorkRole::Reviewer],
        model: Some("opus".into()),
        ..named("api")
    };
    let id = begin(&a, new(agent)).await;
    assert_eq!(desktop.opens(&b, true, None).await, id);
    let opened = until(&a, &id, |one| {
        one.step == StartStep::Opened && one.hint.is_some()
    })
    .await;
    assert_eq!(opened.hint.unwrap().code, "start.locked");

    // The number is in the status, which an agent reads too. It gets nothing, and the
    // window still gets all.
    let human = b.place.lock().unwrap().clone();
    *b.place.lock().unwrap() = Place::Agent;
    let refused = b
        .code(Request::Start(StartAsk::Take { id: id.clone() }))
        .await;
    assert_eq!(refused, "login.agent");
    *b.place.lock().unwrap() = human;
    let run = take(&b, &id).await;
    assert!(run.own && !run.key.0.is_empty());
    let line = run.arguments.join(" ");
    assert!(
        line.starts_with("--name api --model opus --permission-mode default"),
        "{line}"
    );
    assert!(!line.contains(&run.key.0), "others could read the key");
    let again = b
        .code(Request::Start(StartAsk::Take { id: id.clone() }))
        .await;
    assert_eq!(again, "start.over");
    runs(&b, &id).await;
    until(&a, &id, |one| one.step == StartStep::Running).await;

    // Only the right key counts, and only once.
    report(&b, "another-session-id", "wrong").await;
    assert_eq!(status_of(&b.status().await, "api"), None);
    report(&b, NEW, &run.key.0).await;
    report(&b, "another-session-id", &run.key.0).await;
    let joined = until(&a, &id, |one| one.step == StartStep::Joined).await;
    assert_eq!((joined.failure, joined.hint), (None, None));
    let status = a
        .until("the agent", |s| status_of(s, "api").is_some())
        .await;
    let facts = status
        .machines
        .iter()
        .find(|one| one.name == beta())
        .unwrap();
    let starts = facts.facts.clone().unwrap().starts.unwrap();
    assert_eq!(starts.agents.len(), 1);
    assert!(starts.agents[0].window);
    let settings = format!("{:?}", status.settings);
    assert!(settings.contains("Reviewer"), "{settings}");
    assert!(claude.calls("--bg").is_empty());

    // The name is taken from now on.
    assert_eq!(human_code(&a, new(named("api"))).await, "agent.name_taken");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_desktop_it_runs_in_the_background_and_says_so() {
    let (a, b, claude) = leaderless().await;
    let id = begin(&a, new(named("api"))).await;
    let key = claude.key().await;
    let running = until(&a, &id, |one| one.step == StartStep::Running).await;
    assert!(!running.window);
    assert_eq!(running.hint.unwrap().code, "start.in_background");
    claude.is_running(true);
    report(&b, NEW, &key).await;
    b.ask(turn(NEW, false)).await.unwrap();
    until(&a, &id, |one| one.step == StartStep::Joined).await;

    // Later it can be shown, and ended.
    let mut desktop = Desktop::new(&b, Some("kitty")).await;
    let show = begin(&a, Request::Start(StartAsk::Show { agent: api() })).await;
    desktop.opens(&b, false, None).await;
    let run = take(&b, &show).await;
    assert_eq!(run.arguments, ["attach", SHORT]);
    assert!(!run.own && run.key.0.is_empty());
    runs(&b, &show).await;
    until(&a, &show, |one| one.step == StartStep::Joined).await;
    let stop = Request::Start(StartAsk::Stop { agent: api() });
    human(&a, stop.clone()).await.unwrap();
    assert_eq!(claude.calls("stop"), [format!("stop {SHORT}")]);
    a.until("offline", |s| {
        status_of(s, "api") == Some(AgentStatus::Offline)
    })
    .await;
    assert_eq!(human_code(&a, stop).await, "start.offline");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_in_a_window_ends_and_comes_back_in_its_conversation() {
    let (a, b, claude) = leaderless().await;
    let mut desktop = Desktop::new(&b, Some("kitty")).await;
    let mut launcher = in_window(&a, &b, &mut desktop).await;
    let again = Request::Start(StartAsk::Again {
        agent: api(),
        window: Some(true),
    });
    assert_eq!(human_code(&a, again.clone()).await, "start.online");
    human(&a, Request::Start(StartAsk::Stop { agent: api() }))
        .await
        .unwrap();
    let end = tokio::time::timeout(PATIENCE, launcher.next()).await;
    assert_eq!(end.unwrap().unwrap(), Reply::Start(StartReply::End));
    a.until("offline", |s| {
        status_of(s, "api") == Some(AgentStatus::Offline)
    })
    .await;
    let id = begin(&a, again).await;
    desktop.opens(&b, false, None).await;
    let run = take(&b, &id).await;
    let line = run.arguments.join(" ");
    assert!(line.starts_with(&format!("--resume {NEW}")), "{line}");
    assert!(!line.contains("[murmur]"), "somebody sits there: {line}");
    runs(&b, &id).await;
    report(&b, NEW, &run.key.0).await;
    until(&a, &id, |one| one.step == StartStep::Joined).await;
    assert!(claude.calls("stop").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_stops_a_start_is_said() {
    let (a, mut b, claude) = leaderless().await;
    let refused = a.ask(new(named("api"))).await.unwrap_err();
    assert_eq!(refused.failure().code, "control.locked");
    for (agent, code) in [
        (
            NewAgent {
                folder: Some("/etc".into()),
                ..named("api")
            },
            "start.folder",
        ),
        (
            NewAgent {
                model: Some("--settings".into()),
                ..named("api")
            },
            "start.model",
        ),
    ] {
        assert_eq!(human_code(&a, new(agent)).await, code);
    }
    // Its window says itself why it cannot go on.
    let mut desktop = Desktop::new(&b, Some("kitty")).await;
    let id = begin(&a, new(named("api"))).await;
    desktop.opens(&b, false, None).await;
    let closed = Request::Start(StartAsk::Ran {
        id: id.clone(),
        failure: Some(Failure {
            code: "start.closed".into(),
            message: "m".into(),
            why: "w".into(),
            fix: "f".into(),
        }),
    });
    b.ask(closed).await.unwrap();
    assert_eq!(fails(&a, &id).await, "start.closed");
    claude.set("no-plugin", "");
    let id = begin(&a, new(named("api"))).await;
    assert_eq!(fails(&a, &id).await, "start.plugin_missing");
    claude.unset("no-plugin");
    human(&b, Request::AllowStart { allowed: false })
        .await
        .unwrap();
    assert_eq!(human_code(&a, new(named("api"))).await, "start.not_allowed");
    b.stop().await;
    a.until("beta is away", |s| {
        s.machines
            .iter()
            .any(|one| one.name == beta() && !one.online)
    })
    .await;
    assert_eq!(human_code(&a, new(named("api"))).await, "start.away");
}

/// It waits for the owner, who says where. Whoever asks decides nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_wish_starts_nothing_until_the_owner_says_yes() {
    let (a, b, claude) = leaderless().await;
    let wish = |name: &str| {
        Request::Start(StartAsk::Wish {
            machine: beta(),
            from: Sender::Agent("one".parse().unwrap()),
            name: Some(name.parse().unwrap()),
            why: "to\u{202e} help".into(),
        })
    };
    let StartReply::Begun { id } = started(a.ask(wish("api")).await.unwrap()) else {
        panic!("no wish");
    };
    let wished = until(&a, &id, |one| one.step == StartStep::Wished).await;
    let words = wished.wish.unwrap();
    assert_eq!(
        (words.by.as_str(), words.why.as_str()),
        ("one@alpha", "to help")
    );
    a.ask(wish("x")).await.unwrap();
    a.ask(wish("y")).await.unwrap();
    assert_eq!(a.code(wish("z")).await, "start.wish_limit");
    assert!(claude.calls("--bg").is_empty());

    let answer = |agent| {
        Request::Start(StartAsk::Answer {
            machine: beta(),
            id: id.clone(),
            agent,
        })
    };
    assert_eq!(a.code(answer(None)).await, "control.locked");
    begin(&b, answer(Some(named("api")))).await;
    claude.key().await;
    assert_eq!(human_code(&b, answer(None)).await, "start.wish_unknown");
}

fn windows(shown: Option<bool>, everywhere: bool) -> Request {
    Request::Defaults(DefaultsAsk::Windows { shown, everywhere })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_choice_of_the_human_decides_how_an_agent_starts() {
    let (a, b, claude) = leaderless().await;
    let _desktop = Desktop::new(&b, Some("kitty")).await;
    // Chosen on one machine for all of them, and the other one hears of it.
    human(&a, windows(Some(false), true)).await.unwrap();
    b.until("the choice", |status| !status.start_windows.all)
        .await;
    let id = begin(&a, new(named("api"))).await;
    claude.key().await;
    let running = until(&a, &id, |one| one.step == StartStep::Running).await;
    assert!(!running.window);
    // It was meant so, and is no way out.
    assert!(running.hint.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn one_machine_can_differ_and_one_start_too() {
    let (a, b, _claude) = leaderless().await;
    let mut desktop = Desktop::new(&b, Some("kitty")).await;
    human(&b, windows(Some(false), false)).await.unwrap();
    let own = b.status().await.start_windows;
    assert_eq!((own.all, own.own), (true, Some(false)));
    assert_eq!(a.status().await.start_windows.own, None);
    let one = NewAgent {
        window: Some(true),
        ..named("api")
    };
    begin(&a, new(one)).await;
    desktop.opens(&b, false, None).await;
    human(&b, windows(None, false)).await.unwrap();
    assert_eq!(b.status().await.start_windows.own, None);
}
