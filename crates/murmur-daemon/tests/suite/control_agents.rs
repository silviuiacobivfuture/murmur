//! Agents of another machine that change their room, an invitation that another machine
//! takes, and the version before the last update.

use murmur_proto::*;

use super::{
    changes::PIN,
    control::{beta, code, control, done, open, program, secret, wanted},
    humans::{self, invite},
};
use crate::common::{claude::*, *};

const FREE: &str = "aaaaaaaa-11c1-5252-8f83-b44272c89a39";
const HOME: &str = "bbbbbbbb-11c1-5252-8f83-b44272c89a39";

fn enable(session: &str) -> Request {
    Request::EnableAgent {
        claude_session: session.into(),
        name: None,
        title: Some("Another title".into()),
        // Agents may be started where agents worked, so nobody can just say this.
        folder: "/etc".into(),
        switch: false,
    }
}

fn to(agent: &str, room: &str) -> Request {
    Request::Arrange(ArrangeAsk::MoveAgent {
        agent: agent.parse().unwrap(),
        to: room.into(),
    })
}

fn create(room: &str, pin: FirstPin) -> Request {
    Request::CreateRoom {
        room: room.parse().unwrap(),
        machine: beta(),
        password: password(),
        another: true,
        pin,
    }
}

fn agents_of(status: &Status, room: &str) -> Vec<String> {
    let mut rooms = status.rooms.iter();
    let room = rooms.find(|one| one.name.as_str() == room).unwrap();
    room.agents.iter().map(ToString::to_string).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn claudes_of_another_machine_are_found_and_put_into_its_rooms() {
    let (a, mut b, mut human) = open().await;
    let claude = Claude::install(&mut b, quick()).await;
    // The first one leads the room, and the lead stays.
    a.enable("sa", "boss").await;
    b.enable(HOME, "api").await;
    a.until("beta is back", all_online(2)).await;
    let there = |change: Request, room: Option<&str>| wanted(change, room, false, None);
    for (room, pin) in [
        ("work", FirstPin::None),
        ("vault", FirstPin::New(secret("5566"))),
    ] {
        done(&mut human, there(create(room, pin), None)).await;
    }
    claude.set(
        "sessions",
        &format!(
            r#"[{{"pid":7,"cwd":"/shop","sessionId":"{FREE}","name":"Shop","status":"idle"}}]"#
        ),
    );
    let find = Request::Arrange(ArrangeAsk::FindClaudes);
    let found = done(&mut human, there(find.clone(), Some("work"))).await;
    let Reply::Claudes { claudes, .. } = found else {
        panic!("unexpected {found:?}");
    };
    let names: Vec<_> = claudes.iter().map(|one| one.title.as_str()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    // What this machine says about it does not count.
    done(&mut human, there(enable(FREE), Some("work"))).await;
    let mut inside = super::rooms::with(&b, "work").await;
    let Reply::Status(status) = inside.request(&Request::Status).await.unwrap() else {
        panic!("no status");
    };
    let machine = status.machines.iter().find(|one| one.is_this).unwrap();
    assert_eq!(machine.agents[0].folder, "/shop");
    assert_eq!(machine.agents[0].title, "Shop");
    let unknown = there(enable("cccccccc-11c1-5252-8f83-b44272c89a39"), Some("work"));
    assert_eq!(code(&mut human, unknown).await, "control.no_claude");

    // One that is an agent already moves, and keeps its name.
    done(&mut human, there(to("api", "work"), None)).await;
    let status = b.status().await;
    assert!(agents_of(&status, "home").is_empty());
    assert_eq!(agents_of(&status, "work").len(), 2);
    // A room with another PIN has to agree, whether they come or go.
    for request in [
        there(to("api", "vault"), Some("work")),
        there(enable(HOME), Some("vault")),
        there(find, Some("vault")),
    ] {
        assert_eq!(code(&mut human, request).await, "control.other_room");
    }
    let refused = code(&mut human, there(to("nobody", "work"), None)).await;
    assert_eq!(refused, "agent.not_enabled");
}

#[tokio::test(flavor = "multi_thread")]
async fn moves_wait_for_a_machine_that_is_off_each_for_itself() {
    let (a, mut b, mut human) = open().await;
    done(
        &mut human,
        wanted(create("work", FirstPin::None), None, false, None),
    )
    .await;
    // The first one leads the room, and the lead stays.
    a.enable("sa", "boss").await;
    b.until("the lead", |status| status.lead.is_some()).await;
    b.enable(HOME, "api").await;
    b.enable(FREE, "web").await;
    b.stop().await;
    a.until("beta is away", |status| !all_online(2)(status))
        .await;
    for (agent, room) in [("api", "home"), ("api", "work"), ("web", "work")] {
        let reply = control(&mut human, wanted(to(agent, room), None, false, None)).await;
        assert!(matches!(reply, ControlReply::Waits { .. }), "{reply:?}");
    }
    assert_eq!(a.status().await.waiting.len(), 2);
    // To find them needs the machine.
    let find = Request::Arrange(ArrangeAsk::FindClaudes);
    let refused = code(&mut human, wanted(find, None, false, None)).await;
    assert_eq!(refused, "control.away");
    b.resume().await;
    a.until("they moved", |status| status.waiting.is_empty())
        .await;
    let mut names = agents_of(&b.status().await, "work");
    names.sort();
    assert_eq!(names, ["api", "web"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn another_machine_takes_an_invitation_of_somebody_else() {
    let (_a, b, mut human) = open().await;
    // Bo has a room, and invites Ann.
    let c = Machine::start(&b.addresses).await;
    c.ask(Request::CreateRoom {
        room: "office".parse().unwrap(),
        machine: "gamma".parse().unwrap(),
        password: password(),
        another: false,
        pin: FirstPin::None,
    })
    .await
    .unwrap();
    let wish = invite(Some("ann"), Some("bo"), Some(PASSWORD));
    let invitation = humans::code(&c, wish).await;
    let accept = |code: Secret, own| {
        let accept = Request::AcceptInvitation {
            code,
            machine: beta(),
            another: true,
            own,
        };
        wanted(accept, None, false, None)
    };
    let nonsense = code(&mut human, accept(secret("nonsense"), false)).await;
    assert_eq!(nonsense, "invite.invalid");
    done(&mut human, accept(invitation.clone(), false)).await;
    b.until("both rooms", |status| status.rooms.len() == 2)
        .await;
    c.until("beta is there", all_online(2)).await;
    // It works once.
    assert!(!code(&mut human, accept(invitation, false)).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_version_before_comes_back_after_a_warning() {
    let (a, mut b, _) = open().await;
    let (stand_in, asked) = program();
    b.stop().await;
    b.program = Some(stand_in);
    b.resume().await;
    a.until("beta is back", all_online(2)).await;
    let mut human = a.unlocked(PIN).await;
    let back = |sure| wanted(Request::Local(LocalAsk::Rollback), None, sure, None);
    let ControlReply::Warns { lines } = control(&mut human, back(false)).await else {
        panic!("it went back at once");
    };
    assert!(
        lines[1].contains("murmur update --machine beta"),
        "{lines:?}"
    );
    assert!(!asked.lock().unwrap().contains(&LocalAsk::Rollback));
    done(&mut human, back(true)).await;
    assert!(asked.lock().unwrap().contains(&LocalAsk::Rollback));
}

/// Off, the machine is away after its next start, so the Human hears that first.
#[tokio::test(flavor = "multi_thread")]
async fn it_starts_at_login_or_not_as_another_machine_says() {
    let (a, mut b, _) = open().await;
    let (stand_in, asked) = program();
    b.stop().await;
    b.program = Some(stand_in);
    b.resume().await;
    a.until("beta is back", all_online(2)).await;
    let mut human = a.unlocked(PIN).await;
    let at_login = |enabled| LocalAsk::AtLogin { enabled };
    let ask = |enabled, sure| wanted(Request::Local(at_login(enabled)), None, sure, None);
    done(&mut human, ask(true, false)).await;
    let ControlReply::Warns { lines } = control(&mut human, ask(false, false)).await else {
        panic!("it is off at once");
    };
    assert!(lines[0].contains("does not stop it"), "{lines:?}");
    assert!(!asked.lock().unwrap().contains(&at_login(false)));
    done(&mut human, ask(false, true)).await;
    assert!(asked.lock().unwrap().contains(&at_login(false)));
}
