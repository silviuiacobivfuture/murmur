//! The password and the PIN that new rooms on a machine can take.

use murmur_proto::{DefaultsAsk, FirstPin, LoginAsk, Reply, Request, Secret};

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
    assert_eq!(a.code(nothing).await, "password.none");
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
    // The room keeps what it was created with. Nobody typed its password so far.
    let first = Request::Login(LoginAsk::In {
        password: Secret(PASSWORD.into()),
        once: false,
    });
    a.ask(first).await.unwrap();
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
    // Not even the right one helps then.
    assert_eq!(a.code(pin(None, Some(PIN))).await, "pair.throttled");
    // Nor does a new start. The first wait is short, and may be over by then. If so,
    // one more guess is checked, and begins a longer wait.
    a.stop().await;
    a.resume().await;
    let first = a.code(pin(None, Some("0000"))).await;
    assert!(["pin.wrong", "pair.throttled"].contains(&first.as_str()));
    assert_eq!(a.code(pin(None, Some(PIN))).await, "pair.throttled");
    assert_eq!(are_set(&a).await, (false, true));
}

/// Any program can create a room, without a PIN or with one of its own.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_default_needs_the_pin_of_a_room_that_was_there_before() {
    let a = Machine::start(&Addresses::default()).await;
    let new = || FirstPin::New(Secret(PIN.into()));
    a.ask(create("home", Some(PASSWORD), new())).await.unwrap();
    assert_eq!(a.code(pin(Some("6666"), None)).await, "control.locked");
    for (room, own) in [
        ("empty", FirstPin::None),
        ("own", FirstPin::New(Secret("9999".into()))),
    ] {
        let mut program = a.client().await;
        let create = create(room, Some(PASSWORD), own);
        program.request(&create).await.unwrap();
        let unlock = Request::Unlock {
            pin: Secret("9999".into()),
        };
        let _ = program.request(&unlock).await;
        for request in [
            pin(Some("6666"), None),
            password(Some("known to a program"), None),
        ] {
            let refused = program.request(&request).await.unwrap_err().failure();
            assert_eq!(refused.code, "defaults.other_room");
            assert!(refused.message.contains("home"), "{}", refused.message);
        }
    }
    assert_eq!(are_set(&a).await, (false, false));
}

/// A program could otherwise create one after the other and guess in each.
#[tokio::test(flavor = "multi_thread")]
async fn new_rooms_give_no_new_attempts_at_the_default_pin() {
    let a = Machine::start(&Addresses::default()).await;
    a.ask(pin(Some(PIN), None)).await.unwrap();
    let home = create("home", Some(PASSWORD), FirstPin::Default);
    a.ask(home).await.unwrap();
    let mut wrong = 0;
    for round in 0..8 {
        let mut program = a.client().await;
        let room = create(&format!("room-{round}"), Some(PASSWORD), FirstPin::Default);
        program.request(&room).await.unwrap();
        for guess in 0..4 {
            let pin = Secret(format!("{:04}", round * 4 + guess));
            let refused = program.request(&Request::Unlock { pin }).await;
            wrong += usize::from(refused.unwrap_err().failure().code == "pin.wrong");
        }
        for request in [
            Request::ResetPin {
                password: Secret(PASSWORD.into()),
                new: None,
            },
            Request::Leave,
        ] {
            program.request(&request).await.unwrap();
        }
    }
    assert!(wrong < 10, "{wrong} guesses");
}
