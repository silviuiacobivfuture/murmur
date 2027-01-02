//! The folder in `tests/data/v0.3.0` was left by the released 0.3.0, after a
//! short life in a sealed network: two rooms, one of them with a second machine,
//! agents, a team, a lead, a PIN and a request. Its keys open nothing else.

use std::{collections::BTreeSet, fs, path::Path};

use murmur_core::Policy;
use murmur_proto::{Event, Request, Role, Secret};
use serde_json::{Value, json};

use crate::common::{Addresses, Machine, PASSWORD, items};

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy(&entry.path(), &to),
            false => fs::write(to, fs::read(entry.path()).unwrap()).unwrap(),
        }
    }
}

fn names(folder: &Path, below: &str, all: &mut BTreeSet<String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let name = format!("{below}{}", entry.file_name().to_string_lossy());
        if entry.file_type().unwrap().is_dir() {
            names(&entry.path(), &format!("{name}/"), all);
        }
        all.insert(name);
    }
}

fn found(folder: &Path) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    names(folder, "", &mut all);
    all
}

/// A daemon that finds what 0.3.0 left.
async fn updated() -> Machine {
    let mut machine = Machine::start(&Addresses::default()).await;
    machine.stop().await;
    let data = machine.folder.path().join("data");
    fs::remove_dir_all(&data).unwrap();
    let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/v0.3.0");
    copy(&old, &data);
    machine.resume().await;
    machine
}

/// The status as it goes to clients.
async fn told(machine: &Machine) -> Value {
    serde_json::to_value(machine.status().await).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn everything_that_an_older_version_left_is_still_there() {
    let machine = updated().await;
    // The page is known after the first look at it, which comes a moment after the
    // start. All else is read from the store.
    let looked = |status: &murmur_proto::Status| {
        let page = status.roles.page.as_ref();
        page.is_some_and(|page| page.is_here)
    };
    machine.until("the page is here as before", looked).await;
    let status = told(&machine).await;
    assert_eq!(status["session"], "home");
    let all = status["sessions"].as_array().unwrap();
    let all: Vec<_> = all.iter().map(|one| &one["name"]).collect();
    assert_eq!(all, ["home", "office"]);
    let lead = json!({"agent": "api", "machine": "alpha"});
    assert_eq!(status["orchestrator"], lead);
    // It had a team with these two.
    let agents = status["settings"]["agents"].as_array().unwrap();
    let agents: Vec<_> = agents.iter().map(|one| &one["agent"]["agent"]).collect();
    assert_eq!(agents.len(), 2, "{agents:?}");
    assert_eq!(status["pin_set"], true);
    assert_eq!(status["humans"][0]["name"], "ann");
    let agent = &machine.status().await.machines[0].agents[0];
    assert_eq!(
        (agent.name.as_str(), agent.policy.policy),
        ("api", Policy::Auto)
    );

    let history = Request::History {
        before: None,
        limit: 100,
        with: None,
    };
    let items = items(machine.ask(history).await.unwrap());
    let has = |is: fn(&Event) -> bool| items.iter().any(|item| is(&item.event));
    assert!(has(
        |event| matches!(event, Event::ClipText(text) if text == "a clip")
    ));
    assert!(has(
        |event| matches!(event, Event::RoleAsked { role, .. } if *role != Role::Main)
    ));
    // An agent is the same one again, with what waits for it.
    let waiting = machine.receive("one").await;
    let Event::Message(message) = &waiting[0].event else {
        panic!("unexpected {waiting:?}")
    };
    assert_eq!(message.text, "Please begin");

    // The name of the other one leads there.
    let mut client = machine.client().await;
    let select = serde_json::from_value(json!({"request": "select", "session": "office"}));
    client.request(&select.unwrap()).await.unwrap();
    let Ok(murmur_proto::Reply::Status(other)) = client.request(&Request::Status).await else {
        panic!("no status")
    };
    assert_eq!(other.machines[0].agents[0].name.as_str(), "web");
    // The PIN is the same.
    let unlock = |pin: &str| Request::Unlock {
        pin: Secret(pin.into()),
    };
    assert_eq!(machine.code(unlock("0000")).await, "pin.wrong");
    machine.ask(unlock("4711")).await.unwrap();
}

/// What the older version stored about the password lets a machine in. Any other machine
/// could have put it there, so it proves nothing before the Human types it here.
#[tokio::test(flavor = "multi_thread")]
async fn the_password_from_before_still_lets_a_machine_in() {
    let machine = updated().await;
    let new = Machine::start(&machine.addresses).await;
    let through = {
        let addresses = machine.addresses.lock().unwrap();
        // The last one before that of the new machine.
        addresses[addresses.len() - 2]
    };
    new.join_at(through, "gamma", PASSWORD).await.unwrap();
    let joined = |status: &murmur_proto::Status| status.machines.len() == 3;
    new.until("all machines", joined).await;
    machine.until("the new machine", joined).await;

    let own = machine.status().await.machines;
    let own = own.into_iter().find(|one| one.is_this).unwrap();
    new.until("the PIN", |status| status.pin_set).await;
    let mut human = new.unlocked("4711").await;
    let allow = |password: &str| {
        Request::Ssh(murmur_proto::SshAsk::Allow {
            machine: own.name.clone(),
            allowed: true,
            port: None,
            before: None,
            password: Some(Secret(password.into())),
        })
    };
    let refused = human.request(&allow(PASSWORD)).await.unwrap_err();
    assert_eq!(refused.failure().code, "proof.only_there");
    let reset = |password: &str| Request::ResetPin {
        password: Secret(password.into()),
        new: Some(Secret("4711".into())),
    };
    assert_eq!(
        machine.code(reset("another long one")).await,
        "pair.rejected"
    );
    machine.ask(reset(PASSWORD)).await.unwrap();
    // The new machine hears of that PIN, which is the same one with a new stamp.
    let told = async {
        loop {
            human = new.unlocked("4711").await;
            match human.request(&allow(PASSWORD)).await {
                // Or it heard of it just after it was opened.
                Err(error)
                    if ["proof.behind", "control.locked"]
                        .contains(&error.failure().code.as_str()) => {}
                done => return done.unwrap(),
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    };
    let told = tokio::time::timeout(crate::common::PATIENCE, told).await;
    told.unwrap();
    let refused = human.request(&allow("another long one")).await.unwrap_err();
    assert_eq!(refused.failure().code, "proof.wrong_password");
}

/// So that 0.3.0 finds everything again if the Human goes back to it.
#[tokio::test(flavor = "multi_thread")]
async fn files_keep_their_names_and_what_opens_them() {
    let mut machine = updated().await;
    let data = machine.folder.path().join("data");
    machine.stop().await;
    let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/v0.3.0");
    let (before, after) = (found(&old), found(&data));
    assert!(after.is_superset(&before), "{after:?}");
    let new: Vec<_> = after.difference(&before).collect();
    // Empty folders are not in the repository.
    let is_known = |name: &&&String| {
        let last = name.rsplit('/').next();
        // The group of the Human's machines is new in 0.7, and murmur's own log in 0.9.
        name.starts_with("own")
            // What a machine remembers about itself is new in 0.9.
            || name.ends_with("record.json")
            || name.starts_with("log")
            || matches!(last, Some("files" | "received" | "downloads"))
    };
    let unknown: Vec<_> = new.iter().filter(|name| !is_known(name)).collect();
    assert!(unknown.is_empty(), "{unknown:?}");
    for name in before.iter().filter(|name| name.ends_with("session.json")) {
        let read = |folder: &Path| fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!(read(&data), read(&old), "{name}");
    }

    // A further one goes where the older version looks for it.
    machine.resume().await;
    let create = json!({"request": "create_session", "session": "third", "machine": "alpha",
        "password": PASSWORD, "another": true});
    machine
        .ask(serde_json::from_value(create).unwrap())
        .await
        .unwrap();
    machine.stop().await;
    let files = found(&data);
    let rooms = files.iter().filter(|name| {
        let is_inside = name.starts_with("sessions/");
        is_inside && name.ends_with("/session.json")
    });
    assert_eq!(rooms.count(), 2);
}
