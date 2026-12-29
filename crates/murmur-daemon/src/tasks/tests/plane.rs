//! With the part that really asks Plane, and a small Plane on this machine. What
//! happens there must reach the lead, whoever is off in between.

use murmur_proto::{PlaneAsk, PlanePerson};
use serde_json::json;

use super::{
    shop::{make_team, room},
    *,
};
use crate::{
    PlaneTiming,
    plane::tests::server::{Fake, PROJECT, id, plane::state},
};

fn fast() -> Timing {
    Timing {
        plane: PlaneTiming {
            poll: Duration::from_millis(100),
            idle: Duration::from_millis(100),
            retry: Duration::from_millis(100),
            longest_retry: Duration::from_millis(400),
            per_minute: 100_000,
            ..PlaneTiming::USUAL
        },
        missing: Duration::from_secs(3),
        ..timing()
    }
}

fn person(number: u32, name: &str) -> PlanePerson {
    PlanePerson {
        id: PlaneId(id(number).to_string()),
        name: name.into(),
    }
}

/// Ann is the Human. The key belongs to the account of murmur.
const ANN: u32 = 11;

/// She writes a task there.
fn add(fake: &Fake, title: &str) -> murmur_plane::Id {
    let mut world = fake.world.lock().unwrap();
    let item = world.add(title);
    world.item(item)["created_by"] = json!(id(ANN));
    item
}

/// The room of `shop` with that Plane.
async fn connected(addresses: &Addresses) -> (Machine, Machine, Fake) {
    let fake = Fake::start();
    fake.world.lock().unwrap().states = vec![
        state(26, "Backlog", "backlog", 1.0),
        state(20, "Todo", "unstarted", 2.0),
        state(23, "Doing", "started", 3.0),
        state(21, "Done", "completed", 5.0),
        state(25, "Cancelled", "cancelled", 6.0),
    ];
    let (a, b) = room(addresses, fast()).await;
    make_team(&a, &b, PlaneId(id(PROJECT).to_string())).await;
    let connect = PlaneAsk::Connect {
        address: fake.address.clone(),
        workspace: "team".into(),
        key: Secret(fake.key.clone()),
        you: Some(person(ANN, "Ann")),
        own_account: true,
    };
    a.ask(Request::Plane(connect)).await.unwrap();
    for machine in [&a, &b] {
        machine.until("Plane answers", asks("alpha")).await;
    }
    (a, b, fake)
}

fn asks(name: &'static str) -> impl Fn(&Status) -> bool {
    move |status| {
        let plane = status.plane.as_ref();
        plane.is_some_and(|plane| plane.asker.as_deref() == Some(name) && plane.at.is_some())
    }
}

fn knows(title: &'static str) -> impl Fn(&Status) -> bool {
    move |status| status.tasks.iter().any(|task| task.title == title)
}

async fn set_main(machine: &Machine, names: &[&str]) {
    let order = names.iter().map(|name| name.parse().unwrap()).collect();
    machine.ask(Request::SetMainOrder { order }).await.unwrap();
}

/// How often a text has another in it.
fn count(text: &str, part: &str) -> usize {
    text.matches(part).count()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_task_is_told_once_although_the_daemon_ended_before() {
    let addresses = Addresses::default();
    let (mut a, _b, fake) = connected(&addresses).await;
    add(&fake, "One can log in");
    a.until("it is known", knows("One can log in")).await;
    // Nobody asked for it yet.
    a.stop().await;
    let a = a.resume(&addresses, fast()).await;
    a.enable("s-one", "one").await;
    let told = a.woken("s-one").await;
    assert_eq!(count(&told, "One can log in"), 1, "{told}");
    // The next one is told without the first.
    add(&fake, "One can log out");
    let told = a.woken("s-one").await;
    assert!(told.contains("One can log out"), "{told}");
    assert!(!told.contains("One can log in"), "{told}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_task_is_told_once_although_the_main_machine_changed() {
    let addresses = Addresses::default();
    let (mut a, b, fake) = connected(&addresses).await;
    add(&fake, "One can log in");
    a.until("it is known", knows("One can log in")).await;
    // Beta gets the key, and goes on while alpha is off.
    set_main(&a, &["beta"]).await;
    b.until("both have the key", |status| {
        let plane = status.plane.as_ref();
        plane.is_some_and(|plane| plane.keepers.len() == 2)
    })
    .await;
    a.stop().await;
    b.until("beta asks", asks("beta")).await;
    let a = a.resume(&addresses, fast()).await;
    a.enable("s-one", "one").await;
    let told = a.woken("s-one").await;
    assert_eq!(count(&told, "One can log in"), 1, "{told}");
    add(&fake, "One can log out");
    let told = a.woken("s-one").await;
    assert!(told.contains("One can log out"), "{told}");
    assert!(!told.contains("One can log in"), "{told}");
}

/// The machine of the lead does not ask Plane, so it only hears of the label.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_hears_whom_somebody_chose_in_plane() {
    let addresses = Addresses::default();
    let (mut a, b, fake) = connected(&addresses).await;
    let item = add(&fake, "One can log in");
    let key = {
        let status = a.until("it is known", knows("One can log in")).await;
        status.tasks[0].key.clone()
    };
    assert!(a.woken("s-one").await.contains(&key));
    // Any task that was given has made the label of its agent.
    let other = made(&a, "One can log out").await;
    a.act(agent("one"), give(&other)).await.unwrap();
    let label = async {
        loop {
            let labels = fake.world.lock().unwrap().labels.clone();
            if let Some(label) = labels.iter().find(|label| label["name"] == "murmur/api") {
                return label["id"].clone();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let label = timeout(PATIENCE, label).await.unwrap();
    fake.world
        .lock()
        .unwrap()
        .edit(item, "labels", json!([label]));
    let is_noted = |machine: &Machine| {
        let chosen = |active: &mut crate::hub::Active| {
            Ok::<_, DaemonError>(super::super::chosen::load(&active.engine))
        };
        !machine.hub.with(chosen).unwrap().is_empty()
    };
    let noted = async {
        while !is_noted(&a) || !is_noted(&b) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, noted).await.expect("nobody noted it");
    // It is not lost with the daemon.
    a.stop().await;
    let a = a.resume(&addresses, fast()).await;
    a.enable("s-one", "one").await;
    let told = a.woken("s-one").await;
    assert!(told.contains("somebody chose api for it"), "{told}");
    assert_eq!(count(&told, "somebody chose"), 1, "{told}");
    // Only the lead gives it to somebody. Then the wish is over.
    a.act(agent("one"), give(&key)).await.unwrap();
    let is_over = async {
        while is_noted(&a) || is_noted(&b) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, is_over).await.expect("it is still noted");
}
