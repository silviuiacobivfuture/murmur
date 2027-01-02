//! `--on MACHINE`: another machine of the Human carries it out.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    ArrangeAsk, ControlAsk, ControlReply, DefaultsAsk, FirstPin, LocalAsk, LocalCheck, LocalReply,
    NetChange, Reply, Request, RouteAsk,
};

/// What went to another machine: its name, the room there, the request, and if the
/// Human knew what happens.
type Done = (String, Option<String>, Request, bool);

fn asked(world: &World) -> Vec<Done> {
    let control = world
        .changes()
        .into_iter()
        .filter_map(|request| match request {
            Request::Control(ControlAsk::Do {
                machine,
                room,
                change,
                sure,
                ..
            }) => Some((machine.to_string(), room, *change, sure)),
            _ => None,
        });
    control.collect()
}

fn done(answer: Reply) -> Reply {
    Reply::Control(ControlReply::Done {
        answer: Box::new(answer),
    })
}

/// That machine warns first, and then does it.
fn there(request: &Request) -> Reply {
    match request {
        Request::Status => Reply::Status(status()),
        Request::Control(ControlAsk::Do { change, sure, .. }) => match &**change {
            Request::Leave | Request::Local(LocalAsk::Restart) if !sure => {
                Reply::Control(ControlReply::Warns {
                    lines: vec!["It is away for some seconds.".into()],
                })
            }
            Request::Local(LocalAsk::Check) => done(Reply::Local(LocalReply {
                checks: vec![LocalCheck {
                    name: "Hotkeys".into(),
                    level: "warning".into(),
                    found: "not set up".into(),
                    lost: None,
                    fix: Some("murmur hotkeys install".into()),
                    code: None,
                    can_repair: true,
                }],
                ..LocalReply::default()
            })),
            Request::Local(_) => done(Reply::Local(LocalReply {
                begun: true,
                ..LocalReply::default()
            })),
            Request::Route(RouteAsk::Show) => done(Reply::Router {
                always_ask: true,
                tune: Default::default(),
                router: murmur_proto::RouterInfo::default(),
            }),
            Request::Defaults(DefaultsAsk::Show) => done(Reply::Defaults {
                password: true,
                pin: true,
            }),
            Request::ChangeNets { .. } => Reply::Control(ControlReply::Trying {
                id: "1a".into(),
                seconds: 120,
                text: "studio moves now.".into(),
            }),
            _ => done(Reply::Done),
        },
        _ => Reply::Done,
    }
}

const OTHER: &str = "studio";

#[tokio::test]
async fn a_command_goes_to_the_other_machine_and_its_own_name_stays_here() {
    let mut world = World::new();
    let line = ["router", "always", "--on", OTHER];
    assert_eq!(world.run(&line, there).await, 0, "{}", world.err.text());
    let set = Request::Route(RouteAsk::Set { always_ask: true });
    assert_eq!(asked(&world), [(OTHER.into(), None, set.clone(), false)]);

    let status = status();
    let mut machines = status.machines.iter();
    let this = machines.find(|machine| machine.is_this).unwrap();
    let mut world = World::new();
    let line = ["router", "always", "--on", this.name.as_str()];
    assert_eq!(world.run(&line, there).await, 0);
    assert!(asked(&world).is_empty());
    assert!(world.changes().contains(&set));
}

#[tokio::test]
async fn what_ends_something_is_said_first_and_needs_a_yes() {
    let line = ["service", "restart", "--on", OTHER];
    let mut world = World::new();
    world.person(&["n"]);
    assert_eq!(world.run(&line, there).await, 4);
    let sure: Vec<_> = asked(&world).into_iter().map(|it| it.3).collect();
    assert_eq!(sure, [false]);
    let said = world.err.text();
    assert!(said.contains("It is away for some seconds."), "{said}");

    let mut world = World::new();
    world.person(&["y"]);
    assert_eq!(world.run(&line, there).await, 0);
    let sure: Vec<_> = asked(&world).into_iter().map(|it| it.3).collect();
    assert_eq!(sure, [false, true]);
    assert!(world.out.text().contains("starts again on studio"));

    // A script has to say so with a flag.
    let mut world = World::new();
    let quiet = ["leave", "--on", OTHER, "--json"];
    assert_eq!(world.run(&quiet, there).await, 2);
    let mut world = World::new();
    let quiet = ["--room", "work", "leave", "--on", OTHER, "--yes"];
    assert_eq!(world.run(&quiet, there).await, 0);
    let leave = (OTHER.into(), Some("work".into()), Request::Leave, true);
    assert_eq!(asked(&world), [leave]);
}

#[tokio::test]
async fn the_doctor_of_another_machine_says_what_it_found() {
    let mut world = World::new();
    assert_eq!(world.run(&["doctor", "--on", OTHER], there).await, 0);
    let said = world.out.text();
    assert!(
        said.contains("Hotkeys") && said.contains("not set up"),
        "{said}"
    );
    assert!(said.contains("murmur doctor --fix --on studio"), "{said}");
}

#[tokio::test]
async fn another_net_is_only_tried_and_the_password_is_not_asked() {
    let mut world = World::new();
    let line = ["net", "use", "work", "--on", OTHER, "--yes"];
    let nets = |request: &Request| match request {
        Request::Control(ControlAsk::Do { change, .. }) if **change == Request::Nets => {
            done(Reply::Nets(murmur_proto::Nets::default()))
        }
        request => there(request),
    };
    assert_eq!(world.run(&line, nets).await, 0, "{}", world.err.text());
    let said = world.out.text();
    assert!(said.contains("goes back by itself"), "{said}");
    let asked = asked(&world);
    let is_it = |done: &Done| {
        matches!(&done.2, Request::ChangeNets { change: NetChange::Use { net }, password }
            if net.as_str() == "work" && password.0.is_empty())
    };
    assert!(asked.iter().any(is_it), "{asked:?}");
}

#[tokio::test]
async fn a_new_room_there_takes_its_defaults() {
    let mut world = World::new();
    let line = ["room", "new", "shop", "--on", OTHER, "--default-pin"];
    assert_eq!(world.run(&line, there).await, 0, "{}", world.err.text());
    let asked = asked(&world);
    let is_it = |done: &Done| {
        matches!(&done.2, Request::CreateRoom { machine, password: None, pin: FirstPin::Default, .. }
            if machine.as_str() == OTHER)
    };
    assert!(asked.iter().any(is_it), "{asked:?}");
    let mut world = World::new();
    let line = ["room", "rename", "shop", "store", "--on", OTHER];
    assert_eq!(world.run(&line, there).await, 0, "{}", world.err.text());
    let name = label("store");
    let rename = Request::Arrange(ArrangeAsk::RenameRoom { name });
    let expected = (OTHER.into(), Some("shop".into()), rename, false);
    assert_eq!(common_last(&world), expected);
}

fn common_last(world: &World) -> Done {
    asked(world).pop().unwrap()
}

#[tokio::test]
async fn a_change_waits_for_a_machine_that_is_off() {
    let mut world = World::new();
    let away = |request: &Request| match request {
        Request::Control(ControlAsk::Do { .. }) => {
            Reply::Control(ControlReply::Waits { id: "1a".into() })
        }
        request => there(request),
    };
    let line = ["router", "unsure", "--on", OTHER];
    assert_eq!(world.run(&line, away).await, 0);
    let said = world.out.text();
    assert!(said.contains("murmur machines waiting"), "{said}");
}

#[tokio::test]
async fn an_agent_cannot_say_yes_for_a_machine() {
    let mut world = World::new();
    world.env.inside_claude = true;
    let line = ["machines", "allow-control", "on", "--on", OTHER];
    assert_eq!(world.run(&line, there).await, 2);
    assert!(world.err.text().contains("cli.by_hand"));
    let mut world = World::new();
    assert_eq!(world.run(&line, there).await, 0);
    let yes = |request: &Request| {
        matches!(
            request,
            Request::Control(ControlAsk::Allow { allowed: true, .. })
        )
    };
    assert!(world.changes().iter().any(yes));
}

#[tokio::test]
async fn what_no_other_machine_does_is_refused_here() {
    let mut world = World::new();
    let line = ["net", "add", "work", "--on", OTHER];
    assert_eq!(world.run(&line, there).await, 1);
    let mut world = World::new();
    let line = ["net", "remove", "work", "--on", OTHER];
    let nets = |request: &Request| match request {
        Request::Control(ControlAsk::Do { .. }) => done(Reply::Nets(murmur_proto::Nets::default())),
        request => there(request),
    };
    assert_eq!(world.run(&line, nets).await, 2);
    assert!(world.err.text().contains("--on"));
}
