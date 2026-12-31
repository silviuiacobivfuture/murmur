//! Several rooms on one page, and what concerns other Humans.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{
    Setup,
    http::{Answer, read_until},
    inbox,
    nets::PASSWORD,
    people::{self, HOME, OFFICE, invitation},
    setup,
};
use murmur_proto::{Activity, Request, Secret};
use serde_json::{Value, json};

async fn shared() -> (Setup, String) {
    let setup = setup(0).await;
    people::share(&mut setup.daemon.world.lock().unwrap());
    let cookie = setup.pair().await;
    (setup, cookie)
}

fn parsed(answer: &Answer) -> Value {
    serde_json::from_slice(&answer.body).unwrap()
}

impl Setup {
    async fn status_of(&self, cookie: &str, room: &str) -> Value {
        parsed(&self.get(&format!("/api/{room}/status"), cookie).await)
    }

    async fn ask(&self, cookie: &str, path: &str, body: Value) -> (u16, String) {
        let path = format!("/api/{path}");
        let answer = self.post(&path, cookie, &body.to_string()).await;
        (answer.status, answer.text())
    }

    fn pins(&self, home: Option<&str>, office: Option<&str>) {
        let mut world = self.daemon.world.lock().unwrap();
        world.pin = home.map(str::to_owned);
        world.status.pin_set = home.is_some();
        let office_world = &mut world.elsewhere[0].1;
        office_world.pin = office.map(str::to_owned);
        office_world.status.pin_set = office.is_some();
    }

    fn asked_in_office(&self) -> Vec<Request> {
        self.daemon.world.lock().unwrap().elsewhere[0]
            .1
            .asked
            .clone()
    }
}

#[tokio::test]
async fn each_address_belongs_to_one_room() {
    let (setup, cookie) = shared().await;
    let usual = parsed(&setup.get("/api/status", &cookie).await);
    assert_eq!(usual["status"]["session"], "home");
    assert_eq!(
        setup.status_of(&cookie, HOME).await["status"]["session"],
        "home"
    );
    let office = setup.status_of(&cookie, OFFICE).await;
    assert_eq!(office["status"]["session"], "office");
    assert_eq!(office["status"]["machines"][1]["is_foreign"], true);

    let text = json!({"to": "docs@laptop", "text": "hi", "reply_to": null});
    let sent = setup.ask(&cookie, &format!("{OFFICE}/send"), text).await;
    assert_eq!(sent.0, 200, "{}", sent.1);
    assert_eq!(setup.daemon.asked(), []);
    assert_eq!(setup.asked_in_office().len(), 1);

    let nowhere = "0123456789abcdef0123456789abcdef";
    for path in ["status", "events", "history"] {
        let path = format!("/api/{nowhere}/{path}");
        let gone = setup.get(&path, &cookie).await;
        assert_eq!(gone.status, 409, "{path}");
        assert_eq!(parsed(&gone)["code"], "room.unknown");
    }
    // Only a whole ID is one, and nothing else is offered below it.
    for path in ["office/status", "ffeeddcc/status"] {
        let answer = setup.get(&format!("/api/{path}"), &cookie).await;
        assert_eq!(answer.status, 404, "{path}");
    }
    let twice = setup
        .get(&format!("/api/{OFFICE}/{HOME}/status"), &cookie)
        .await;
    assert_eq!(twice.status, 404);
    let path = format!("/api/{OFFICE}/status");
    assert_eq!(setup.get(&path, "").await.status, 401);
}

#[tokio::test]
async fn live_updates_follow_the_chosen_room() {
    let (setup, cookie) = shared().await;
    let mut home = setup.stream_of(HOME, &cookie).await;
    let mut office = setup.stream_of(OFFICE, &cookie).await;
    // One subscription for each room, however many pages there are.
    let _second = setup.stream_of(OFFICE, &cookie).await;
    let subscribed = async {
        while setup.daemon.activity.receiver_count() < 2 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    };
    let limit = std::time::Duration::from_secs(5);
    tokio::time::timeout(limit, subscribed).await.unwrap();
    let tell = |room: Option<&str>, code: &str| {
        let failure = murmur_proto::Failure {
            code: code.into(),
            message: "m".into(),
            why: "w".into(),
            fix: "f".into(),
        };
        let update = (room.map(str::to_owned), Activity::Problem(failure));
        setup.daemon.activity.send(update).unwrap();
    };
    tell(Some(OFFICE), "in.office");
    tell(None, "in.home");
    let seen = read_until(&mut home, "in.home").await;
    assert!(!seen.contains("in.office"), "{seen}");
    let seen = read_until(&mut office, "in.office").await;
    assert!(!seen.contains("in.home"), "{seen}");
    assert_eq!(setup.daemon.activity.receiver_count(), 2);
    // Remembered problems are kept apart as well.
    let status = setup.status_of(&cookie, OFFICE).await;
    let problems = status["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0]["code"], "in.office");
}

#[tokio::test]
async fn a_page_hears_that_its_room_is_gone() {
    let (mut setup, cookie) = shared().await;
    let mut office = setup.stream_of(OFFICE, &cookie).await;
    setup.daemon.world.lock().unwrap().elsewhere.clear();
    setup.daemon.pause().await;
    setup.daemon.resume().await;
    let seen = read_until(&mut office, "room.unknown").await;
    assert!(seen.contains("daemon_lost"), "{seen}");
}

#[tokio::test]
async fn each_room_asks_for_its_own_pin() {
    let (setup, cookie) = shared().await;
    setup.pins(Some("1111"), Some("2222"));
    let policy = json!({"scope": {"machine": "station"}, "policy": "auto"});
    let ask = |room: &str, path: &str, body: Value| {
        let path = format!("{room}/{path}");
        let (setup, cookie) = (&setup, cookie.as_str());
        async move { setup.ask(cookie, &path, body).await }
    };
    // Pairing the phone needed the PIN of the first room, and only that.
    assert_eq!(ask(HOME, "policy", policy.clone()).await.0, 204);
    let (status, text) = ask(OFFICE, "policy", policy.clone()).await;
    assert!(status == 409 && text.contains("control.locked"), "{text}");

    let unlock = |pin: &str| json!({"pin": pin});
    let wrong = ask(OFFICE, "unlock", unlock("1111")).await;
    assert!(wrong.1.contains("control.wrong_pin"));
    assert_eq!(ask(OFFICE, "unlock", unlock("2222")).await.0, 204);
    assert_eq!(setup.status_of(&cookie, OFFICE).await["unlocked"], true);
    assert_eq!(setup.status_of(&cookie, HOME).await["unlocked"], false);
    assert_eq!(ask(OFFICE, "policy", policy.clone()).await.0, 204);
    let revoke = json!({"phone": "old"});
    assert_eq!(ask(HOME, "revoke", revoke).await.0, 409);
    // Another phone has not given it.
    let other = setup.pair().await;
    let path = format!("{OFFICE}/policy");
    assert_eq!(setup.ask(&other, &path, policy.clone()).await.0, 409);
    assert_eq!(ask(OFFICE, "lock", json!({})).await.0, 204);
    assert_eq!(ask(OFFICE, "policy", policy).await.0, 409);
}

#[tokio::test]
async fn humans_are_invited_and_named_with_the_pin_and_removed_with_the_password() {
    let (setup, cookie) = shared().await;
    setup.pins(Some("1111"), None);
    let invite = |password: &str| json!({"human": "erin", "owner": null, "password": password});
    let steps = [
        ("invite", invite(PASSWORD)),
        ("uninvite", json!({"human": "carol"})),
        ("name", json!({"name": "daniel"})),
    ];
    for (path, body) in &steps {
        let (status, text) = setup.ask(&cookie, path, body.clone()).await;
        assert!(
            status == 409 && text.contains("control.locked"),
            "{path}: {text}"
        );
    }
    let unlock = json!({"pin": "1111"});
    assert_eq!(setup.ask(&cookie, "unlock", unlock).await.0, 204);
    let (_, text) = setup.ask(&cookie, "invite", invite("a guess")).await;
    assert!(text.contains("pair.rejected") && !text.contains("a guess"));
    let (status, text) = setup.ask(&cookie, "invite", invite(PASSWORD)).await;
    assert_eq!(status, 200, "{text}");
    let made: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(made["code"], json!(invitation().code().0));
    assert!(made["expires"].is_u64());
    for (path, body) in steps.into_iter().skip(1) {
        let (status, text) = setup.ask(&cookie, path, body).await;
        assert_eq!(status, 204, "{path}: {text}");
    }
    let bob = json!({"human": "bob", "password": PASSWORD});
    let (status, text) = setup.ask(&cookie, "exclude", bob).await;
    assert_eq!(status, 204, "{text}");
    let status = parsed(&setup.get("/api/status", &cookie).await);
    assert_eq!(status["status"]["humans"].as_array().unwrap().len(), 1);
    assert_eq!(status["status"]["humans"][0]["name"], "daniel");
    // Nothing more than each request needs is accepted.
    let more = json!({"human": "bob", "pin": "x"});
    assert_eq!(setup.ask(&cookie, "exclude", more).await.0, 400);
}

#[tokio::test]
async fn accepting_an_invitation_shows_the_new_room() {
    let (setup, cookie) = shared().await;
    let code = invitation().code();
    let body = json!({"code": code.0, "machine": "station"});
    let (status, text) = setup.ask(&cookie, "accept", body.clone()).await;
    assert_eq!(status, 200, "{text}");
    let entered: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(entered["session"], OFFICE);
    let expected = Request::AcceptInvitation {
        code: Secret(code.0),
        machine: "station".parse().unwrap(),
        another: true,
        own: false,
    };
    assert_eq!(setup.daemon.asked(), [expected]);

    // The daemon does not ask for a PIN here, so the page has to.
    setup.pins(Some("1111"), None);
    let (status, text) = setup.ask(&cookie, "accept", body.clone()).await;
    assert!(status == 409 && text.contains("control.locked"), "{text}");
    let in_office = format!("{OFFICE}/accept");
    let (status, text) = setup.ask(&cookie, &in_office, body.clone()).await;
    assert!(status == 409 && text.contains("web.elsewhere"), "{text}");
    assert!(text.contains("home"));
    // Neither is choosing a PIN there first, or knowing that one.
    let first = json!({"current": null, "new": "9999"});
    let (status, text) = setup.ask(&cookie, &format!("{OFFICE}/pin"), first).await;
    assert!(status == 409 && text.contains("web.first_pin"), "{text}");
    setup.pins(Some("1111"), Some("2222"));
    let unlock = |pin: &str| json!({"pin": pin});
    let there = format!("{OFFICE}/unlock");
    assert_eq!(setup.ask(&cookie, &there, unlock("2222")).await.0, 204);
    let (status, text) = setup.ask(&cookie, &in_office, body.clone()).await;
    assert!(status == 409 && text.contains("web.elsewhere"), "{text}");
    let home = format!("{HOME}/unlock");
    assert_eq!(setup.ask(&cookie, &home, unlock("1111")).await.0, 204);
    assert_eq!(setup.ask(&cookie, &in_office, body.clone()).await.0, 200);
    assert_eq!(
        setup.ask(&cookie, &format!("{HOME}/accept"), body).await.0,
        200
    );
}

#[tokio::test]
async fn home_lists_all_rooms_and_answers_go_where_they_belong() {
    let (setup, cookie) = shared().await;
    setup.pins(None, Some("2222"));
    {
        let mut world = setup.daemon.world.lock().unwrap();
        assert!(inbox::play("answers", &mut world));
    }
    // It is the same list, whichever room is asked for.
    let list = parsed(&setup.get("/api/inbox", &cookie).await);
    let same = parsed(&setup.get(&format!("/api/{OFFICE}/inbox"), &cookie).await);
    assert_eq!(list, same);
    let of = |list: &Value, room: &str, kind: &str| -> Vec<Value> {
        let items = list["items"].as_array().unwrap().iter();
        let found = items.filter(|one| one["session"] == room && one["what"]["kind"] == kind);
        found.map(|one| one["what"]["item"]["id"].clone()).collect()
    };
    assert_eq!(of(&list, HOME, "approval").len(), 2);
    let waiting = of(&list, OFFICE, "approval");
    assert_eq!(waiting.len(), 1);

    // The page shows home, whose pass is no use in the other room.
    let decide = json!({"message": waiting[0], "allow": false});
    let path = format!("{OFFICE}/decide");
    let (status, text) = setup.ask(&cookie, &path, decide.clone()).await;
    assert!(status == 409 && text.contains("control.locked"), "{text}");
    let unlock = format!("{OFFICE}/unlock");
    let (_, text) = setup.ask(&cookie, &unlock, json!({"pin": "1111"})).await;
    assert!(text.contains("control.wrong_pin"), "{text}");
    assert!(setup.asked_in_office().is_empty());
    let (status, _) = setup.ask(&cookie, &unlock, json!({"pin": "2222"})).await;
    assert_eq!(status, 204);
    assert_eq!(setup.ask(&cookie, &path, decide).await.0, 204);
    assert!(matches!(
        setup.asked_in_office()[..],
        [Request::Decide { allow: false, .. }]
    ));
    assert!(setup.daemon.asked().is_empty());

    // What was read is not new any more.
    let read = json!({"answers": of(&list, HOME, "answer")});
    assert_eq!(
        setup.ask(&cookie, &format!("{HOME}/read"), read).await.0,
        204
    );
    let list = parsed(&setup.get("/api/inbox", &cookie).await);
    assert!(of(&list, HOME, "answer").is_empty());
    assert_eq!(of(&list, OFFICE, "answer").len(), 1);
}
