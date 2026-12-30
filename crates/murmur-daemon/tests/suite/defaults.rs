//! The password and the PIN that new rooms on a machine can take.

use murmur_proto::{DefaultsAsk, FirstPin, Reply, Request, Secret};

use crate::common::{Addresses, Machine};

const PASSWORD: &str = "staple battery horse";
const PIN: &str = "4711";

fn secret(text: &str) -> Option<Secret> {
    Some(Secret(text.into()))
}

fn create(room: &str, password: Option<&str>, pin: FirstPin) -> Request {
    Request::CreateRoom {
        room: room.parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: password.and_then(secret),
        another: true,
        pin,
    }
}

fn password(new: Option<&str>, current: Option<&str>) -> Request {
    let (new, current) = (new.and_then(secret), current.and_then(secret));
    Request::Defaults(DefaultsAsk::Password { new, current })
}

fn pin(new: Option<&str>, current: Option<&str>) -> Request {
    let (new, current) = (new.and_then(secret), current.and_then(secret));
    Request::Defaults(DefaultsAsk::Pin { new, current })
}

async fn are_set(machine: &Machine) -> (bool, bool) {
    match machine.ask(Request::Defaults(DefaultsAsk::Show)).await {
        Ok(Reply::Defaults { password, pin }) => (password, pin),
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_room_takes_the_default_password_and_pin() {
    let addresses = Addresses::default();
    let (a, b) = (
        Machine::start(&addresses).await,
        Machine::start(&addresses).await,
    );
    assert_eq!(are_set(&a).await, (false, false));
    let nothing = create("home", None, FirstPin::None);
    assert_eq!(a.code(nothing).await, "defaults.not_set");
    let nothing = create("home", Some(PASSWORD), FirstPin::Default);
    assert_eq!(a.code(nothing).await, "defaults.not_set");
    // Nothing is left of an attempt.
    assert_eq!(a.status().await.room, None);
    a.ask(password(Some(PASSWORD), None)).await.unwrap();
    a.ask(pin(Some(PIN), None)).await.unwrap();
    assert_eq!(are_set(&a).await, (true, true));

    a.ask(create("home", None, FirstPin::Default))
        .await
        .unwrap();
    assert!(a.status().await.pin_set);
    // Another machine joins with what was typed once.
    let Reply::Rooms { rooms, .. } = b.ask(Request::FindRooms).await.unwrap() else {
        panic!("no rooms");
    };
    let join = |password: &str| Request::Join {
        through: rooms[0].address,
        machine: "beta".parse().unwrap(),
        password: Secret(password.into()),
        room: None,
        another: false,
    };
    assert_eq!(b.code(join("another long password")).await, "pair.rejected");
    b.ask(join(PASSWORD)).await.unwrap();
    b.until("the PIN", |status| status.pin_set).await;
    let mut human = b.unlocked(PIN).await;
    let rename = Request::RenameMachine {
        machine: "beta".parse().unwrap(),
        name: "gamma".parse().unwrap(),
    };
    assert_eq!(b.code(rename.clone()).await, "control.locked");
    human.request(&rename).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_default_changes_only_for_whoever_knows_it_and_changes_no_room() {
    let mut a = Machine::start(&Addresses::default()).await;
    a.ask(password(Some(PASSWORD), None)).await.unwrap();
    a.ask(pin(Some(PIN), None)).await.unwrap();
    a.ask(create("home", None, FirstPin::Default))
        .await
        .unwrap();
    for (request, code) in [
        (
            password(Some("another long password"), None),
            "defaults.old_needed",
        ),
        (password(None, None), "defaults.old_needed"),
        (
            password(None, Some("a wrong long password")),
            "pair.rejected",
        ),
        (pin(Some("0000"), None), "defaults.old_needed"),
        (pin(None, Some("0000")), "pin.wrong"),
    ] {
        assert_eq!(a.code(request).await, code);
    }
    assert_eq!(are_set(&a).await, (true, true));
    // They are neither readable in the file nor in the form that was typed.
    let kept = std::fs::read_to_string(a.folder.path().join("data/defaults.json")).unwrap();
    assert!(!kept.contains(PASSWORD) && !kept.contains(PIN), "{kept}");

    a.ask(password(Some("another long password"), Some(PASSWORD)))
        .await
        .unwrap();
    a.ask(pin(None, Some(PIN))).await.unwrap();
    a.stop().await;
    a.resume().await;
    assert_eq!(are_set(&a).await, (true, false));
    // The room keeps what it was created with.
    a.unlocked(PIN).await;
    // The first one after that needs the PIN of the room.
    assert_eq!(a.code(pin(Some("0815"), None)).await, "control.locked");
    a.unlocked(PIN)
        .await
        .request(&pin(Some("0815"), None))
        .await
        .unwrap();
    assert_eq!(are_set(&a).await, (true, true));
    // Leaving a room does not take them along.
    a.unlocked(PIN)
        .await
        .request(&Request::Leave)
        .await
        .unwrap();
    a.until_left().await;
    assert_eq!(are_set(&a).await, (true, true));
}

#[tokio::test(flavor = "multi_thread")]
async fn guessing_a_default_is_stopped() {
    let mut a = Machine::start(&Addresses::default()).await;
    a.ask(pin(Some(PIN), None)).await.unwrap();
    let mut last = String::new();
    for guess in 0..30 {
        last = a.code(pin(None, Some(&format!("{guess:04}")))).await;
        if last != "pin.wrong" {
            break;
        }
    }
    assert_eq!(last, "pair.throttled");
    // Not even the right one helps then, nor a new start.
    a.stop().await;
    a.resume().await;
    assert_eq!(a.code(pin(None, Some(PIN))).await, "pair.throttled");
    assert_eq!(are_set(&a).await, (false, true));
}
