//! Rooms of another machine, and its default password and PIN, set from afar.

use murmur_proto::*;

use super::{
    changes::PIN,
    control::{allow, beta, code, control, done, look, on_beta, open, secret, wanted},
};
use crate::common::*;

fn new_default(password: bool, text: &str) -> Request {
    let new = Some(secret(text));
    Request::Defaults(match password {
        true => DefaultsAsk::Password { new, current: None },
        false => DefaultsAsk::Pin { new, current: None },
    })
}

fn create(room: &str, password: Option<&str>, pin: FirstPin) -> Request {
    Request::CreateRoom {
        room: room.parse().unwrap(),
        machine: beta(),
        password: password.map(secret),
        another: true,
        pin,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn defaults_and_rooms_are_made_from_afar() {
    let (_a, b, mut human) = open().await;
    let refused = code(&mut human, on_beta(new_default(true, "short"))).await;
    assert_eq!(refused, "pair.password_too_short");
    done(&mut human, on_beta(new_default(true, "a default password"))).await;
    done(&mut human, on_beta(new_default(false, "4455"))).await;
    let now = look(&mut human).await;
    assert!(now.default_password && now.default_pin);
    // Another one needs the password of the room, since the one of now must not travel.
    let other = || new_default(false, "5566");
    let refused = code(&mut human, on_beta(other())).await;
    assert_eq!(refused, "control.password_needed");
    let wrong = wanted(other(), None, false, Some("some other words"));
    assert_eq!(code(&mut human, wrong).await, "proof.wrong_password");
    let right = wanted(other(), None, false, Some(PASSWORD));
    done(&mut human, right).await;

    done(&mut human, on_beta(create("work", None, FirstPin::Default))).await;
    let typed = create(
        "play",
        Some("the play password"),
        FirstPin::New(secret("7788")),
    );
    done(&mut human, on_beta(typed)).await;
    let rooms = look(&mut human).await.rooms;
    let names: Vec<_> = rooms.iter().map(|room| room.name.as_str()).collect();
    assert_eq!(names, ["home", "work", "play"]);
    assert!(rooms[0].is_shared && !rooms[1].is_shared);
    for (room, pin) in [("work", "5566"), ("play", "7788")] {
        let mut there = b.client().await;
        let select = Request::Select { room: room.into() };
        there.request(&select).await.unwrap();
        let unlock = Request::Unlock { pin: secret(pin) };
        there.request(&unlock).await.unwrap();
    }
    // Their PIN is another one, and nobody showed it.
    let rename = || {
        let name = "office".parse().unwrap();
        Request::Arrange(ArrangeAsk::RenameRoom { name })
    };
    let there = wanted(rename(), Some("work"), false, None);
    assert_eq!(code(&mut human, there).await, "control.other_room");
    // Until the Human says yes in that room, there.
    for (room, pin) in [("work", "5566"), ("play", "7788"), ("home", PIN)] {
        let mut there = b.client().await;
        let select = Request::Select { room: room.into() };
        there.request(&select).await.unwrap();
        let unlock = Request::Unlock { pin: secret(pin) };
        there.request(&unlock).await.unwrap();
        // The others still miss, or it is said again.
        let _ = there.request(&allow(None, None)).await;
    }
    done(&mut human, wanted(rename(), Some("work"), false, None)).await;
    let leave = |sure| wanted(Request::Leave, Some("play"), sure, None);
    let warned = control(&mut human, leave(false)).await;
    let ControlReply::Warns { lines } = warned else {
        panic!("it left at once");
    };
    assert!(lines[1].contains("lost"), "{lines:?}");
    done(&mut human, leave(true)).await;
    b.until("one room less", |status| status.rooms.len() == 2)
        .await;
    let rooms = look(&mut human).await.rooms;
    let names: Vec<_> = rooms.iter().map(|room| room.name.as_str()).collect();
    assert_eq!(names, ["home", "office"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_is_brought_into_another_room_and_leaves_the_shared_one() {
    let (a, b, mut human) = open().await;
    let there = "the work password";
    a.ask(Request::CreateRoom {
        room: "work".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Some(secret(there)),
        another: true,
        pin: FirstPin::None,
    })
    .await
    .unwrap();
    let bring = |password: &str| {
        Request::Control(ControlAsk::Bring {
            machine: beta(),
            into: "work".into(),
            name: Some("bee".parse().unwrap()),
            password: secret(password),
        })
    };
    let refused = code(&mut human, bring("a wrong password")).await;
    assert_eq!(refused, "pair.rejected");
    done(&mut human, bring(there)).await;
    let is_in = |status: &Status| status.rooms.iter().any(|room| room.name.as_str() == "work");
    b.until("beta is in it", is_in).await;
    // The password counts there now, as if it had been typed there.
    let mut at_beta = b.client().await;
    let select = Request::Select {
        room: "work".into(),
    };
    at_beta.request(&select).await.unwrap();
    let first = Request::SetPin {
        current: None,
        new: Some(secret("3344")),
        password: Some(secret(there)),
    };
    at_beta.request(&first).await.unwrap();

    // Beta leaves the room that shows the way to it. The answer still arrives.
    let warned = control(&mut human, on_beta(Request::Leave)).await;
    assert!(matches!(warned, ControlReply::Warns { lines } if lines.len() == 2));
    assert_eq!(b.status().await.rooms.len(), 2);
    done(&mut human, wanted(Request::Leave, None, true, None)).await;
    b.until("beta left", |status| {
        status.rooms.len() == 1 && status.rooms[0].name.as_str() == "work"
    })
    .await;
}
