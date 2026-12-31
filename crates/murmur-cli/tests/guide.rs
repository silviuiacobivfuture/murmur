//! The list of what a room still needs, after setup and in `murmur status`.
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
    ArrangeAsk, Change, ChangeAsk, FoundClaude, Guide, Reply, Request, Status, Step,
};

fn at(stage: &str) -> Status {
    let mut status = empty();
    assert!(guided::play(stage, &mut status));
    status
}

/// A daemon that goes on as the Human does what is next.
fn room(stage: &str) -> impl FnMut(&Request) -> Reply + Send + 'static {
    let mut status = at(stage);
    // One look before another machine arrives.
    let mut looks = 0;
    move |request| {
        match request {
            Request::Status => {
                looks += 1;
                if looks == 2 && status.machines.len() == 1 {
                    guided::play("machines", &mut status);
                }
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
            Request::SetLead { .. } => assert!(guided::play("talk", &mut status)),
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
    // Wait for the machine, add both, choose the lead, and write to it.
    world.person(&["1", "1", "1 2", "1", "1", "1", "1", ""]);
    assert_eq!(led(&mut world, room("empty")).await, 0);
    let shown = world.out.text() + &world.err.text();
    for text in [
        "Set up your room  1 of 6 done",
        "The other machine is in the room.",
        "3 of 6 done",
        "The answer came.",
        "Your room works.",
    ] {
        assert!(shown.contains(text), "{text}: {shown}");
    }
    let changes = world.changes();
    let sent = |is: fn(&Request) -> bool| changes.iter().filter(|one| is(one)).count();
    assert_eq!(sent(|one| matches!(one, Request::EnableAgent { .. })), 2);
    assert_eq!(sent(|one| matches!(one, Request::SetLead { .. })), 1);
    assert_eq!(sent(|one| matches!(one, Request::Send { .. })), 1);
}

#[tokio::test]
async fn steps_are_skipped_and_the_list_is_hidden() {
    let mut world = World::new();
    // Skips the machines, and then hides the list.
    world.person(&["2", "4"]);
    assert_eq!(led(&mut world, room("empty")).await, 0);
    let set = |hidden| {
        Request::Arrange(ArrangeAsk::SetGuide {
            hidden,
            skipped: vec![Step::Machines],
        })
    };
    // The other machine came meanwhile, and what was skipped stays so.
    assert_eq!(world.changes()[0], set(false));
    assert!(matches!(
        world.changes()[1],
        Request::Arrange(ArrangeAsk::SetGuide { hidden: true, .. })
    ));
}

#[tokio::test]
async fn auto_is_asked_for_the_whole_room() {
    let mut status = at("talk");
    status.settings.approval = None;
    status.pin_set = true;
    let mut world = World::new();
    // Auto. The daemon then says no, and the step is offered again.
    world.person(&["2", "4"]);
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

#[tokio::test]
async fn stopping_says_how_to_go_on() {
    let mut world = World::new();
    world.person(&["3"]);
    assert_eq!(led(&mut world, room("empty")).await, 0);
    assert!(
        world
            .err
            .text()
            .contains("To go on, run `murmur setup` again.")
    );
    assert!(world.changes().is_empty());
}

/// With a line end inside, a pasted command would not run.
#[tokio::test]
async fn commands_to_copy_stay_whole_in_a_narrow_terminal() {
    let mut world = World::new();
    world.env.width = Some(40);
    world.person(&["3"]);
    led(&mut world, room("empty")).await;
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
        (None, "Next step: Agents. `murmur setup` leads you."),
        (Some(100), "Agents  murmur setup leads you"),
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
