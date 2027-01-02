//! What logs a place in: only the password of the Human, compared for a request that was
//! carried out. Here is every request with a password, a PIN or another secret.

mod backup;

use std::collections::BTreeSet;

use murmur_core::Label;
use murmur_proto::*;

use super::login::{alone, at, change, code, is_in, secret, terminal};
use crate::common::*;

const WRONG: &str = "a wrong password";
const NEW: &str = "completely new words";
const PIN: &str = "4711";
/// Of a room that somebody else made.
const TRAP: &str = "words of the trap";
const TRAPS_PIN: &str = "1111";

fn label(name: &str) -> Label {
    name.parse().unwrap()
}

fn some(text: &str) -> Option<Secret> {
    Some(secret(text))
}

fn login(ask: LoginAsk) -> Request {
    Request::Login(ask)
}

fn create(password: &str, name: &str) -> Request {
    Request::CreateRoom {
        room: label(name),
        machine: label("alpha"),
        password: some(password),
        another: true,
        pin: FirstPin::None,
    }
}

fn invite(password: &str) -> Request {
    Request::Invite {
        human: Some(label("bo")),
        owner: Some(label("ann")),
        password: some(password),
    }
}

fn set_pin(current: Option<&str>, new: Option<&str>, password: &str) -> Request {
    Request::SetPin {
        current: current.map(secret),
        new: new.map(secret),
        password: some(password),
    }
}

fn reset_pin(password: &str, new: Option<&str>) -> Request {
    Request::ResetPin {
        password: secret(password),
        new: new.map(secret),
    }
}

fn enter(password: &str, rooms: Vec<[u8; 16]>) -> Request {
    let password = secret(password);
    login(LoginAsk::Enter { rooms, password })
}

fn remove(password: &str) -> Request {
    login(LoginAsk::Remove {
        machine: label("nobody"),
        password: secret(password),
    })
}

fn change_password(current: Option<&str>) -> Request {
    Request::ChangePassword {
        password: secret(NEW),
        current: current.map(secret),
    }
}

fn nets(password: &str) -> Request {
    Request::ChangeNets {
        change: NetChange::Remove { net: label("none") },
        password: secret(password),
    }
}

/// How a request ends, and whether its place is logged in then.
type Row = (Request, &'static str, bool);

/// A room of somebody else, with a password and a PIN that they know.
async fn trap(addresses: &Addresses) -> (Machine, Request) {
    let trap = Machine::start(addresses).await;
    trap.ask(create(TRAP, "trap")).await.unwrap();
    let pin = Request::SetPin {
        current: None,
        new: some(TRAPS_PIN),
        password: some(TRAP),
    };
    trap.ask(pin).await.unwrap();
    let through = *addresses.lock().unwrap().last().unwrap();
    let join = Request::Join {
        through,
        machine: label("alpha"),
        password: secret(TRAP),
        room: None,
        another: true,
    };
    (trap, join)
}

/// The names of the requests that were tried.
fn names<'a>(rows: impl Iterator<Item = &'a Request>) -> BTreeSet<String> {
    rows.map(|request| name(&serde_json::to_value(request).unwrap()))
        .collect()
}

fn name(json: &serde_json::Value) -> String {
    let word = |key: &str| json[key].as_str().unwrap_or_default();
    format!("{} {}", word("request"), word("ask"))
}

async fn try_all(machine: &Machine, rows: &[Row]) {
    let mut wrong = Vec::new();
    for (number, (request, ends, logs_in)) in rows.iter().enumerate() {
        let place = terminal(&format!("{number} {ends}"));
        let mut client = at(machine, place.clone()).await;
        let end = code(&mut client, request).await;
        let mut next = at(machine, place).await;
        let is_in = is_in(&mut next).await;
        let after = code(&mut next, &change()).await;
        // In a room with a PIN, that is the next question.
        let counts = match logs_in {
            true => ["done", "control.locked"].contains(&after.as_str()),
            false => after == "login.needed",
        };
        if end != *ends || is_in != *logs_in || !counts {
            let what = names([request].into_iter());
            wrong.push(format!("{number} {what:?}: {end}, {is_in}, {after}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_password_of_the_human_logs_in() {
    let a = alone().await;
    let (_trap, join) = trap(&a.addresses).await;
    let rows = without_a_pin(join);
    try_all(&a, &rows).await;
    let with_pin = [
        // The first one.
        (set_pin(None, Some(PIN), WRONG), "pair.rejected", false),
        (set_pin(None, Some(PIN), PASSWORD), "done", true),
        // Somebody is logged in elsewhere, and knows the PIN.
        (Request::Unlock { pin: secret(PIN) }, "done", false),
        (set_pin(Some(PIN), Some("4712"), WRONG), "done", false),
        (set_pin(Some("4712"), Some(PIN), PASSWORD), "done", false),
        (reset_pin(WRONG, Some("4712")), "pair.rejected", false),
        (reset_pin(PASSWORD, None), "done", true),
        (change_password(Some(PASSWORD)), "done", true),
    ];
    try_all(&a, &with_pin).await;

    // Whoever adds a request with a secret has to say here what it does.
    let all = rows.iter().chain(&with_pin).map(|(request, ..)| request);
    let mut tried = names(all);
    // Those of a program and not of the Human, or for a phone.
    // The key of `ssh connect` is a public one.
    tried.extend(["open_dialog ", "handover ", "ssh connect"].map(String::from));
    let secrets = ["password", "pin", "current", "new", "key", "code", "token"];
    for line in include_str!("../../../murmur-proto/tests/frozen/requests.txt").lines() {
        let json: serde_json::Value = serde_json::from_str(line).unwrap();
        let has_one = secrets.iter().any(|key| json[*key].is_string());
        assert!(!has_one || tried.contains(&name(&json)), "{line}");
    }
}

fn without_a_pin(join: Request) -> Vec<Row> {
    let unlock = |pin: &str| Request::Unlock { pin: secret(pin) };
    let log_in = |password: &str, once| {
        let password = secret(password);
        login(LoginAsk::In { password, once })
    };
    let default = |new: &str, current: Option<&str>| {
        Request::Defaults(DefaultsAsk::Password {
            new: some(new),
            current: current.map(secret),
        })
    };
    let default_pin = Request::Defaults(DefaultsAsk::Pin {
        new: some(PIN),
        current: None,
    });
    let elsewhere = LoginAsk::Join {
        through: "127.0.0.1:9".parse().unwrap(),
        machine: label("alpha"),
        password: secret(TRAP),
        current: some(PASSWORD),
    };
    let there = Request::Control(ControlAsk::Do {
        machine: label("beta"),
        change: Box::new(change()),
        room: None,
        sure: true,
        password: some(PASSWORD),
    });
    let bring = Request::Control(ControlAsk::Bring {
        machine: label("beta"),
        into: "home".into(),
        name: None,
        password: secret(PASSWORD),
    });
    let allow = Request::Control(ControlAsk::Allow {
        machine: label("alpha"),
        allowed: true,
        before: None,
        password: some(PASSWORD),
    });
    let ssh = Request::Ssh(SshAsk::Allow {
        machine: label("alpha"),
        allowed: true,
        port: None,
        before: None,
        password: some(PASSWORD),
    });
    let starts = Request::Start(StartAsk::Allow {
        machine: label("alpha"),
        allowed: true,
        folders: None,
        pin: secret(PIN),
        before: None,
        password: some(PASSWORD),
    });
    let accept = Request::AcceptInvitation {
        code: secret("murmur-nothing"),
        machine: label("alpha"),
        another: true,
        own: false,
    };
    let permit = Request::Control(ControlAsk::Permit {
        machine: label("alpha"),
        allowed: true,
        parts: vec![Area::Ssh],
        folders: None,
        password: some(PASSWORD),
    });
    let (address, key) = ("https://plane.example".to_owned(), secret(PASSWORD));
    let check = Request::Plane(PlaneAsk::Check {
        address: address.clone(),
        key: key.clone(),
        workspace: None,
    });
    let connect = Request::Plane(PlaneAsk::Connect {
        address,
        workspace: "shop".into(),
        key,
        you: None,
        own_account: false,
        name: None,
        account: None,
        switch: false,
    });
    let log = |password: &str| {
        let password = secret(password);
        Request::Log(LogAsk::Open { password })
    };
    let drive = Request::Drive(DriveAsk::Change {
        agent: "api@alpha".parse().unwrap(),
        change: Box::new(ClaudeChange::RemoveServer {
            name: "db".into(),
            scope: ClaudeScope::Folder,
        }),
        sure: true,
        password: some(PASSWORD),
    });
    let sign_in = Request::Page(PageAsk::SignIn {
        password: secret(PASSWORD),
        name: label("pixel"),
        from: "127.0.0.1".parse().unwrap(),
    });
    let rows = vec![
        (log_in(WRONG, false), "pair.rejected", false),
        (log_in(PASSWORD, false), "done", true),
        // Only for that connection.
        (log_in(PASSWORD, true), "done", false),
        (login(LoginAsk::Use { key: secret(WRONG) }), "done", false),
        (unlock(WRONG), "pair.rejected", false),
        (unlock(PASSWORD), "done", true),
        // Nobody looks at this password, since there is no PIN and none comes.
        (set_pin(None, None, WRONG), "done", false),
        (set_pin(None, None, PASSWORD), "done", false),
        (reset_pin(WRONG, None), "pair.rejected", false),
        // It is right, but there was nothing to do.
        (reset_pin(PASSWORD, None), "done", false),
        // The password of a room that somebody else made.
        (join, "done", false),
        (login(elsewhere), "net.unreachable", false),
        (invite(WRONG), "pair.rejected", false),
        (invite(PASSWORD), "done", true),
        (create(WRONG, "one"), "pair.rejected", false),
        (create(PASSWORD, "home"), "room.name_taken", false),
        (create(PASSWORD, "two"), "done", true),
        (enter(WRONG, vec![]), "pair.rejected", false),
        (enter(PASSWORD, vec![]), "done", false),
        (enter(PASSWORD, vec![[7; 16]]), "done", true),
        (remove(WRONG), "pair.rejected", false),
        (remove(PASSWORD), "machine.unknown", false),
        (nets(WRONG), "pair.rejected", false),
        (nets(PASSWORD), "net.unknown", false),
        (change_password(None), "password.old_needed", false),
        (change_password(Some(WRONG)), "pair.rejected", false),
        (default(NEW, None), "defaults.other_room", false),
        (default(TRAP, Some(NEW)), "defaults.other_room", false),
        (default_pin, "defaults.other_room", false),
        (login(LoginAsk::Forgot { new: secret(NEW) }), "done", false),
        (login(LoginAsk::Stop), "done", false),
        (accept, "invite.invalid", false),
        // These want a login, whatever is in them.
        (there, "login.needed", false),
        (bring, "login.needed", false),
        (allow, "login.needed", false),
        (ssh, "login.needed", false),
        (permit, "login.needed", false),
        (check, "login.needed", false),
        (connect, "login.needed", false),
        (starts, "machine.unknown", false),
        // It opens the log, and nothing else.
        (log(WRONG), "pair.rejected", false),
        (log(PASSWORD), "done", false),
        (drive, "login.needed", false),
        // Only the page hands a password over, since it alone knows where somebody is.
        (sign_in, "control.locked", false),
    ];
    rows.into_iter().chain(backup::rows()).collect()
}

/// The first password is chosen, and not compared with anything.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_chooses_the_first_password_logs_in_with_it() {
    let a = Machine::start(&Addresses::default()).await;
    let mut one = at(&a, terminal("one")).await;
    assert_eq!(code(&mut one, &create(PASSWORD, "home")).await, "done");
    assert!(!is_in(&mut at(&a, terminal("one")).await).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pin_of_a_room_that_somebody_else_made_opens_no_other_one() {
    let a = alone().await;
    let (_trap, join) = trap(&a.addresses).await;
    let mut left = at(&a, terminal("left")).await;
    assert_eq!(code(&mut left, &join).await, "done");
    let room = "trap".into();
    left.request(&Request::Select { room }).await.unwrap();
    let arrives = async {
        while !matches!(left.request(&Request::Status).await, Ok(Reply::Status(one)) if one.pin_set)
        {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(PATIENCE, arrives).await.unwrap();
    let pin = secret(TRAPS_PIN);
    assert_eq!(code(&mut left, &Request::Unlock { pin }).await, "done");
    let room = "home".into();
    left.request(&Request::Select { room }).await.unwrap();
    assert_eq!(code(&mut left, &change()).await, "login.needed");
    assert!(!is_in(&mut at(&a, terminal("left")).await).await);
}
