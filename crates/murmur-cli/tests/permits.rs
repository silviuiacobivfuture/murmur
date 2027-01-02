//! `murmur machines allow`, the offer after setup, and what moves on other machines.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Allowed, Area, ArrangeAsk, ControlAsk, ControlReply, Failure, Permit, Permits, Permitted,
    Reply, Request, Secret, StartAsk, StartFolders,
};

/// The machine, the parts, the folders and the password of each wish.
type Wish = (
    String,
    bool,
    Vec<Area>,
    Option<StartFolders>,
    Option<String>,
);

fn wishes(world: &World) -> Vec<Wish> {
    let wishes = world
        .changes()
        .into_iter()
        .filter_map(|request| match request {
            Request::Control(ControlAsk::Permit {
                machine,
                allowed,
                parts,
                folders,
                password,
            }) => Some((
                machine.to_string(),
                allowed,
                parts,
                folders,
                password.map(|Secret(text)| text),
            )),
            _ => None,
        });
    wishes.collect()
}

fn failure(code: &str) -> Failure {
    Failure {
        code: code.into(),
        message: "studio wants to see more".into(),
        why: "it is so".into(),
        fix: "do something".into(),
    }
}

/// Other machines want the password. Laptop is off.
fn answer(request: &Request) -> Reply {
    let Request::Control(ask) = request else {
        return match request {
            Request::Status => Reply::Status(status()),
            _ => Reply::Done,
        };
    };
    Reply::Control(match ask {
        ControlAsk::Permit { machine, .. } if machine.as_str() == "laptop" => {
            return Reply::Failed(failure("control.away"));
        }
        ControlAsk::Permit {
            machine,
            allowed: true,
            password: None,
            ..
        } if machine.as_str() != "desk" => return Reply::Failed(failure("proof.password")),
        ControlAsk::Permit { parts, .. } => ControlReply::Permitted {
            parts: parts
                .iter()
                .map(|part| Permitted {
                    part: *part,
                    problem: None,
                })
                .collect(),
        },
        ControlAsk::Permits => ControlReply::Permits {
            machines: vec![
                Permits {
                    machine: label("desk"),
                    is_this: true,
                    parts: Area::ALL
                        .map(|part| Permit::new("desk", part, Allowed::Paused))
                        .into(),
                    problem: None,
                },
                Permits {
                    machine: label("laptop"),
                    is_this: false,
                    parts: Vec::new(),
                    problem: Some(failure("control.away")),
                },
            ],
        },
        _ => return Reply::Done,
    })
}

#[tokio::test]
async fn it_says_what_opens_and_asks_for_the_password_once() {
    let mut world = World::new();
    world.person(&["1"]);
    world.pins(&["the password"]);
    let line = ["machines", "allow", "on", "--on", "studio"];
    assert_eq!(world.run(&line, answer).await, 0, "{}", world.err.text());
    let said = world.err.text();
    for term in [
        "change the settings of studio",
        "start Claude on studio",
        "open a terminal on studio",
        "needs the PIN",
    ] {
        assert!(said.contains(term), "{term}: {said}");
    }
    let wishes = wishes(&world);
    assert_eq!(wishes.len(), 2);
    assert_eq!(wishes[0].2, Area::ALL);
    assert_eq!(wishes[0].3, None);
    assert_eq!(wishes[1].4.as_deref(), Some("the password"));
    let done = world.out.text();
    assert!(
        done.contains("studio: open for settings, new agents, SSH"),
        "{done}"
    );
}

#[tokio::test]
async fn parts_can_be_left_out_and_folders_named() {
    let mut world = World::new();
    let line = [
        "machines",
        "allow",
        "on",
        "--without",
        "ssh",
        "--folder",
        "/work",
    ];
    assert_eq!(world.run(&line, answer).await, 0, "{}", world.err.text());
    let found = wishes(&world);
    assert_eq!(found[0].0, "desk");
    assert_eq!(found[0].2, [Area::Control, Area::Starts]);
    assert_eq!(found[0].3.as_ref().unwrap().list, ["/work"]);
    assert!(!world.err.text().contains("terminal on"));

    let mut world = World::new();
    let line = ["machines", "allow", "off", "--on", "studio"];
    assert_eq!(world.run(&line, answer).await, 0);
    assert_eq!(wishes(&world)[0].2, Area::ALL);
    assert!(!wishes(&world)[0].1);
    let mut world = World::new();
    let line = [
        "machines",
        "allow",
        "on",
        "--without",
        "ssh",
        "--without",
        "control",
        "--without",
        "starts",
    ];
    assert_eq!(world.run(&line, answer).await, 2);
}

#[tokio::test]
async fn all_machines_get_an_answer_each_and_one_that_is_off_is_named() {
    let mut world = World::new();
    world.pins(&["the password"]);
    let line = ["machines", "allow", "on", "--on-all", "--any-folder"];
    assert_eq!(world.run(&line, answer).await, 1);
    let said = world.out.text();
    assert!(said.contains("desk: open for"), "{said}");
    assert!(said.contains("laptop: nothing changed"), "{said}");
    let mut names: Vec<_> = wishes(&world).into_iter().map(|wish| wish.0).collect();
    names.dedup();
    let own = status().machines.into_iter().filter(|one| !one.is_foreign);
    assert_eq!(names.len(), own.count());

    // A wrong one is not tried on the next machine.
    let mut world = World::new();
    let wrong = |request: &Request| match request {
        Request::Status => Reply::Status(status()),
        _ => Reply::Failed(failure("proof.wrong_password")),
    };
    assert_ne!(world.run(&line, wrong).await, 0);
    assert_eq!(wishes(&world).len(), 1);
}

#[tokio::test]
async fn it_shows_what_is_open_and_an_agent_cannot_open_anything() {
    let mut world = World::new();
    assert_eq!(world.run(&["machines", "allow"], answer).await, 0);
    let said = world.out.text();
    for word in ["desk (this one)", "paused", "laptop", "not known"] {
        assert!(said.contains(word), "{word}: {said}");
    }
    let mut world = World::new();
    world.env.inside_claude = true;
    let line = ["machines", "allow", "on"];
    assert_eq!(world.run(&line, answer).await, 2);
    assert!(wishes(&world).is_empty());
}

fn offering(request: &Request) -> Reply {
    match request {
        Request::Status => {
            let mut status = status();
            status.offers_permits = true;
            Reply::Status(status)
        }
        request => answer(request),
    }
}

#[tokio::test]
async fn murmur_offers_it_once_and_not_now_is_an_answer() {
    let mut world = World::new();
    world.env.width = Some(80);
    world.person(&["1"]);
    assert_eq!(world.run(&[], offering).await, 0, "{}", world.err.text());
    assert!(world.err.text().contains("murmur machines allow on"));
    let not_now = Request::Control(ControlAsk::NotNow);
    assert!(world.changes().contains(&not_now));
    assert!(wishes(&world).is_empty());

    let mut world = World::new();
    world.env.width = Some(80);
    world.person(&["3", "1"]);
    assert_eq!(world.run(&[], offering).await, 0, "{}", world.err.text());
    assert_eq!(wishes(&world)[0].2, [Area::Control, Area::Starts]);

    // A script is not asked.
    let mut world = World::new();
    assert_eq!(world.run(&["status"], offering).await, 0);
    assert!(!world.changes().contains(&not_now));
}

#[tokio::test]
async fn that_starts_now_bring_leads_too_is_told_to_the_human_only() {
    let telling = |request: &Request| match request {
        Request::Status => {
            let mut status = status();
            status.roles.tells_starts = true;
            Reply::Status(status)
        }
        request => answer(request),
    };
    for (place, request) in [
        ("1", Request::Start(StartAsk::Keep)),
        ("2", Request::AllowStart { allowed: false }),
    ] {
        let mut world = World::new();
        world.env.width = Some(80);
        world.person(&[place]);
        assert_eq!(world.run(&[], telling).await, 0, "{}", world.err.text());
        assert!(world.err.text().contains("has no lead"));
        assert_eq!(world.changes(), [request]);
    }
    // Inside Claude Code, nobody is asked.
    let mut world = World::new();
    world.env.inside_claude = true;
    world.person(&["1"]);
    assert_eq!(world.run(&[], telling).await, 0);
    assert!(world.changes().is_empty());
}

#[tokio::test]
async fn an_agent_moves_on_its_own_machine() {
    let mut world = World::new();
    let line = ["agents", "move", "api@studio", "work"];
    assert_eq!(world.run(&line, answer).await, 0, "{}", world.err.text());
    let is_it = |request: &Request| match request {
        Request::Control(ControlAsk::Do {
            machine, change, ..
        }) => {
            let ask = ArrangeAsk::MoveAgent {
                agent: label("api"),
                to: "work".into(),
            };
            machine.as_str() == "studio" && **change == Request::Arrange(ask)
        }
        _ => false,
    };
    assert!(world.changes().iter().any(is_it));
}
