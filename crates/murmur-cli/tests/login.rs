//! Logging in, the murmur password, and commands that find out they need it.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_proto::{
    Failure, FoundHuman, LoginAsk, LoginInfo, LoginReply, PlaneAsk, Reply, Request, RoomState,
    RoomThere, Secret,
};

const PASSWORD: &str = "correct horse";
const PIN: &str = "2468";

fn secret(text: &str) -> Secret {
    Secret(text.into())
}

/// Of a Human with a password, who is not logged in. `has_pin`: so has the room.
fn daemon(has_pin: bool) -> impl FnMut(&Request) -> Reply + Send {
    let (mut is_in, mut typed, mut is_unlocked) = (false, false, !has_pin);
    move |request| match request {
        Request::Status => Reply::Status(status()),
        Request::Unlock { pin } if pin.0 == PASSWORD => {
            (is_in, typed) = (true, true);
            Reply::Done
        }
        Request::Unlock { pin } if pin.0 == PIN => {
            is_unlocked = true;
            Reply::Done
        }
        Request::Unlock { .. } => refuse("pair.rejected"),
        Request::Login(LoginAsk::In { password, .. }) if password.0 == PASSWORD => {
            (is_in, typed) = (true, true);
            state(is_in)
        }
        Request::Login(LoginAsk::In { .. }) => refuse("pair.rejected"),
        Request::Login(LoginAsk::Rooms) => Reply::Login(LoginReply::Rooms { rooms: vec![] }),
        Request::Login(LoginAsk::Remove { .. }) => {
            Reply::Login(LoginReply::Removed { missed: vec![] })
        }
        Request::Login(_) => state(is_in),
        Request::ChangePassword { .. } | Request::Plane(PlaneAsk::Accounts) => Reply::Done,
        _ if !is_in => refuse("login.needed"),
        _ if !is_unlocked => refuse("control.locked"),
        Request::RemoveMachine { .. } if !std::mem::take(&mut typed) => refuse("login.password"),
        _ => Reply::Done,
    }
}

fn state(logged_in: bool) -> Reply {
    Reply::Login(LoginReply::State(LoginInfo {
        has_password: true,
        logged_in,
        ..LoginInfo::default()
    }))
}

const CHANGE: [&str; 4] = ["policy", "set", "auto", "api@desk"];

/// Nothing that was typed is on the screen or in a question.
fn assert_hidden(world: &World) {
    let prompts = world.prompts.lock().unwrap().join("\n");
    let said = world.out.text() + &world.err.text() + &prompts;
    for typed in [PASSWORD, PIN, "completely new"] {
        assert!(!said.contains(typed), "{typed} in {said}");
    }
}

#[tokio::test]
async fn a_command_asks_for_the_login_that_is_missing_and_goes_on() {
    for (has_pin, typed) in [(false, &[PASSWORD][..]), (true, &[PASSWORD, PIN])] {
        let mut world = World::new();
        world.pins(typed);
        let code = world.run(&CHANGE, daemon(has_pin)).await;
        assert_eq!(code, 0, "{}", world.err.text());
        assert!(world.err.text().contains("once in each terminal"));
        assert_hidden(&world);
    }
    let mut world = World::new();
    world.pins(&["a wrong password"]);
    assert_ne!(world.run(&CHANGE, daemon(false)).await, 0);
    assert!(world.err.text().contains("pair.rejected"));
}

#[tokio::test]
async fn a_script_shows_the_password_for_one_command() {
    let mut world = World::new();
    world.stdin("correct horse\n2468\n");
    let line = [&CHANGE[..], &["--password-stdin"]].concat();
    let code = world.run(&line, daemon(true)).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let once = Request::Login(LoginAsk::In {
        password: secret(PASSWORD),
        once: true,
    });
    assert!(world.requests.lock().unwrap().contains(&once));
    assert_hidden(&world);
}

#[tokio::test]
async fn where_nobody_can_type_it_says_what_to_do() {
    for how in ["claude", "json", "script"] {
        let mut world = World::new();
        if how != "script" {
            world.pins(&[]);
        }
        world.env.inside_claude = how == "claude";
        let mut line = CHANGE.to_vec();
        line.extend((how == "json").then_some("--json"));
        assert_ne!(world.run(&line, daemon(false)).await, 0, "{how}");
        let said = world.err.text();
        assert!(!said.contains("once in each terminal"), "{how}: {said}");
    }
}

#[tokio::test]
async fn what_cannot_be_undone_asks_again_after_the_login() {
    let mut world = World::new();
    world.pins(&[PASSWORD]);
    let line = ["machines", "remove", "laptop", "--yes"];
    // It was typed for the login a moment before.
    let code = world.run(&line, daemon(false)).await;
    assert_eq!(code, 0, "{}", world.err.text());

    let mut world = World::new();
    world.pins(&[PASSWORD]);
    let mut others = daemon(false);
    others(&Request::Login(LoginAsk::In {
        password: secret(PASSWORD),
        once: false,
    }));
    let machine = "nobody".parse().unwrap();
    others(&Request::RemoveMachine { machine });
    let code = world.run(&line, others).await;
    assert_eq!(code, 0, "{}", world.err.text());
    assert_eq!(world.prompts.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn login_and_logout_are_said() {
    let mut world = World::new();
    world.pins(&["a wrong password", PASSWORD]);
    let code = world.run(&["login"], daemon(false)).await;
    assert_eq!(code, 0, "{}", world.err.text());
    assert!(world.out.text().contains("until the computer restarts"));
    assert_hidden(&world);
    for everywhere in [false, true] {
        let mut world = World::new();
        let mut line = vec!["logout"];
        line.extend(everywhere.then_some("--everywhere"));
        assert_eq!(world.run(&line, daemon(false)).await, 0);
        let out = Request::Login(LoginAsk::Out { everywhere });
        assert_eq!(world.changes(), [out]);
    }
}

#[tokio::test]
async fn a_new_machine_logs_in_and_takes_the_rooms_that_were_chosen() {
    let room = |id: u8, name: &str, state| RoomThere {
        id: [id; 16],
        name: name.parse().unwrap(),
        machines: vec!["desk".parse().unwrap()],
        is_own: true,
        state,
    };
    let mut is_own = false;
    let answer = move |request: &Request| {
        let Request::Login(ask) = request else {
            return Reply::Status(empty());
        };
        Reply::Login(match ask {
            LoginAsk::Find => LoginReply::Found {
                humans: vec![FoundHuman {
                    group: [9; 16],
                    name: None,
                    address: "100.64.0.7:4040".parse().unwrap(),
                    machines: vec!["desk".parse().unwrap()],
                }],
                silent: vec![],
            },
            LoginAsk::Join { .. } => {
                is_own = true;
                LoginReply::State(LoginInfo::default())
            }
            LoginAsk::Rooms => LoginReply::Rooms {
                rooms: vec![
                    room(1, "home", RoomState::Open),
                    room(2, "studio", RoomState::Open),
                ],
            },
            LoginAsk::Enter { rooms, .. } => LoginReply::Rooms {
                rooms: vec![
                    room(1, "home", RoomState::Open),
                    room(
                        2,
                        "studio",
                        match rooms.contains(&[2; 16]) {
                            true => RoomState::Here,
                            false => RoomState::Open,
                        },
                    ),
                ],
            },
            _ => LoginReply::State(LoginInfo {
                has_password: is_own,
                ..LoginInfo::default()
            }),
        })
    };
    let mut world = World::new();
    // The name of the machine, and the second room.
    world.person(&["laptop", "2"]);
    world.pins(&[PASSWORD]);
    let code = world.run(&["login"], answer).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let said = world.err.text();
    assert!(
        said.contains("laptop is one of your machines now"),
        "{said}"
    );
    assert!(said.contains("in the room studio now"), "{said}");
    let enter = Request::Login(LoginAsk::Enter {
        rooms: vec![[2; 16]],
        password: secret(PASSWORD),
    });
    assert!(world.changes().contains(&enter), "{:?}", world.changes());
    assert_hidden(&world);
}

#[tokio::test]
async fn the_password_of_other_machines_comes_with_the_one_of_this_machine() {
    let answer = |request: &Request| match request {
        Request::Login(LoginAsk::Find) => Reply::Login(LoginReply::Found {
            humans: vec![],
            silent: vec![],
        }),
        Request::Login(LoginAsk::Rooms) => Reply::Login(LoginReply::Rooms { rooms: vec![] }),
        Request::Login(_) => state(false),
        _ => Reply::Status(status()),
    };
    let mut world = World::new();
    world.person(&["laptop"]);
    world.pins(&[PASSWORD, "completely new"]);
    let line = ["login", "--through", "100.64.0.7:4040"];
    let code = world.run(&line, answer).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let join = Request::Login(LoginAsk::Join {
        through: "100.64.0.7:4040".parse().unwrap(),
        machine: "laptop".parse().unwrap(),
        password: secret("completely new"),
        current: Some(secret(PASSWORD)),
    });
    assert!(world.changes().contains(&join), "{:?}", world.changes());
    // Nobody is logged in by that alone.
    let log_in = Request::Login(LoginAsk::In {
        password: secret("completely new"),
        once: false,
    });
    assert!(world.requests.lock().unwrap().contains(&log_in));
    assert_hidden(&world);
}

#[tokio::test]
async fn the_password_is_changed_replaced_and_kept() {
    let mut world = World::new();
    world.pins(&[PASSWORD, "completely new", "completely new"]);
    let code = world.run(&["password"], daemon(false)).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let change = Request::ChangePassword {
        password: secret("completely new"),
        current: Some(secret(PASSWORD)),
    };
    assert_eq!(world.changes(), std::slice::from_ref(&change));
    assert_hidden(&world);
    // The one of now, and the new one below it.
    let mut world = World::new();
    world.stdin("correct horse\ncompletely new\n");
    let line = ["password", "change", "--password-stdin"];
    assert_eq!(world.run(&line, daemon(false)).await, 0);
    assert_eq!(world.changes(), [change]);
    let mut world = World::new();
    world.pins(&["completely new", "completely new"]);
    let code = world.run(&["password", "forgot"], daemon(false)).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let forgot = Request::Login(LoginAsk::Forgot {
        new: secret("completely new"),
    });
    assert_eq!(world.changes(), [forgot]);
    assert!(world.out.text().contains("24 hours"));
    let mut world = World::new();
    assert_eq!(world.run(&["password", "stop"], daemon(false)).await, 0);
    assert_eq!(world.changes(), [Request::Login(LoginAsk::Stop)]);
}

#[tokio::test]
async fn a_stolen_machine_leaves_everything_and_the_password_changes() {
    let mut world = World::new();
    world.pins(&[PASSWORD, "completely new", "completely new"]);
    let line = [
        "machines",
        "remove",
        "laptop",
        "--everywhere",
        "--stolen",
        "--yes",
    ];
    let code = world.run(&line, daemon(false)).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let expected = [
        Request::Login(LoginAsk::Remove {
            machine: "laptop".parse().unwrap(),
            password: secret(PASSWORD),
        }),
        Request::ChangePassword {
            password: secret("completely new"),
            current: Some(secret(PASSWORD)),
        },
    ];
    assert_eq!(world.changes(), expected);
    assert_hidden(&world);
}

/// What a machine knew it still knows, so the key of Plane has to be a new one.
#[tokio::test]
async fn after_a_removal_the_human_hears_that_plane_needs_a_new_key() {
    let mut others = daemon(false);
    let daemon = move |request: &Request| match request {
        Request::Plane(PlaneAsk::Accounts) => {
            let mut used = account("a1", "shop", true);
            used.problem = Some(Failure {
                code: "plane.key_lost".into(),
                message: "the key of shop was on laptop".into(),
                why: "laptop is not yours any more".into(),
                fix: "make a new key in Plane".into(),
            });
            Reply::PlaneAccounts {
                accounts: vec![used, account("a2", "team", false)],
            }
        }
        other => others(other),
    };
    let mut world = World::new();
    world.pins(&[PASSWORD]);
    let line = ["machines", "remove", "laptop", "--everywhere", "--yes"];
    assert_eq!(world.run(&line, daemon).await, 0, "{}", world.err.text());
    let text = world.err.text();
    assert!(text.contains("the key of shop was on laptop"), "{text}");
    assert!(text.contains("`murmur plane key shop`"), "{text}");
    assert!(!text.contains("plane key team"), "{text}");
}
