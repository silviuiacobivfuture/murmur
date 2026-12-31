//! Whole daemons that share one Plane.

use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use murmur_client::Client;
use murmur_proto::{PlaneAsk, PlaneInfo, Reply, Request, Status};
use tokio::time::timeout;

use super::{
    allowed::{answer, human, typed, with_pin},
    common::{Addresses, Machine, PASSWORD, PATIENCE, all_online, pages::quick, raw::Raw},
    grants::key_for,
    log::{self, Log},
    *,
};
use crate::{Timing, hub::lock};

pub(super) fn fast() -> Timing {
    Timing {
        plane: PlaneTiming {
            poll: Duration::from_millis(200),
            idle: Duration::from_millis(200),
            retry: Duration::from_millis(100),
            longest_retry: Duration::from_millis(400),
            silent: Duration::from_secs(1),
            alarm: Duration::from_secs(2),
            ..timing()
        },
        ..quick()
    }
}

/// `alpha`, which is the main machine, and `beta`, with one log of tasks.
pub(super) async fn pair() -> (Machine, Machine, Arc<Mutex<Log>>) {
    let addresses = Addresses::default();
    let a = Machine::start_timed(&addresses, fast()).await;
    let b = Machine::start_timed(&addresses, fast()).await;
    a.create("alpha").await;
    b.join("beta", PASSWORD).await.unwrap();
    for machine in [&a, &b] {
        machine.until("both online", all_online(2)).await;
    }
    let log = log::share(&[Raw::id_of(&a), Raw::id_of(&b)]);
    lock(&log).given.push(given());
    (a, b, log)
}

pub(super) fn connect(fake: &Fake) -> PlaneAsk {
    PlaneAsk::Connect {
        address: fake.address.clone(),
        workspace: "team".into(),
        key: Secret(fake.key.clone()),
        you: Some(person(11, "Ann")),
        own_account: true,
    }
}

pub(super) async fn ask(machine: &Machine, ask: PlaneAsk) -> Result<Reply, String> {
    let reply = machine.ask(Request::Plane(ask)).await;
    reply.map_err(|error| error.failure().code)
}

pub(super) fn plane_of(status: &Status) -> PlaneInfo {
    status.plane.clone().unwrap()
}

/// Which machine asks, and whether Plane answered it.
pub(super) fn asks(name: &'static str) -> impl Fn(&Status) -> bool {
    move |status| {
        let plane = status.plane.as_ref();
        plane.is_some_and(|plane| plane.asker.as_deref() == Some(name) && plane.at.is_some())
    }
}

pub(super) fn has_problem(code: &'static str) -> impl Fn(&Status) -> bool {
    move |status| {
        let problem = status
            .plane
            .as_ref()
            .and_then(|plane| plane.problem.as_ref());
        problem.is_some_and(|problem| problem.code == code)
    }
}

pub(super) async fn has_key(machine: &Machine) -> bool {
    let found = match machine.status().await.pin_set {
        true => {
            let reply = human(machine, Request::Plane(PlaneAsk::Projects)).await;
            reply.map_err(|failure| failure.code)
        }
        false => ask(machine, PlaneAsk::Projects).await,
    };
    match found {
        Ok(Reply::PlaneProjects { .. }) => true,
        Err(code) if code == "plane.no_key" || code == "plane.not_connected" => false,
        other => panic!("{other:?}"),
    }
}

pub(super) async fn until_key(machine: &Machine, wanted: bool) {
    let search = async {
        while has_key(machine).await != wanted {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    timeout(PATIENCE, search)
        .await
        .expect("the key stays where it is");
}

pub(super) async fn set_order(machine: &Machine, names: &[&str]) {
    let order = names.iter().map(|name| name.parse().unwrap()).collect();
    machine.ask(Request::SetMainOrder { order }).await.unwrap();
}

/// Every file that a machine keeps. Windows lets nobody read them while its daemon
/// runs.
pub(super) fn files(folder: &Path, all: &mut Vec<Vec<u8>>) {
    for entry in std::fs::read_dir(folder).unwrap().map_while(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            files(&path, all);
        } else if path.is_file() {
            all.push(std::fs::read(path).unwrap());
        }
    }
}

pub(super) fn has_text(bytes: &[u8], text: &str) -> bool {
    bytes
        .windows(text.len())
        .any(|part| part == text.as_bytes())
}

/// Collects all that a screen is told.
fn listen(mut client: Client) -> Arc<Mutex<Vec<String>>> {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let all = heard.clone();
    tokio::spawn(async move {
        client.request(&Request::Subscribe).await.unwrap();
        while let Ok(reply) = client.next().await {
            let text = format!("{reply:?} {}", serde_json::to_string(&reply).unwrap());
            lock(&all).push(text);
        }
    });
    heard
}

/// The Human types the key on a laptop. It goes to the main machine, and leaves
/// no trace anywhere else.
#[tokio::test(flavor = "multi_thread")]
async fn the_key_is_only_where_it_should_be() {
    let fake = plane();
    fake.world.lock().unwrap().add("One can log in");
    let (mut a, mut b, _log) = with_pin().await;
    let heard = [listen(a.client().await), listen(b.client().await)];
    typed(&b, &fake).await;
    let change = key_for(&b, "alpha").await;
    human(&b, answer(&change)).await.unwrap();
    for machine in [&a, &b] {
        let status = machine.until("alpha asks", asks("alpha")).await;
        assert_eq!(plane_of(&status).keepers, ["alpha"]);
        assert_eq!(plane_of(&status).account.name, "ana");
    }
    until_key(&b, false).await;
    assert!(has_key(&a).await);
    // A wrong key ends in an error that everybody sees.
    let old = std::mem::replace(&mut fake.world.lock().unwrap().key, "x".into());
    for machine in [&a, &b] {
        machine
            .until("the key is wrong", has_problem("plane.key"))
            .await;
    }
    fake.world.lock().unwrap().key = old;
    human(&a, Request::Plane(PlaneAsk::Projects)).await.unwrap();

    let mut texts = Vec::new();
    for (machine, heard) in [&a, &b].into_iter().zip(heard) {
        let status = machine.status().await;
        texts.push(format!(
            "{status:?} {}",
            serde_json::to_string(&status).unwrap()
        ));
        let history = Request::History {
            before: None,
            limit: 500,
            with: None,
        };
        texts.push(format!("{:?}", machine.ask(history).await.unwrap()));
        texts.append(&mut lock(&heard));
    }
    for machine in [&mut a, &mut b] {
        machine.stop().await;
        let mut all = Vec::new();
        files(&machine.folder.path().join("data"), &mut all);
        assert!(all.len() > 2);
        assert!(all.iter().all(|file| !has_text(file, &fake.key)));
    }
    assert!(texts.iter().all(|text| !text.contains(&fake.key)));
}

/// The stand-in goes on with what was begun, and the main machine takes it back.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_of_the_main_machine_loses_and_doubles_nothing() {
    let fake = plane();
    let (mut a, b, log) = pair().await;
    set_order(&a, &["beta"]).await;
    ask(&a, connect(&fake)).await.unwrap();
    b.until("alpha asks", asks("alpha")).await;
    until_key(&b, true).await;

    let task = TaskId::New(entry(1));
    // Plane does it, and nobody hears of it. Then the machine is gone.
    for _ in 0..3 {
        fake.fault("POST", server::Fault::LostAfter);
    }
    lock(&log).acts = vec![
        (entry(1), new_task("One can log in")),
        (entry(2), give(&task, "api")),
        (entry(3), begin(&task)),
        (entry(4), finish(&task)),
    ];
    let is_made = async {
        while fake.world.lock().unwrap().items.is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    timeout(PATIENCE, is_made).await.unwrap();
    a.stop().await;
    let carried = |count: usize| {
        let log = log.clone();
        let done = async move {
            while lock(&log).carried.len() < count {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        timeout(PATIENCE, done)
    };
    carried(4).await.expect("nobody goes on");
    b.until("beta asks", asks("beta")).await;
    a.resume().await;
    for machine in [&a, &b] {
        machine.until("alpha asks again", asks("alpha")).await;
    }
    let accept = act(Some(TaskState::Review), TaskAct::Accept { task });
    lock(&log).acts.push((entry(5), accept));
    carried(5).await.expect("the main machine does nothing");
    let refused: Vec<_> = lock(&log).carried.iter().map(|one| one.2.clone()).collect();
    assert!(refused.iter().all(Option::is_none), "{refused:?}");
    let world = fake.world.lock().unwrap();
    assert_eq!((world.items.len(), world.comments.len()), (1, 1));
    assert_eq!(world.items[0]["state"], json!(id(21)));
}

/// Whoever no longer stands in deletes the key, and whoever left had it.
#[tokio::test(flavor = "multi_thread")]
async fn the_order_of_those_that_stand_in_moves_the_key() {
    let fake = plane();
    let (a, b, _log) = pair().await;
    ask(&a, connect(&fake)).await.unwrap();
    b.until("alpha asks", asks("alpha")).await;
    assert!(!has_key(&b).await);
    set_order(&a, &["beta"]).await;
    until_key(&b, true).await;
    let both = |status: &Status| plane_of(status).keepers == ["alpha", "beta"];
    a.until("both have it", both).await;
    set_order(&a, &[]).await;
    until_key(&b, false).await;
    assert!(has_key(&a).await);

    // It is noted that it had the key, whatever it says.
    a.ask(Request::RemoveMachine {
        machine: "beta".parse().unwrap(),
    })
    .await
    .unwrap();
    let status = a
        .until("the key is out", has_problem("plane.key_lost"))
        .await;
    let problem = plane_of(&status).problem.unwrap();
    assert!(problem.message.contains("beta"), "{problem:?}");
    // A new key ends that.
    fake.world.lock().unwrap().key = "another".into();
    let mut again = connect(&fake);
    if let PlaneAsk::Connect { key, .. } = &mut again {
        *key = Secret("another".into());
    }
    ask(&a, again).await.unwrap();
    a.until("all is well", |s| plane_of(s).problem.is_none())
        .await;
}

/// A machine that was off when Plane was disconnected learns of it later.
#[tokio::test(flavor = "multi_thread")]
async fn disconnecting_reaches_every_machine() {
    let fake = plane();
    let (a, mut b, _log) = pair().await;
    set_order(&a, &["beta"]).await;
    ask(&a, connect(&fake)).await.unwrap();
    until_key(&b, true).await;
    b.until("alpha asks", asks("alpha")).await;
    b.stop().await;
    ask(&a, PlaneAsk::Disconnect).await.unwrap();
    assert!(a.status().await.plane.is_none());
    b.resume().await;
    b.until("it is over", |s| s.plane.is_none() && all_online(2)(s))
        .await;
    for machine in [&a, &b] {
        assert_eq!(
            ask(machine, PlaneAsk::Projects).await.unwrap_err(),
            "plane.not_connected"
        );
        assert_eq!(
            ask(machine, PlaneAsk::Disconnect).await.unwrap_err(),
            "plane.not_connected"
        );
    }
    // And nobody asks any more. What was on its way has long arrived by then.
    tokio::time::sleep(Duration::from_secs(1)).await;
    fake.seen();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(fake.seen().is_empty());
}

/// Nobody named the other machine, so nobody can go on.
#[tokio::test(flavor = "multi_thread")]
async fn without_the_key_it_says_so() {
    let fake = plane();
    let (mut a, b, _log) = pair().await;
    ask(&a, connect(&fake)).await.unwrap();
    b.until("alpha asks", asks("alpha")).await;
    a.stop().await;
    let status = b
        .until("nobody has the key", has_problem("plane.no_key"))
        .await;
    assert_eq!(plane_of(&status).asker, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_short_outage_is_nobodys_business_and_a_long_one_is() {
    let fake = plane();
    let (a, b, log) = pair().await;
    ask(&a, connect(&fake)).await.unwrap();
    b.until("alpha asks", asks("alpha")).await;
    let heard = listen(a.client().await);
    fake.set_down(true);
    let task = TaskId::New(entry(1));
    lock(&log).acts = vec![
        (entry(1), new_task("One can log in")),
        (entry(2), begin(&task)),
    ];
    for machine in [&a, &b] {
        let status = machine
            .until("it is said", |s| {
                has_problem("plane.unreachable")(s) || has_problem("plane.timeout")(s)
            })
            .await;
        assert_eq!(plane_of(&status).unsent, 2);
    }
    let is_told = async {
        while !lock(&heard).iter().any(|text| text.contains("Problem")) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, is_told).await.expect("no notification");
    fake.set_down(false);
    for machine in [&a, &b] {
        let is_over = |s: &Status| plane_of(s).unsent == 0 && plane_of(s).problem.is_none();
        machine.until("all is sent", is_over).await;
    }
    let told = lock(&heard);
    let told = told.iter().filter(|text| text.contains("Problem"));
    assert_eq!(told.count(), 1, "once is enough");
}

/// With a wrong key every further attempt is one too many.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_key_is_not_tried_again() {
    let fake = plane();
    let (a, _b, _log) = pair().await;
    ask(&a, connect(&fake)).await.unwrap();
    a.until("alpha asks", asks("alpha")).await;
    fake.world.lock().unwrap().key = "another".into();
    a.until("the key is wrong", has_problem("plane.key")).await;
    // Whatever was under way is over.
    tokio::time::sleep(Duration::from_millis(500)).await;
    fake.seen();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(fake.seen().len(), 0);
    let mut again = connect(&fake);
    if let PlaneAsk::Connect { key, .. } = &mut again {
        *key = Secret("another".into());
    }
    ask(&a, again).await.unwrap();
    a.until("all is well", |s| plane_of(s).problem.is_none())
        .await;
}
