//! With the part that really asks Plane, and a small Plane on this machine. What
//! happens there must reach the lead, whoever is off in between.

use murmur_proto::{PlaneAsk, PlanePerson, TaskPlan};
use serde_json::json;

use super::{
    plan::{key_of, plan, until},
    shop::{give_project, room},
    *,
};
use crate::{
    PlaneTiming,
    plane::tests::server::{Fake, Fault, PROJECT, id, plane::state},
};

pub(super) fn fast() -> Timing {
    Timing {
        plane: PlaneTiming {
            poll: Duration::from_millis(100),
            idle: Duration::from_millis(100),
            retry: Duration::from_millis(100),
            longest_retry: Duration::from_millis(400),
            per_minute: 100_000,
            story: Duration::from_millis(60),
            ..PlaneTiming::USUAL
        },
        missing: Duration::from_secs(3),
        ..timing()
    }
}

pub(super) fn person(number: u32, name: &str) -> PlanePerson {
    PlanePerson {
        id: PlaneId(id(number).to_string()),
        name: name.into(),
    }
}

/// Ann is the Human. The key belongs to the account of murmur.
pub(super) const ANN: u32 = 11;

/// She writes a task there.
pub(super) fn add(fake: &Fake, title: &str) -> murmur_plane::Id {
    let mut world = fake.world.lock().unwrap();
    let item = world.add(title);
    world.item(item)["created_by"] = json!(id(ANN));
    item
}

pub(super) fn plane() -> Fake {
    let fake = Fake::start();
    fake.world.lock().unwrap().states = vec![
        state(26, "Backlog", "backlog", 1.0),
        state(20, "Todo", "unstarted", 2.0),
        state(23, "Doing", "started", 3.0),
        state(21, "Done", "completed", 5.0),
        state(25, "Cancelled", "cancelled", 6.0),
    ];
    fake
}

pub(super) async fn connected(addresses: &Addresses) -> (Machine, Machine, Fake) {
    connected_with(addresses, fast()).await
}

pub(super) async fn connected_with(
    addresses: &Addresses,
    timing: Timing,
) -> (Machine, Machine, Fake) {
    let fake = plane();
    let (a, b) = connect_with(addresses, &fake, timing).await;
    (a, b, fake)
}

pub(super) async fn connect(addresses: &Addresses, fake: &Fake) -> (Machine, Machine) {
    connect_with(addresses, fake, fast()).await
}

pub(super) async fn connect_with(
    addresses: &Addresses,
    fake: &Fake,
    timing: Timing,
) -> (Machine, Machine) {
    connect_as(addresses, fake, timing, person(ANN, "Ann")).await
}

/// The room of `shop` with that Plane, where the Human is this person.
pub(super) async fn connect_as(
    addresses: &Addresses,
    fake: &Fake,
    timing: Timing,
    you: PlanePerson,
) -> (Machine, Machine) {
    let (a, b) = room(addresses, timing).await;
    give_project(&a, &b, PlaneId(id(PROJECT).to_string())).await;
    let connect = PlaneAsk::Connect {
        address: fake.address.clone(),
        workspace: "team".into(),
        key: Secret(fake.key.clone()),
        you: Some(you),
        own_account: true,
        name: None,
        account: None,
        switch: false,
    };
    a.ask(Request::Plane(connect)).await.unwrap();
    for machine in [&a, &b] {
        machine.until("Plane answers", answers).await;
    }
    (a, b)
}

/// Whichever machine has the key first reads for both.
fn answers(status: &Status) -> bool {
    let plane = status.plane.as_ref();
    plane.is_some_and(|plane| plane.asker.is_some() && plane.at.is_some())
}

pub(super) fn asks(name: &'static str) -> impl Fn(&Status) -> bool {
    move |status| {
        let plane = status.plane.as_ref();
        plane.is_some_and(|plane| plane.asker.as_deref() == Some(name) && plane.at.is_some())
    }
}

pub(super) fn knows(title: &'static str) -> impl Fn(&Status) -> bool {
    move |status| status.tasks.iter().any(|task| task.title == title)
}

/// Somebody sets the label of `api`, which has to be there already.
async fn choose_api(fake: &Fake, item: murmur_plane::Id) {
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
    let mut world = fake.world.lock().unwrap();
    world.edit(item, "labels", json!([label]));
}

fn is_noted(machine: &Machine) -> bool {
    let chosen = |active: &mut crate::hub::Active| {
        Ok::<_, DaemonError>(super::super::chosen::load(&active.engine))
    };
    !machine.hub.with(chosen).unwrap().is_empty()
}

/// Plane lists open tasks only, and after a restart nobody remembers what it said before.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_that_is_done_keeps_its_key_after_a_restart() {
    let addresses = Addresses::default();
    let (mut a, mut b, fake) = connected(&addresses).await;
    let title = "Customers can pay by card";
    plan(&a, title, TaskPlan::default()).await.unwrap();
    let key = key_of(&a, &b, title).await;
    a.act(agent("one"), give(&key)).await.unwrap();
    b.woken("s-api").await;
    until(&b, &key, "work", |task| task.state == TaskState::InWork).await;
    b.act(agent("api"), finish(&key)).await.unwrap();
    until(&b, &key, "the reviewer", |task| task.reviewer.is_some()).await;
    b.act(agent("eye"), proof(&key)).await.unwrap();
    let is_done = async {
        let done = json!(id(21));
        while fake.world.lock().unwrap().items[0]["state"] != done {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, is_done).await.unwrap();
    // Plane was asked once more, and has nothing open.
    for machine in [&a, &b] {
        machine.until("the end", |s| s.tasks.is_empty()).await;
        let all_said = |machine: &Machine| {
            let unsent = |active: &mut crate::hub::Active| {
                Ok::<_, DaemonError>(active.engine.unsent().is_empty())
            };
            machine.hub.with(unsent).unwrap()
        };
        let said = async {
            while !all_said(machine) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        timeout(PATIENCE, said).await.unwrap();
    }
    a.stop().await;
    b.stop().await;
    let a = a.resume(&addresses, fast()).await;
    let b = b.resume(&addresses, fast()).await;
    for machine in [&a, &b] {
        machine.until("Plane answers", answers).await;
        let show = Request::Task(TaskAsk::Show { task: key.clone() });
        let Reply::Task(task) = machine.ask(show).await.unwrap() else {
            panic!("no task");
        };
        assert_eq!((&task.info.key, task.info.state), (&key, TaskState::Done));
    }
}

/// How often a text has another in it.
pub(super) fn count(text: &str, part: &str) -> usize {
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
async fn a_new_task_is_told_once_although_another_machine_reads() {
    let addresses = Addresses::default();
    let (mut a, b, fake) = connected(&addresses).await;
    add(&fake, "One can log in");
    a.until("it is known", knows("One can log in")).await;
    // Beta has the key too, and goes on while alpha is off.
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
    choose_api(&fake, item).await;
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

/// murmur takes the label away. From then on nobody but murmur knows of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_label_is_stored_before_it_is_taken_away() {
    let addresses = Addresses::default();
    let (mut a, _b, fake) = connected(&addresses).await;
    let item = add(&fake, "One can log in");
    a.until("it is known", knows("One can log in")).await;
    fake.world.lock().unwrap().labels = vec![json!({
        "id": id(60), "name": "murmur/api", "color": "#000000"
    })];
    fake.seen();
    // Plane does it, and the daemon ends without having heard so.
    fake.fault("PATCH", Fault::LostAfter);
    choose_api(&fake, item).await;
    let taken = async {
        while fake.count("PATCH") == 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    timeout(PATIENCE, taken).await.expect("the label stays");
    assert!(is_noted(&a), "the daemon could end now");
    a.stop().await;
    let a = a.resume(&addresses, fast()).await;
    a.enable("s-one", "one").await;
    let told = a.woken("s-one").await;
    assert_eq!(count(&told, "somebody chose api for it"), 1, "{told}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_with_another_version_hears_nothing_of_tasks() {
    let addresses = Addresses::default();
    let (a, mut b, fake) = connected(&addresses).await;
    let item = add(&fake, "One can log in");
    a.until("it is known", knows("One can log in")).await;
    let other = made(&a, "One can log out").await;
    a.act(agent("one"), give(&other)).await.unwrap();
    choose_api(&fake, item).await;
    let heard = |machine: &Machine| machine.hub.fleet.of(a.hub.key.id());
    let has_wish = async {
        while heard(&b).is_none_or(|facts| facts.chosen.is_empty()) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, has_wish).await.expect("beta hears it");
    b.stop().await;
    let b = b.resume_as(&addresses, fast(), "0.0.1").await;
    // It is told again when something changes, and in the end what is so then.
    let is_different = |status: &Status| {
        let mut machines = status.machines.iter();
        machines.any(|one| {
            one.facts
                .as_ref()
                .is_some_and(|facts| facts.version == "0.0.1")
        })
    };
    a.until("alpha knows", is_different).await;
    a.enable("s-new", "new").await;
    // The agents of a machine come first, and right after them its facts.
    b.until("beta hears of it", |status| {
        let mut machines = status.machines.iter().filter(|one| one.facts.is_some());
        machines.any(|one| one.agents.iter().any(|agent| agent.name.as_str() == "new"))
    })
    .await;
    let facts = heard(&b).expect("facts");
    assert_eq!(facts.version, crate::VERSION);
    assert!(facts.chosen.is_empty() && facts.turns.is_empty());
}
