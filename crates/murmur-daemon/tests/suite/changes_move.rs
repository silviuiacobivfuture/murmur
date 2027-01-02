//! `/murmur move`, with what Claude Code really runs, against a whole daemon.

use murmur_agent::{Context, HookEvent, handle_hook, run_skill};
use murmur_client::Client;
use murmur_core::Policy;
use murmur_proto::{Change, Reply, Request, Scope, Secret, Status};

use super::{
    changes::{PIN, answer, seen},
    rooms::with,
};
use crate::common::{Addresses, Machine, password};

const CLAUDE: &str = "claude-1";

fn context(machine: &Machine) -> Context {
    Context {
        socket: machine.socket(),
        claude_session: Some(CLAUDE.into()),
        claude_pid: None,
        folder: machine.folder.path().into(),
        launcher: None,
        start_key: None,
        has_terminal: true,
        texts: Default::default(),
    }
}

/// A machine in `home`, where its agent is, and in `work`.
async fn two_rooms() -> Machine {
    let machine = Machine::start(&Addresses::default()).await;
    machine.create("alpha").await;
    let another = Request::CreateRoom {
        room: "work".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: password(),
        another: true,
        pin: murmur_proto::FirstPin::None,
    };
    machine.ask(another).await.unwrap();
    // Each room has a lead, which stays where it is.
    for (room, name) in [("home", "ann"), ("work", "bea")] {
        let enable = Request::EnableAgent {
            claude_session: name.into(),
            name: Some(name.parse().unwrap()),
            title: None,
            folder: "/work".into(),
            switch: false,
        };
        let mut client = with(&machine, room).await;
        client.request(&enable).await.unwrap();
    }
    let said = run_skill("in home api", &context(&machine)).await.stdout;
    assert!(said.starts_with("Enabled."), "{said}");
    machine
}

async fn place(machine: &Machine) -> (String, String) {
    let mut client = machine.client().await;
    let claude_session = CLAUDE.into();
    let find = Request::FindAgent { claude_session };
    let Reply::Enabled { address } = client.request(&find).await.unwrap() else {
        panic!("no agent");
    };
    let Reply::Status(status) = client.request(&Request::Status).await.unwrap() else {
        panic!("no status");
    };
    (status.room.unwrap().to_string(), address.agent.to_string())
}

fn at(room: &str) -> (String, String) {
    (room.into(), "api".into())
}

#[tokio::test(flavor = "multi_thread")]
async fn in_a_room_with_a_pin_it_says_what_to_do_and_moves_after_the_yes() {
    let machine = two_rooms().await;
    // In `home`, and in `home` only.
    machine.set_pin(None, Some(PIN)).await;
    let said = run_skill("move work", &context(&machine)).await.stdout;
    assert!(said.starts_with("Not moved yet."), "{said}");
    for hint in ["the Human has to allow it", "PIN", "Do not try it again"] {
        assert!(said.contains(hint), "{hint}: {said}");
    }
    assert_eq!(place(&machine).await, at("home"));
    // Once more is no second request.
    run_skill("move work", &context(&machine)).await;
    let mut home = with(&machine, "home").await;
    let Reply::Status(status) = home.request(&Request::Status).await.unwrap() else {
        panic!("no status");
    };
    assert_eq!(status.changes.len(), 1);
    let change = &status.changes[0];
    assert!(
        matches!(&change.change, Some(Change::MoveAgent { agent, .. })
        if agent.to_string() == "api@alpha")
    );
    let yes = answer(change.id, true, seen(change));
    let refused = home.request(&yes).await.unwrap_err();
    assert_eq!(refused.failure().code, "control.locked");
    // The room it goes to has no say in this.
    let mut work = with(&machine, "work").await;
    let refused = work.request(&yes).await.unwrap_err();
    assert_eq!(refused.failure().code, "change.unknown");

    let pin = Secret(PIN.into());
    home.request(&Request::Unlock { pin }).await.unwrap();
    home.request(&yes).await.unwrap();
    // It enters the new room before it leaves the other.
    let moved = |status: &Status| {
        let mut rooms = status.rooms.iter();
        rooms.all(|room| room.agents.len() == 1 + usize::from(room.name.as_str() == "work"))
    };
    machine.until("it moved", moved).await;
    assert_eq!(place(&machine).await, at("work"));
    // Each room says who is in the other, and nothing of what they do.
    let who = async |client: &mut Client| {
        let Reply::Status(status) = client.request(&Request::Status).await.unwrap() else {
            panic!("no status");
        };
        let rooms = status.rooms.into_iter();
        let rooms = rooms.map(|room| {
            let agents = room.members.into_iter().flat_map(|one| one.agents);
            let agents = agents.map(|agent| agent.name.to_string()).collect();
            (room.name.to_string(), agents)
        });
        rooms.collect::<Vec<(String, Vec<String>)>>()
    };
    let all = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    let expected = [
        ("home".to_owned(), vec![]),
        ("work".to_owned(), all(&["api", "bea"])),
    ];
    assert_eq!(who(&mut home).await, expected);
    // The shown room says it with its own machines.
    let expected = [
        ("home".to_owned(), all(&["ann"])),
        ("work".to_owned(), vec![]),
    ];
    assert_eq!(who(&mut work).await, expected);
    // The hooks of the same Claude go on in the new room.
    let input = format!(r#"{{"session_id":"{CLAUDE}","prompt":"hello"}}"#);
    let output = handle_hook(
        HookEvent::UserPromptSubmit,
        input.as_bytes(),
        &context(&machine),
    )
    .await;
    assert!(!output.stderr.contains("error"), "{}", output.stderr);
    assert_eq!(place(&machine).await, at("work"));
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_no_it_stays() {
    let machine = two_rooms().await;
    machine.set_pin(None, Some(PIN)).await;
    run_skill("move work", &context(&machine)).await;
    let mut home = with(&machine, "home").await;
    let Reply::Status(status) = home.request(&Request::Status).await.unwrap() else {
        panic!("no status");
    };
    home.request(&answer(status.changes[0].id, false, ""))
        .await
        .unwrap();
    let said = run_skill("move work", &context(&machine)).await.stdout;
    assert!(said.contains("the Human said no"), "{said}");
    assert_eq!(place(&machine).await, at("home"));
}

/// A program could make a room of its own, with its own PIN, where everything
/// passes, and take an agent there.
#[tokio::test(flavor = "multi_thread")]
async fn a_looser_room_is_no_way_around_the_settings() {
    let machine = two_rooms().await;
    // Without a PIN and with the same settings it moves at once, as before.
    let said = run_skill("move work", &context(&machine)).await.stdout;
    assert!(said.starts_with("Moved."), "{said}");
    run_skill("move home", &context(&machine)).await;
    assert_eq!(place(&machine).await, at("home"));

    let mut work = with(&machine, "work").await;
    let pin = |new| Request::SetPin {
        current: None,
        new: Some(Secret(new)),
        password: password(),
    };
    work.request(&pin(PIN.into())).await.unwrap();
    let pin = Secret(PIN.into());
    work.request(&Request::Unlock { pin }).await.unwrap();
    let auto = Request::SetPolicy {
        scope: Scope::Machine("alpha".parse().unwrap()),
        policy: Some(Policy::Auto),
    };
    work.request(&auto).await.unwrap();
    let said = run_skill("move work", &context(&machine)).await.stdout;
    assert!(said.starts_with("Not moved yet."), "{said}");
    assert_eq!(place(&machine).await, at("home"));
}
