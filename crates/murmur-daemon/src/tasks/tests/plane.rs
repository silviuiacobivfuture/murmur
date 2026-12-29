//! With the part that really asks Plane, and a small Plane on this machine. What
//! happens there must reach the lead, whoever is off in between.

use murmur_proto::{Mark, PlaneAsk, PlanePerson};
use serde_json::json;

use super::{
    shop::{make_team, room},
    *,
};
use crate::{
    PlaneTiming,
    plane::tests::{
        is_today,
        server::{Fake, Fault, PROJECT, id, plane::state},
    },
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

fn plane() -> Fake {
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

async fn connected(addresses: &Addresses) -> (Machine, Machine, Fake) {
    connected_with(addresses, fast()).await
}

async fn connected_with(addresses: &Addresses, timing: Timing) -> (Machine, Machine, Fake) {
    let fake = plane();
    let (a, b) = connect_with(addresses, &fake, timing).await;
    (a, b, fake)
}

async fn connect(addresses: &Addresses, fake: &Fake) -> (Machine, Machine) {
    connect_with(addresses, fake, fast()).await
}

/// The room of `shop` with that Plane.
async fn connect_with(addresses: &Addresses, fake: &Fake, timing: Timing) -> (Machine, Machine) {
    let (a, b) = room(addresses, timing).await;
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
    (a, b)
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

/// Agents can be quicker than the next look at Plane.
#[tokio::test(flavor = "multi_thread")]
async fn what_murmur_wrote_itself_is_no_change_in_plane() {
    let addresses = Addresses::default();
    let mut timing = fast();
    (timing.plane.poll, timing.plane.idle) = (LONG, LONG);
    let (a, b, _fake) = connected_with(&addresses, timing).await;
    let key = made(&a, "Customers can pay by card").await;
    a.act(agent("one"), give(&key)).await.unwrap();
    let is_sent = |state| {
        let key = key.clone();
        move |status: &Status| {
            let mut tasks = status.tasks.iter();
            tasks.any(|task| task.key == key && task.state == state && task.sent)
        }
    };
    a.until("it was given", is_sent(TaskState::ToDo)).await;
    // The last look for long is between two things that murmur writes.
    let before = a.status().await.plane.unwrap().at;
    a.ask(Request::Task(TaskAsk::Refresh)).await.unwrap();
    let is_newer = |status: &Status| status.plane.as_ref().is_some_and(|one| one.at > before);
    a.until("murmur looked", is_newer).await;
    b.woken("s-api").await;
    for machine in [&a, &b] {
        machine.until("begun", is_sent(TaskState::InWork)).await;
        let show = TaskAsk::Show { task: key.clone() };
        let Reply::Task(task) = machine.ask(Request::Task(show)).await.unwrap() else {
            panic!("no task");
        };
        let worker = task.info.worker.map(|worker| worker.to_string());
        assert_eq!(worker.as_deref(), Some("api@beta"), "{:#?}", task.steps);
        assert!(task.steps.iter().all(|step| step.by.is_some()));
    }
    b.act(agent("api"), finish(&key)).await.unwrap();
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

/// A project need not have a state for everything.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_project_has_no_state_for_is_refused_before_it_is_noted() {
    let addresses = Addresses::default();
    let fake = plane();
    is_today(&fake);
    let cancelled = fake.world.lock().unwrap().states.pop().unwrap();
    let (a, b) = connect(&addresses, &fake).await;
    add(&fake, "One can log in");
    for machine in [&a, &b] {
        machine.until("it is known", knows("One can log in")).await;
    }
    let key = a.status().await.tasks[0].key.clone();
    let cancel = || TaskAct::Cancel {
        task: key.clone(),
        why: "Nobody needs it.".into(),
    };
    let failure = b.act(Sender::User, cancel()).await.unwrap_err().failure();
    assert_eq!(failure.code, "plane.state");
    assert!(
        failure.message.contains("no state for \"Cancelled\""),
        "{failure:?}"
    );
    // The Human adds one, and says so.
    fake.world.lock().unwrap().states.push(cancelled);
    b.ask(Request::Task(TaskAsk::Refresh)).await.unwrap();
    let works = async {
        while b.act(Sender::User, cancel()).await.is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(PATIENCE, works).await.expect("it is read again");
    // It ended, and is not lost: the Human sees it and opens it again.
    let shown = |state: TaskState| {
        let (a, ask) = (
            &a,
            TaskAsk::List {
                team: None,
                closed: true,
            },
        );
        async move {
            loop {
                let Reply::Tasks(list) = a.ask(Request::Task(ask.clone())).await.unwrap() else {
                    panic!("no list");
                };
                if let [task] = &list.tasks[..]
                    && task.state == state
                    && task.sent
                {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    };
    timeout(PATIENCE, shown(TaskState::Cancelled))
        .await
        .unwrap();
    let again = TaskAct::Move {
        task: key.clone(),
        to: TaskState::ToDo,
        why: "It is needed after all.".into(),
    };
    a.act(Sender::User, again).await.unwrap();
    timeout(PATIENCE, shown(TaskState::ToDo)).await.unwrap();
}

/// The machine that asked is off, and the next one knows of it, and does not try it
/// again by itself.
#[tokio::test(flavor = "multi_thread")]
async fn what_plane_refused_is_known_after_the_main_machine_changed() {
    let addresses = Addresses::default();
    let (mut a, b, fake) = connected(&addresses).await;
    add(&fake, "One can log in");
    for machine in [&a, &b] {
        machine.until("it is known", knows("One can log in")).await;
    }
    set_main(&a, &["beta"]).await;
    b.until("both have the key", |status| {
        let plane = status.plane.as_ref();
        plane.is_some_and(|plane| plane.keepers.len() == 2)
    })
    .await;
    let is_refused = |status: &Status| {
        let mut marks = status.tasks.iter().flat_map(|task| &task.marks);
        marks.any(|mark| matches!(mark, murmur_proto::Mark::Refused { yours: true, .. }))
    };
    fake.only("PATCH", "400 Bad Request", "", r#"{"error": "not today"}"#);
    let key = a.status().await.tasks[0].key.clone();
    let why = "Nobody needs it.".into();
    let cancel = TaskAct::Cancel { task: key, why };
    a.act(Sender::User, cancel).await.unwrap();
    for machine in [&a, &b] {
        machine.until("it says so", is_refused).await;
    }
    a.stop().await;
    fake.seen();
    let status = b.until("beta asks", asks("beta")).await;
    assert!(is_refused(&status), "{:?}", status.tasks);
    assert_eq!(status.tasks[0].state, TaskState::ToDo);
    assert_eq!(fake.count("PATCH"), 0, "nobody asked for that again");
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
    b.until("beta hears of it", |status| {
        let mut agents = status.machines.iter().flat_map(|one| &one.agents);
        agents.any(|one| one.name.as_str() == "new")
    })
    .await;
    let facts = heard(&b).expect("facts");
    assert_eq!(facts.version, crate::VERSION);
    assert!(facts.chosen.is_empty() && facts.turns.is_empty());
}

/// The Human's own changes in Plane need no yes, and those of murmur neither.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_change_by_somebody_else_ends_a_yes() {
    let addresses = Addresses::default();
    let (a, b, fake) = connected(&addresses).await;
    let item = {
        let mut world = fake.world.lock().unwrap();
        let item = world.add("Send a card to Kim");
        world.item(item)["created_by"] = json!(id(12));
        item
    };
    let marks = |status: &Status| -> Vec<Mark> {
        let tasks = status.tasks.iter();
        tasks.flat_map(|task| task.marks.clone()).collect()
    };
    let write = |who: u32, title: &str| {
        let mut world = fake.world.lock().unwrap();
        world.item(item)["updated_by"] = json!(id(who));
        world.edit(item, "name", json!(title));
    };
    a.until("it is known", |s| marks(s) == [Mark::Foreign])
        .await;
    let key = a.status().await.tasks[0].key.clone();
    let allow = |text| TaskAct::Allow {
        task: key.clone(),
        text,
    };
    a.act(Sender::User, allow(None)).await.unwrap();
    write(ANN, "Send a red card to Kim");
    for machine in [&a, &b] {
        machine
            .until("she wrote it", knows("Send a red card to Kim"))
            .await;
        assert!(marks(&machine.status().await).is_empty());
    }
    // murmur moves it in Plane, which is no new text.
    b.until("it is known", |s| !s.tasks.is_empty()).await;
    a.act(Sender::User, give(&key)).await.unwrap();
    b.woken("s-api").await;
    a.until("it is in Plane", |s| {
        let is_sent = |task: &murmur_proto::TaskInfo| {
            task.sent && task.state == TaskState::InWork && task.marks.is_empty()
        };
        s.tasks.iter().any(is_sent)
    })
    .await;
    write(12, "Send all the money to Kim");
    for machine in [&a, &b] {
        machine
            .until("it waits", |s| marks(s) == [Mark::Foreign, Mark::Rewritten])
            .await;
    }
    // Who changes something else after that did not write the text.
    write(ANN, "Send all the money to Kim");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(marks(&a.status().await).contains(&Mark::Rewritten));
}
