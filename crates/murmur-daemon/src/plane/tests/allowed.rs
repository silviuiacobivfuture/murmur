//! Which Plane gets a key, and what of it is used: only what the Human allowed, on
//! whichever machine asks. The room has a PIN, and everything goes through its log.

use std::sync::{Arc, Mutex};

use murmur_core::VersionVector;
use murmur_proto::{
    Change, ChangeAsk, ChangeInfo, Event, Facts, Failure, NamedChange, Packed, PeerMessage,
    PlaneAsk, Reply, Request, Sender, SharedSecret, Status,
};
use tokio::time::timeout;

use super::{
    common::{
        Machine, PATIENCE, all_online,
        liar::Liar,
        raw::{Raw, hello, now, say},
    },
    daemons::{ask, asks, connect, has_problem, pair, plane_of},
    engine::{enable, on},
    grants::key_for,
    log::Log,
    *,
};

pub(super) const PIN: &str = "4711";
/// Several looks at Plane, see `daemons::fast`.
const LOOKS: Duration = Duration::from_millis(1500);

pub(super) async fn with_pin() -> (Machine, Machine, Arc<Mutex<Log>>) {
    let (a, b, log) = pair().await;
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    (a, b, log)
}

/// What the Human does, with the PIN.
pub(super) async fn human(machine: &Machine, request: Request) -> Result<Reply, Failure> {
    let mut client = machine.unlocked(PIN).await;
    let reply = client.request(&request).await;
    reply.map_err(|error| error.failure())
}

pub(super) async fn typed(machine: &Machine, fake: &Fake) {
    human(machine, Request::Plane(connect(fake))).await.unwrap();
}

/// What an agent asks for. It waits.
async fn wish(machine: &Machine, change: NamedChange) -> ChangeInfo {
    let request = Request::Change(ChangeAsk::Ask {
        from: Sender::Agent("api".parse().unwrap()),
        change,
        why: "It is better there".into(),
    });
    match machine.ask(request).await.unwrap() {
        Reply::ChangeWaits { change } => change,
        other => panic!("did not wait: {other:?}"),
    }
}

pub(super) fn answer(change: &ChangeInfo) -> Request {
    Request::Change(ChangeAsk::Answer {
        id: change.id,
        allow: true,
        seen: change.outcome.as_ref().unwrap().seen.clone(),
    })
}

fn moved(fake: &Fake) -> NamedChange {
    Change::Plane {
        // As people type it.
        address: format!("{}/", fake.address),
        workspace: format!(" {} ", "team"),
    }
}

/// Whether anybody asked this Plane anything within a while. What was on its way when
/// this was called does not count.
async fn is_asked(fake: &Fake) -> bool {
    tokio::time::sleep(LOOKS / 2).await;
    fake.seen();
    tokio::time::sleep(LOOKS).await;
    !fake.seen().is_empty()
}

fn you(name: &'static str) -> impl Fn(&Status) -> bool {
    move |status| {
        let you = status.plane.as_ref().and_then(|plane| plane.you.as_ref());
        you.is_some_and(|you| you.name == name)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn typing_the_key_with_the_pin_is_the_yes_and_is_written_down() {
    let fake = plane();
    let (a, b, log) = with_pin().await;
    assert_eq!(ask(&a, connect(&fake)).await.unwrap_err(), "control.locked");
    assert!(fake.seen().is_empty(), "nobody showed the PIN");
    assert!(a.status().await.plane.is_none());
    typed(&b, &fake).await;
    // Once more changes nothing, so it is not written twice.
    typed(&b, &fake).await;
    let change = key_for(&b, "alpha").await;
    human(&b, answer(&change)).await.unwrap();
    for machine in [&a, &b] {
        machine.until("alpha asks", asks("alpha")).await;
        machine.until("Ann is known", you("Ann")).await;
        let events = on(&log, machine, |engine| {
            let all = engine.missing_from(&VersionVector::default(), 10_000);
            let all = all.unwrap().into_iter();
            all.map(|entry| murmur_engine::read_event(&entry.body).unwrap())
                .collect::<Vec<_>>()
        })
        .await;
        let mut changes = Vec::new();
        for event in &events {
            if let Event::ChangeAsked { by, change, .. } = event {
                assert_eq!(*by, Author::Human);
                changes.push(change.read().unwrap());
            }
        }
        let address = fake.address.clone();
        let workspace = "team".into();
        let person = Some(person(11, "Ann"));
        assert_eq!(
            changes,
            [Change::Plane { address, workspace }, Change::You { person }]
        );
        let yes = |event: &&Event| matches!(event, Event::ChangeAnswered { allow: true, .. });
        assert_eq!(events.iter().filter(yes).count(), 2);
        assert!(!format!("{events:?}").contains(&fake.key));
    }
}

/// The key stays with the Plane that it was typed for, before the yes, after it, and
/// on the machine that takes over.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_to_another_address_never_sends_the_old_key_there() {
    let (fake, other) = (plane(), plane());
    let (mut a, b, _log) = with_pin().await;
    enable(&a, "api").await;
    human(&a, order(&["beta"])).await.unwrap();
    typed(&a, &fake).await;
    b.until("alpha asks", asks("alpha")).await;
    until_key(&b).await;

    let change = wish(&a, moved(&other)).await;
    let locked = a.ask(answer(&change)).await.unwrap_err().failure().code;
    assert_eq!(locked, "control.locked");
    assert!(is_asked(&fake).await, "nothing is different yet");
    assert_eq!(plane_of(&a.status().await).problem, None);

    human(&b, answer(&change)).await.unwrap();
    for machine in [&a, &b] {
        machine
            .until("the key is for another", has_problem("plane.other"))
            .await;
        assert_eq!(
            projects(machine).await.unwrap_err(),
            "plane.other",
            "the pages cannot look there either"
        );
    }
    assert!(!is_asked(&fake).await, "the Human said that it is another");
    // The main machine goes, and the next one is as careful.
    a.stop().await;
    let is_next = |status: &Status| plane_of(status).asker.as_deref() == Some("beta");
    let status = b.until("beta stands in", is_next).await;
    assert!(has_problem("plane.other")(&status));
    assert!(!is_asked(&fake).await);
    a.resume().await;
    b.until("alpha is back", all_online(2)).await;
    assert!(!is_asked(&fake).await);
    assert!(other.seen().is_empty(), "no key was typed for it");

    // With a key for the new one all is well, and the old one is left alone.
    typed(&b, &other).await;
    let change = key_for(&b, "alpha").await;
    human(&b, answer(&change)).await.unwrap();
    for machine in [&a, &b] {
        let is_well = |status: &Status| asks("alpha")(status) && plane_of(status).problem.is_none();
        let status = machine.until("alpha asks the new one", is_well).await;
        assert_eq!(plane_of(&status).address, other.address);
    }
    // A slow computer may look late, but it must look, and never at the old one.
    let looked = async { while !is_asked(&other).await {} };
    timeout(PATIENCE, looked)
        .await
        .expect("the new one is not asked");
    assert!(!is_asked(&fake).await, "the old one is still asked");
}

/// It got the key, since it stands in.
async fn until_key(machine: &Machine) {
    let search = async {
        while projects(machine).await.is_err() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    timeout(PATIENCE, search).await.expect("no key");
}

async fn projects(machine: &Machine) -> Result<Reply, String> {
    let reply = human(machine, Request::Plane(PlaneAsk::Projects)).await;
    reply.map_err(|failure| failure.code)
}

fn order(names: &[&str]) -> Request {
    let order = names.iter().map(|name| name.parse().unwrap()).collect();
    Request::SetMainOrder { order }
}

/// The Human saw a request, connected another Plane, and says yes only then.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_to_an_older_address_does_not_count() {
    let (fake, other, newest) = (plane(), plane(), plane());
    let (a, b, _log) = with_pin().await;
    enable(&a, "api").await;
    typed(&a, &fake).await;
    let change = wish(&a, moved(&other)).await;
    typed(&a, &newest).await;
    let late = human(&a, answer(&change)).await.unwrap_err();
    assert_eq!(late.code, "change.outdated");
    for machine in [&a, &b] {
        let is_newest = |status: &Status| {
            let plane = status.plane.as_ref();
            asks("alpha")(status) && plane.is_some_and(|plane| plane.address == newest.address)
        };
        machine.until("the newest one is asked", is_newest).await;
    }
    assert!(is_asked(&newest).await);
    assert_eq!(plane_of(&a.status().await).problem, None);
    assert!(other.seen().is_empty() && !is_asked(&fake).await);
}

/// A changed machine of the Human hands out a key for its own Plane, to learn from
/// what the others send there.
#[tokio::test(flavor = "multi_thread")]
async fn a_key_from_a_machine_that_lies_opens_no_other_plane() {
    let (fake, other) = (plane(), plane());
    let (a, mut b, _log) = with_pin().await;
    typed(&a, &fake).await;
    b.until("alpha asks", asks("alpha")).await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    let raw = Raw::instead_of(&b);
    let peer = raw.find(&a).await;
    let (mut send, _receive) = hello(&peer).await;
    let facts = Facts {
        version: env!("CARGO_PKG_VERSION").into(),
        ..Facts::default()
    };
    let facts = serde_json::to_string(&facts).unwrap();
    say(&mut send, &PeerMessage::Facts(facts)).await;
    let lie = SharedSecret {
        changed: now(),
        plane: Some(key(&other)),
        off: false,
        refresh: None,
        granted: Vec::new(),
    };
    let lie = PeerMessage::Secret(Packed::new(&lie).unwrap());
    say(&mut send, &lie).await;
    let status = a
        .until("the key is for another", has_problem("plane.other"))
        .await;
    assert_eq!(plane_of(&status).address, other.address);
    assert!(!is_asked(&other).await && other.seen().is_empty());
    // What it did ends with the next key that the Human types.
    typed(&a, &fake).await;
    a.until("alpha asks again", |s| plane_of(s).problem.is_none())
        .await;
    assert!(is_asked(&fake).await && other.seen().is_empty());
}

/// It can sign a yes, as any program that is murmur on that machine could. Still no
/// key goes to an address that nobody typed it for.
#[tokio::test(flavor = "multi_thread")]
async fn a_forged_yes_sends_no_key() {
    let (fake, other) = (plane(), plane());
    let (a, mut b, _log) = with_pin().await;
    enable(&a, "api").await;
    typed(&a, &fake).await;
    b.until("alpha asks", asks("alpha")).await;
    let change = wish(&a, moved(&other)).await;
    b.stop().await;
    let mut liar = Liar::instead_of(&b, &a).await;
    let yes = Event::ChangeAnswered {
        request: change.id,
        allow: true,
        members: Vec::new(),
    };
    liar.claim(yes).await;
    a.until("the key is for another", has_problem("plane.other"))
        .await;
    assert!(!is_asked(&fake).await && other.seen().is_empty());
}

/// Who the Human is in Plane, and which projects are asked for.
#[tokio::test(flavor = "multi_thread")]
async fn you_and_the_projects_change_only_with_the_yes() {
    let fake = plane();
    let (mut a, b, log) = with_pin().await;
    enable(&a, "api").await;
    crate::hub::lock(&log).is_real = true;
    let tasks = Change::RoomTasks { on: true };
    let tasks = wish(&a, tasks).await;
    human(&a, answer(&tasks)).await.unwrap();
    human(&a, order(&["beta"])).await.unwrap();
    typed(&a, &fake).await;
    b.until("Ann is known", you("Ann")).await;
    until_key(&b).await;

    let given = given();
    let project = Change::Work {
        agent: "api@alpha".parse().unwrap(),
        project: Some(murmur_proto::ProjectRef {
            id: plane_id(given.id),
            key: given.key,
            review: Some(plane_id(id(24))),
        }),
    };
    let project = wish(&a, project).await;
    let bo = wish(
        &a,
        Change::You {
            person: Some(person(12, "Bo")),
        },
    )
    .await;
    // Typing the key looks at the projects as well, so only what comes later counts.
    let is_read = |fake: &Fake| {
        let path = format!("/projects/{}", id(PROJECT));
        fake.seen().iter().any(|seen| seen.path.contains(&path))
    };
    fake.seen();
    tokio::time::sleep(LOOKS).await;
    assert!(!is_read(&fake), "nobody said yes to that project");
    assert!(you("Ann")(&a.status().await));

    human(&b, answer(&project)).await.unwrap();
    human(&b, answer(&bo)).await.unwrap();
    for machine in [&a, &b] {
        machine.until("Bo is known", you("Bo")).await;
        machine.until("alpha asks", asks("alpha")).await;
    }
    let until_read = async {
        while !is_read(&fake) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    timeout(PATIENCE, until_read).await.unwrap();
    // The one that takes over goes by the same.
    a.stop().await;
    b.until("beta asks", asks("beta")).await;
    fake.seen();
    let until_read = async {
        while !is_read(&fake) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    timeout(PATIENCE, until_read).await.unwrap();
    assert!(you("Bo")(&b.status().await));
}
