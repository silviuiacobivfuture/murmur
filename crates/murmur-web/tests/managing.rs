//! Managing rooms from the page, and who must not be able to.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{
    Setup,
    http::Answer,
    people::{self, HOME, OFFICE},
    setup,
};
use murmur_proto::{ArrangeAsk, ChangeAsk, Request, Secret, Sender};
use serde_json::{Value, json};

const HOUSE: &str = "correct horse";

async fn shared() -> (Setup, String) {
    let setup = setup(0).await;
    people::share(&mut setup.daemon.world.lock().unwrap());
    let cookie = setup.pair().await;
    (setup, cookie)
}

fn create() -> Value {
    json!({"name": "garden", "machine": "station", "password": HOUSE})
}

fn join() -> Value {
    json!({
        "through": "100.64.0.7:47800", "room": null, "machine": "station", "password": HOUSE,
    })
}

/// Everything that manages rooms.
fn managing() -> Vec<(&'static str, Value)> {
    vec![
        ("create", create()),
        ("join", join()),
        ("find", json!({})),
        ("leave", json!({"name": null})),
        ("password", json!({"new": HOUSE, "current": null})),
        (
            "accept",
            json!({"code": people::invitation().code().0, "machine": "station"}),
        ),
        (
            "asks/arrange",
            json!({"ask": "rename_room", "name": "garden"}),
        ),
    ]
}

impl Setup {
    async fn ask(&self, cookie: &str, room: &str, path: &str, body: &Value) -> Answer {
        let path = format!("/api/{room}/{path}");
        self.post(&path, cookie, &body.to_string()).await
    }

    fn pins(&self, home: Option<&str>, office: Option<&str>) {
        let mut world = self.daemon.world.lock().unwrap();
        world.pin = home.map(str::to_owned);
        world.status.pin_set = home.is_some();
        let office_world = &mut world.elsewhere[0].1;
        office_world.pin = office.map(str::to_owned);
        office_world.status.pin_set = office.is_some();
    }

    /// In both rooms together.
    fn asked(&self) -> Vec<Request> {
        let world = self.daemon.world.lock().unwrap();
        let there = world.elsewhere[0].1.asked.iter();
        world.asked.iter().chain(there).cloned().collect()
    }
}

#[tokio::test]
async fn a_room_is_created_and_joined_on_the_machine_itself() {
    let (setup, cookie) = shared().await;
    for (path, body) in [("create", create()), ("join", join())] {
        let answer = setup.ask(&cookie, HOME, path, &body).await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert!(!answer.text().contains(HOUSE));
        let entered: Value = serde_json::from_slice(&answer.body).unwrap();
        assert_eq!(entered["session"], OFFICE);
    }
    let password = Secret(HOUSE.into());
    let machine: murmur_core::Label = "station".parse().unwrap();
    let expected = [
        Request::CreateRoom {
            room: "garden".parse().unwrap(),
            machine: machine.clone(),
            password: password.clone(),
            another: true,
        },
        Request::Join {
            through: "100.64.0.7:47800".parse().unwrap(),
            machine,
            password,
            room: None,
            another: true,
        },
    ];
    assert_eq!(setup.asked(), expected);
}

/// The page belongs to one room. Being let into another one, or a missing PIN
/// there, opens nothing.
#[tokio::test]
async fn the_page_of_one_room_does_not_manage_another() {
    let (setup, cookie) = shared().await;
    setup.pins(Some("1111"), None);
    for (path, body) in managing() {
        let answer = setup.ask(&cookie, HOME, path, &body).await;
        assert_eq!(answer.status, 409, "{path}: {}", answer.text());
        assert!(answer.text().contains("control.locked"), "{path}");
        let answer = setup.ask(&cookie, OFFICE, path, &body).await;
        assert_eq!(answer.status, 409, "{path}: {}", answer.text());
        assert!(answer.text().contains("web.elsewhere"), "{path}");
    }
    // Nor does the PIN of the other room.
    setup.pins(Some("1111"), Some("2222"));
    let unlock = json!({"pin": "2222"});
    let unlocked = setup.ask(&cookie, OFFICE, "unlock", &unlock).await;
    assert_eq!(unlocked.status, 204);
    for (path, body) in managing() {
        let answer = setup.ask(&cookie, OFFICE, path, &body).await;
        assert!(answer.text().contains("web.elsewhere"), "{path}");
    }
    assert_eq!(setup.asked(), []);
    // With its own PIN the page may, and the other room still has its say.
    let unlock = json!({"pin": "1111"});
    let unlocked = setup.ask(&cookie, HOME, "unlock", &unlock).await;
    assert_eq!(unlocked.status, 204);
    let answer = setup.ask(&cookie, HOME, "create", &create()).await;
    assert_eq!(answer.status, 200, "{}", answer.text());
    let other = setup.pair().await;
    let answer = setup.ask(&other, HOME, "create", &create()).await;
    assert_eq!(answer.status, 409, "another phone did not give the PIN");
}

/// Linux has all of 127.0.0.0/8, so a test can come from another address.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn without_a_pin_only_the_machine_itself_manages_rooms() {
    let (setup, cookie) = shared().await;
    let from_afar = |room: &'static str, path: &'static str, body: Value| {
        let (host, cookie) = (setup.host.clone(), cookie.clone());
        async move {
            let socket = tokio::net::TcpSocket::new_v4().unwrap();
            socket.bind("127.0.0.2:0".parse().unwrap()).unwrap();
            let stream = socket.connect(host.parse().unwrap()).await.unwrap();
            let body = body.to_string();
            let request = format!(
                "POST /api/{room}/{path} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\
                 Cookie: {cookie}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
            common::http::converse(stream, request.as_bytes()).await
        }
    };
    for (path, body) in managing() {
        for room in [HOME, OFFICE] {
            let answer = from_afar(room, path, body.clone()).await;
            assert_eq!(answer.status, 409, "{path}: {}", answer.text());
            assert!(answer.text().contains("only_here"), "{path}");
            assert!(answer.text().contains("station"), "{path}");
            assert!(!answer.text().contains(HOUSE));
        }
    }
    assert_eq!(setup.asked(), []);
    // The page knows it before anybody tries, also on the machine itself.
    let path = format!("/api/{HOME}/status");
    let near: Value = serde_json::from_slice(&setup.get(&path, &cookie).await.body).unwrap();
    assert_eq!(near["here"], true);
    // What manages nothing is still possible from there.
    let answer = from_afar(HOME, "asks/team", json!({"ask": "templates"})).await;
    assert_eq!(answer.status, 200, "{}", answer.text());
}

#[tokio::test]
async fn the_last_machine_types_the_name_to_leave() {
    let (setup, cookie) = shared().await;
    let leave = |name: Option<&str>| json!({ "name": name });
    // Others keep this room, so nothing has to be typed.
    let answer = setup.ask(&cookie, OFFICE, "leave", &leave(None)).await;
    assert_eq!(answer.status, 204, "{}", answer.text());
    {
        let mut world = setup.daemon.world.lock().unwrap();
        world.status.machines.retain(|machine| machine.is_this);
    }
    for wrong in [None, Some("office"), Some("")] {
        let answer = setup.ask(&cookie, HOME, "leave", &leave(wrong)).await;
        assert_eq!(answer.status, 400, "{wrong:?}");
    }
    let answer = setup
        .ask(&cookie, HOME, "leave", &leave(Some("home")))
        .await;
    assert_eq!(answer.status, 204, "{}", answer.text());
    assert_eq!(setup.asked(), [Request::Leave, Request::Leave]);
}

/// A page that could name an agent would get around who may do what.
#[tokio::test]
async fn the_page_always_speaks_for_the_human() {
    let (setup, cookie) = shared().await;
    let ask = json!({
        "ask": "ask", "from": {"agent": "api-review"},
        "change": {"change": "rename_room", "name": "garden"},
    });
    // It says what now waits, so that the yes can be for exactly that.
    let answer = setup.ask(&cookie, HOME, "asks/change", &ask).await;
    let waits: Value = serde_json::from_slice(&answer.body).unwrap();
    assert_eq!(waits["reply"], "change_waits", "{waits}");
    assert_eq!(waits["change"]["outcome"]["seen"], common::managed::SEEN);
    let rename = json!({"ask": "rename_room", "name": "garden"});
    let answer = setup.ask(&cookie, HOME, "asks/arrange", &rename).await;
    assert_eq!(answer.status, 204, "{}", answer.text());
    let asked = setup.asked();
    let Request::Change(ChangeAsk::Ask { from, .. }) = &asked[0] else {
        panic!("{asked:?}");
    };
    assert_eq!(*from, Sender::User);
    assert!(matches!(
        asked[1],
        Request::Arrange(ArrangeAsk::RenameRoom { .. })
    ));
    for unknown in ["asks/nothing", "asks/", "asks"] {
        let answer = setup.ask(&cookie, HOME, unknown, &json!({})).await;
        assert_eq!(answer.status, 404, "{unknown}");
    }
}
