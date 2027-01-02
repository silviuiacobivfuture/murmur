//! Machines with different versions, and new versions, as the commands show them.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_cli::{answer_update, update_machines};
use murmur_client::Listener;
use murmur_proto::{
    Delivery, EntryId, Facts, Failure, MachineVersion, Moved, MovedStep, Release, Reply, Request,
    Sent, Status, StepState, Update, UpdateAnswer, UpdateAsk, UpdateNotice, UpdateStep, Versions,
};

/// `desk` has the newest version, `laptop` is away and `nas` belongs to Ann.
fn versions() -> Versions {
    let machine = |name: &str, version: Option<&str>| MachineVersion {
        machine: label(name),
        version: version.map(Into::into),
        is_newest: version == Some("0.4.0"),
        online: true,
        since: 0,
        waiting: 0,
        human: None,
        update: None,
        went_back: false,
    };
    Versions {
        target: "0.4.0".into(),
        machines: vec![
            machine("desk", Some("0.4.0")),
            MachineVersion {
                online: false,
                since: NOW - 7_200_000,
                waiting: 3,
                ..machine("laptop", Some("0.3.1"))
            },
            MachineVersion {
                human: Some(label("ann")),
                ..machine("nas", None)
            },
        ],
        later: false,
        running: false,
    }
}

fn differing(versions: Versions) -> Status {
    Status {
        versions: Some(versions),
        ..status()
    }
}

fn noticed(answer: Option<UpdateAnswer>) -> Status {
    let release = Release {
        version: "0.5.0".into(),
        notes: "Tasks on a board\u{1b}[31m".into(),
    };
    Status {
        update: Some(UpdateNotice {
            release,
            machines: vec![label("desk"), label("laptop")],
            answer,
        }),
        ..status()
    }
}

async fn shown(line: &[&str], status: Status) -> String {
    let mut world = World::new();
    world.run(line, daemon(status, vec![])).await;
    world.out.text()
}

#[tokio::test]
async fn every_view_has_the_same_table() {
    for line in [&["status"][..], &["machines"], &["requests"]] {
        let text = shown(line, differing(versions())).await;
        for part in [
            "Different versions: 2 machines do not have 0.4.0, and 3 waiting",
            "0.4.0, newest",
            "away for 2h",
            "0.1.1 or older",
            "ask ann to update",
            "none is lost",
            "murmur update --everywhere",
            "when it is back",
            "murmur update --later",
        ] {
            assert!(text.contains(part), "{line:?}: {part} is missing: {text}");
        }
    }
    let text = shown(&["doctor"], differing(versions())).await;
    let found = "they differ: desk has 0.4.0, laptop has 0.3.1, nas has 0.1.1 or older";
    assert!(text.contains(found), "{text}");
    let text = shown(&["doctor"], status()).await;
    assert!(text.contains("Versions"), "{text}");
}

#[tokio::test]
async fn the_overview_has_it_in_the_last_group_and_stays_in_its_width() {
    for width in [44, 80, 120] {
        let mut world = World::new();
        world.env.width = Some(width);
        let status = differing(versions());
        world.run(&["status"], daemon(status, vec![])).await;
        let text = world.out.text();
        for line in text.lines() {
            assert!(line.chars().count() <= width, "{width}: {line}");
        }
        let parts = ["writes to", "From murmur", "Different versions"];
        let places = parts.map(|part| text.find(part).unwrap());
        assert!(places.is_sorted(), "{text}");
    }
    let later = Versions {
        later: true,
        ..versions()
    };
    let text = shown(&["status"], differing(later)).await;
    assert!(text.contains("Not now, as you said"), "{text}");
    assert!(!text.contains("0.4.0, newest"), "{text}");
}

#[tokio::test]
async fn it_says_how_an_update_goes_and_how_to_go_back() {
    let mut all = versions();
    all.running = true;
    all.machines[1].update = Some(Update::Running);
    let text = shown(&["machines"], differing(all.clone())).await;
    assert!(
        text.contains("updating") && text.contains("The update runs"),
        "{text}"
    );
    all.running = false;
    all.machines[1].went_back = true;
    all.machines[1].update = Some(Update::Failed(Failure {
        code: "update.offline".into(),
        message: "no network".into(),
        why: "it could not be reached".into(),
        fix: "try again".into(),
    }));
    let text = shown(&["machines"], differing(all)).await;
    let failed = "laptop: no network. it could not be reached. Fix: try again";
    assert!(text.contains(failed), "{text}");
    assert!(text.contains("murmur update --version 0.3.1"), "{text}");
    // Nothing here can update what belongs to somebody else.
    let mut foreign = versions();
    foreign.machines.remove(1);
    let text = shown(&["machines"], differing(foreign)).await;
    assert!(text.contains("Only their Human can update"), "{text}");
    assert!(!text.contains("--everywhere"), "{text}");
}

#[tokio::test]
async fn sending_says_that_the_message_waits() {
    let id = EntryId {
        author: DESK,
        sequence: 9,
    };
    let sent = Sent {
        id,
        to: "reviewer@laptop".parse().unwrap(),
        state: Delivery::Queued,
    };
    let mut world = World::new();
    let mut state = differing(versions());
    // It is there, and nothing is waited for all the same.
    state.machines[1].online = true;
    let mut others = daemon(state, vec![]);
    let answers = move |request: &Request| match request {
        Request::Send { .. } => Reply::Sent {
            messages: vec![sent.clone()],
        },
        Request::History { .. } => panic!("nothing can confirm it now"),
        other => others(other),
    };
    assert_eq!(
        world.run(&["send", "reviewer@laptop", "hi"], answers).await,
        0
    );
    let text = world.out.text();
    assert!(text.contains("it waits until laptop has 0.4.0"), "{text}");
}

#[tokio::test]
async fn the_history_says_why_a_message_waits() {
    let mut waits = message(3, "hello");
    waits.state = Some(Delivery::Queued);
    let mut world = World::new();
    let answers = daemon(differing(versions()), vec![waits]);
    world.run(&["history"], answers).await;
    let text = world.out.text();
    assert!(text.contains("waits for the same version"), "{text}");
}

#[tokio::test]
async fn a_new_version_is_offered_until_there_is_an_answer() {
    let text = shown(&["requests"], noticed(None)).await;
    assert!(text.contains("murmur 0.5.0 is there"), "{text}");
    assert!(text.contains("For desk, laptop."), "{text}");
    assert!(text.contains("What is new: Tasks on a board"), "{text}");
    assert!(!text.contains('\u{1b}'), "{text}");
    let text = shown(&["status"], noticed(Some(UpdateAnswer::Skip))).await;
    assert!(!text.contains("0.5.0"), "{text}");
}

/// What `murmur update --later` and its like send.
async fn asked(state: Status, inside_claude: bool, answer: Option<UpdateAnswer>) -> World {
    let mut world = World::new();
    world.env.inside_claude = inside_claude;
    let listener = Listener::bind(&world.env.socket).await.unwrap();
    let requests = world.requests.clone();
    let served = tokio::spawn(serve(listener, requests, daemon(state, vec![])));
    match answer {
        Some(answer) => answer_update(&mut world.env, answer).await,
        None => update_machines(&mut world.env, Vec::new()).await,
    };
    served.abort();
    world
}

#[tokio::test]
async fn answers_name_the_version_and_agents_give_none() {
    let answer = |version: &str, answer| {
        let version = version.into();
        [Request::Updates(UpdateAsk::Answer { version, answer })]
    };
    let world = asked(noticed(None), false, Some(UpdateAnswer::Skip)).await;
    assert_eq!(world.changes(), answer("0.5.0", UpdateAnswer::Skip));
    let world = asked(differing(versions()), false, Some(UpdateAnswer::Later)).await;
    assert_eq!(world.changes(), answer("0.4.0", UpdateAnswer::Later));
    let world = asked(status(), false, Some(UpdateAnswer::Later)).await;
    assert_eq!(world.changes(), []);
    for answer in [None, Some(UpdateAnswer::Later), Some(UpdateAnswer::Skip)] {
        let world = asked(differing(versions()), true, answer).await;
        assert_eq!(world.changes(), []);
        assert!(world.err.text().contains("cli.by_hand"));
    }
}

fn updated(steps: Vec<MovedStep>) -> Status {
    let mut state = status();
    state.machines[0].facts = Some(Facts {
        version: "0.9.0".into(),
        moved: Some(Moved {
            version: "0.9.0".into(),
            before: Some("0.8.1".into()),
            steps,
        }),
        ..Facts::default()
    });
    state
}

#[tokio::test]
async fn machines_say_what_was_done_and_what_waits() {
    let plugin = MovedStep::new(UpdateStep::Plugin, StepState::Failed, "the plugin is old");
    let mut claudes = MovedStep::new(UpdateStep::Claudes, StepState::Waits, "1 Claude is old");
    claudes.agents.push(label("builder"));
    let steps = vec![
        MovedStep::new(UpdateStep::Service, StepState::Done, "it starts"),
        plugin.because("no claude\u{1b}[31m", "install it"),
        claudes,
    ];
    let text = shown(&["machines"], updated(steps)).await;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for words in [
        "desk 0.9.0 (before: 0.8.1): 2 things wait for you",
        "Done: Start with the computer.",
        "The plugin is old. No claude",
        "What to do: Install it. Or run `murmur doctor --fix --on desk`.",
        "`murmur agents restart builder@desk`",
    ] {
        assert!(text.contains(words), "{words} in {text}");
    }
    assert!(!text.contains('\u{1b}'));
    let quiet = shown(&["machines"], updated(Vec::new())).await;
    assert!(!quiet.contains("After the update"), "{quiet}");
}

#[tokio::test]
async fn older_machines_can_name_another_lead() {
    let mut all = versions();
    assert_eq!(all.about_lead(), None, "both are old");
    all.target = "0.9.0".into();
    assert!(all.about_lead().is_some());
    let text = shown(&["machines"], differing(all)).await;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        text.contains("can show another lead until it is updated"),
        "{text}"
    );
}
