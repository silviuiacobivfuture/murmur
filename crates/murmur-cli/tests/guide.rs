//! The last step of setup, what can be added after it, and the next step in `murmur status`.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "../../murmur-web/tests/common/guided.rs"]
mod guided;

use std::sync::Arc;

use common::{World, daemon, empty, serve};
use murmur_client::Listener;
use murmur_core::Policy;
use murmur_proto::{
    ArrangeAsk, Change, ChangeAsk, FoundClaude, Guide, Reply, Request, StartAsk, StartInfo,
    StartReply, StartStep, Starts, Status, Step,
};

fn at(stage: &str) -> Status {
    let mut status = empty();
    assert!(guided::play(stage, &mut status));
    status
}

/// A daemon that goes on as the Human does what is next.
fn room(stage: &str) -> impl FnMut(&Request) -> Reply + Send + 'static {
    let mut status = at(stage);
    move |request| {
        match request {
            Request::Status => {
                return Reply::Status(status.clone());
            }
            Request::Arrange(ArrangeAsk::FindClaudes) => {
                let claude = |name: &str| FoundClaude {
                    claude_session: name.into(),
                    title: name.into(),
                    folder: format!("~/code/{name}"),
                    is_open: true,
                    agent: None,
                };
                return Reply::Claudes {
                    claudes: vec![claude("api"), claude("web")],
                    failure: None,
                };
            }
            Request::EnableAgent { claude_session, .. } => {
                guided::play("agents", &mut status);
                return Reply::Enabled {
                    address: format!("{claude_session}@desk").parse().unwrap(),
                };
            }
            Request::Arrange(ArrangeAsk::SetGuide { hidden, skipped }) => {
                let guide = status.guide.as_mut().unwrap();
                (guide.hidden, guide.skipped) = (*hidden, skipped.clone());
            }
            Request::Send { .. } => {
                status.guide.as_mut().unwrap().talked = true;
                return Reply::Sent { messages: vec![] };
            }
            _ => {}
        }
        Reply::Done
    }
}

async fn led(world: &mut World, reply: impl FnMut(&Request) -> Reply + Send + 'static) -> u8 {
    let listener = Listener::bind(&world.env.socket).await.unwrap();
    let daemon = tokio::spawn(serve(listener, Arc::clone(&world.requests), reply));
    let code = murmur_cli::lead_on(&mut world.env).await;
    daemon.abort();
    code.unwrap()
}

#[tokio::test]
async fn a_person_is_led_from_nothing_to_the_first_answer() {
    let mut world = World::new();
    // Add open ones, both, who leads, write a message, to whom, its text, and nothing more.
    world.person(&["2", "1 2", "1", "1", "1", "", "1"]);
    assert_eq!(led(&mut world, room("machines")).await, 0);
    let shown = world.out.text() + &world.err.text();
    for text in [
        "Set up your room  2 of 3 done",
        "The first agent answers",
        "The answer came.",
        "Your room works.",
        "Do you want to add something?",
    ] {
        let prompts = world.prompts.lock().unwrap().join("\n");
        assert!(
            shown.contains(text) || prompts.contains(text),
            "{text}: {shown}"
        );
    }
    let changes = world.changes();
    let sent = |is: fn(&Request) -> bool| changes.iter().filter(|one| is(one)).count();
    assert_eq!(sent(|one| matches!(one, Request::EnableAgent { .. })), 2);
    assert_eq!(sent(|one| matches!(one, Request::Send { .. })), 1);
}

/// A folder, the yes with its terms and the PIN, and a message: then the agent answers.
#[tokio::test]
async fn the_first_agent_starts_in_a_folder_after_a_yes() {
    let mut others = room("machines");
    let mut is_allowed = false;
    let mut joined = None;
    let reply = move |request: &Request| match request {
        Request::Start(StartAsk::New { .. }) if !is_allowed => common::refuse("start.not_allowed"),
        Request::Start(StartAsk::New { agent, .. }) => {
            joined = Some(StartInfo {
                id: "1a".into(),
                name: Some(common::label("api")),
                lead: false,
                window: agent.window.unwrap_or(true),
                folder: agent.folder.clone().unwrap(),
                step: StartStep::Joined,
                since: common::NOW,
                failure: None,
                hint: None,
                wish: None,
            });
            Reply::Start(StartReply::Begun { id: "1a".into() })
        }
        Request::Start(StartAsk::Allow { .. }) => {
            is_allowed = true;
            Reply::Start(StartReply::Done)
        }
        Request::Status => {
            let Reply::Status(mut status) = others(request) else {
                panic!("no status");
            };
            status.pin_set = true;
            if let Some(info) = &joined {
                status.lead = Some("api@desk".parse().unwrap());
                status.machines[0].facts.as_mut().unwrap().starts = Some(Starts {
                    now: vec![info.clone()],
                    ..Starts::default()
                });
            }
            Reply::Status(status)
        }
        request => others(request),
    };
    let mut world = World::new();
    world.person(&["1", "shop", "", "1"]);
    world.pins(&["2468"]);
    assert_eq!(led(&mut world, reply).await, 0);
    let shown = world.out.text() + &world.err.text();
    assert!(shown.contains("The answer came."), "{shown}");
    let folder = world.folder.path().join("shop");
    let folder = folder.to_string_lossy().into_owned();
    let changes = world.changes();
    let starts = changes.iter().filter(|one| {
        matches!(one, Request::Start(StartAsk::New { agent, .. })
            if agent.folder.as_ref() == Some(&folder) && agent.window.is_none())
    });
    assert_eq!(starts.count(), 2, "{changes:?}");
    assert!(changes.iter().any(|one| {
        matches!(one, Request::Start(StartAsk::Allow { folders: Some(folders), .. })
            if folders.list == [folder.clone()] && !folders.any)
    }));
}

/// After the answer, the rest is one list, and each can be left out.
#[tokio::test]
async fn what_can_be_added_is_one_list_to_choose_from() {
    let mut world = World::new();
    world.env.program = Some(murmur_cli::Program {
        extras: murmur_cli::Extras::default,
        hotkeys: |env| {
            env.note("The keys are shown here.");
            Ok(())
        },
    });
    let status = at("works");
    let guide = Guide::of(&status).unwrap();
    let open = guide.steps.iter().filter(|step| step.is_extra);
    let open = open.filter(|step| step.mark != murmur_proto::GuideMark::Done);
    let open: Vec<_> = open.map(|step| step.step).collect();
    let place = |step| (open.iter().position(|one| *one == step).unwrap() + 2).to_string();
    let (keys, phone) = (place(Step::Passing), place(Step::Phone));
    // Skips the messages between agents, looks at the phone, and is done.
    world.person(&[&keys, "3", "1"]);
    assert_eq!(led(&mut world, daemon(status.clone(), vec![])).await, 0);
    let shown = world.err.text();
    assert!(shown.contains("murmur is ready"), "{shown}");
    assert!(matches!(
        world.changes().as_slice(),
        [Request::Arrange(ArrangeAsk::SetGuide { skipped, .. })] if *skipped == [Step::Passing]
    ));

    let mut world = World::new();
    world.person(&[&phone, "1"]);
    assert_eq!(led(&mut world, daemon(status, vec![])).await, 0);
    let shown = world.err.text();
    assert!(shown.contains("Run `murmur web phone`"), "{shown}");
}

#[tokio::test]
async fn the_list_is_hidden_and_stopping_says_how_to_go_on() {
    let mut world = World::new();
    world.person(&["5"]);
    assert_eq!(led(&mut world, room("machines")).await, 0);
    assert!(matches!(
        world.changes().as_slice(),
        [Request::Arrange(ArrangeAsk::SetGuide { hidden: true, .. })]
    ));

    let mut world = World::new();
    world.person(&["4"]);
    assert_eq!(led(&mut world, room("machines")).await, 0);
    let shown = world.err.text();
    assert!(shown.contains("To go on, run `murmur setup` again."));
    assert!(world.changes().is_empty());
}

#[tokio::test]
async fn auto_is_asked_for_the_whole_room() {
    let mut status = at("works");
    status.settings.approval = None;
    status.pin_set = true;
    let guide = Guide::of(&status).unwrap();
    let open = guide.steps.iter().filter(|step| step.is_extra);
    let mut open = open.filter(|step| step.mark != murmur_proto::GuideMark::Done);
    let place = open.position(|step| step.step == Step::Passing).unwrap() + 2;
    let mut world = World::new();
    // Auto. The daemon then says no, and the list is there again.
    world.person(&[&place.to_string(), "2", "1"]);
    let mut others = daemon(status, vec![]);
    let code = led(&mut world, move |request| others(request)).await;
    assert_eq!(code, 0);
    let asked = world.requests.lock().unwrap().iter().any(|one| {
        matches!(
            one,
            Request::Change(
                ChangeAsk::Preview {
                    change: Change::Approval {
                        policy: Some(Policy::Auto),
                        ..
                    }
                } | ChangeAsk::Ask {
                    change: Change::Approval {
                        policy: Some(Policy::Auto),
                        ..
                    },
                    ..
                }
            )
        )
    });
    assert!(asked, "{}", world.err.text());
}

/// With a line end inside, a pasted command would not run.
#[tokio::test]
async fn commands_to_copy_stay_whole_in_a_narrow_terminal() {
    let mut status = at("empty");
    status.guide.as_mut().unwrap().talked = true;
    let mut world = World::new();
    world.env.width = Some(40);
    // The other machines are the first in the list. Then back, and done.
    world.person(&["2", "3", "1"]);
    led(&mut world, daemon(status, vec![])).await;
    let shown = world.err.text();
    let lines: Vec<_> = shown.lines().map(str::trim).collect();
    for command in [murmur_proto::INSTALL, murmur_proto::INSTALL_WINDOWS] {
        assert!(lines.contains(&command), "{shown}");
    }
}

/// Scripts get the list with all that is to be typed, and no question.
#[tokio::test]
async fn setup_ends_with_the_list() {
    let status = at("machines");
    let guide = Guide::of(&status).unwrap();
    let mut world = World::new();
    let code = world
        .run(&["setup", "--no-autostart"], daemon(status, vec![]))
        .await;
    assert_eq!(code, 0, "{}", world.err.text());
    let shown = world.out.text();
    for step in &guide.steps {
        assert!(shown.contains(step.title), "{}: {shown}", step.title);
    }
    for line in &guide.now().unwrap().lines {
        assert!(shown.contains(&line.text), "{}: {shown}", line.text);
        assert!(shown.contains(line.copy.as_deref().unwrap_or("")));
    }
}

#[tokio::test]
async fn status_names_the_next_step_until_the_room_works() {
    for (width, words) in [
        (
            None,
            "Next step: The first agent answers. `murmur setup` leads you.",
        ),
        (Some(100), "The first agent answers  murmur setup leads you"),
    ] {
        let mut world = World::new();
        world.env.width = width;
        world.run(&["status"], daemon(at("machines"), vec![])).await;
        let shown = world.out.text();
        assert!(shown.contains(words), "{shown}");
        assert!(!shown.contains("Not ready"), "{shown}");

        let mut hidden = at("machines");
        hidden.guide.as_mut().unwrap().hidden = true;
        for status in [at("works"), hidden] {
            let mut world = World::new();
            world.env.width = width;
            world.run(&["status"], daemon(status, vec![])).await;
            assert!(!world.out.text().contains("Next step"));
        }
    }
}
