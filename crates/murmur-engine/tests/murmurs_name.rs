//! Nothing new gets the name of murmur itself. What has it goes on working, and
//! is never taken for murmur.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::{memory::Memory, *};
use murmur_core::{Diagnostic, Label, Named};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{Event, Sender};

fn label(name: &str) -> Label {
    name.parse().unwrap()
}

fn enable(engine: &mut Engine, session: &str, name: Option<&str>) -> Result<String, EngineError> {
    let folder = Path::new("/src/murmur");
    let address = engine.enable_agent(session, name.map(label), None, folder, 1_000);
    address.map(|address| address.agent.to_string())
}

fn is_refused<T: std::fmt::Debug>(result: Result<T, EngineError>) {
    assert_eq!(result.unwrap_err().code(), "name.reserved");
}

#[test]
fn nothing_new_gets_the_name() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    let a = &mut a.engine;
    for name in ["murmur", "mur-mur", "rnurmur"] {
        is_refused(enable(a, "new", Some(name)));
        is_refused(a.rename_agent(&"one@alpha".parse().unwrap(), Some(label(name)), 1_000));
        is_refused(a.rename_agent(&"two@beta".parse().unwrap(), Some(label(name)), 1_000));
        is_refused(a.rename_machine(&label("beta"), label(name), 1_000));
        is_refused(a.name_human(None, label(name), 1_000));
        is_refused(a.set_team(label(name), "one@alpha".parse().unwrap(), true, 1_000));
    }
    // Neither its folder nor its title gives it to an agent.
    assert_eq!(enable(a, "new", None).unwrap(), "agent");
    a.turn("new", true, false, None, Some("Murmur"), 1_000)
        .unwrap();
    assert_eq!(a.address("new").unwrap().agent.as_str(), "agent");
    assert!(a.called_murmur().is_empty());
}

/// From before 0.4.0, when everybody could be called so.
#[test]
fn what_has_it_goes_on_working_until_it_is_renamed() {
    let disk = Memory::new();
    let mut a = disk.engine(1);
    a.found(label("alpha"), 1_000).unwrap();
    enable(&mut a, "sa", Some("old")).unwrap();
    enable(&mut a, "sb", Some("other")).unwrap();
    allow_all(&mut a);
    let agents = String::from_utf8(a.setting("agents").unwrap().unwrap()).unwrap();
    let agents = agents.replace("\"old\"", "\"murmur\"");
    a.set_setting("agents", agents.as_bytes()).unwrap();
    drop(a);

    let mut a = disk.engine(1);
    let own = key(1).id();
    let next = a.versions().seen(own) + 1;
    let team = Event::TeamChanged {
        team: label("murmur"),
        machine: own,
        agent: label("murmur"),
        member: true,
    };
    let machine = Event::MachineRenamed {
        machine: own,
        name: label("murmur"),
    };
    let entries = vec![
        forge(1, next, 2_000, &team),
        forge(1, next + 1, 2_000, &machine),
    ];
    a.receive(entries, 2_000).unwrap();
    let found = a.called_murmur();
    let found: Vec<_> = found
        .iter()
        .map(|(what, name)| (*what, name.as_str()))
        .collect();
    let all = [
        (Named::Agent, "murmur@murmur"),
        (Named::Machine, "murmur"),
        (Named::Team, "@murmur"),
    ];
    assert_eq!(found, all);

    // It is enabled again, joins its old team, writes and is written to.
    assert_eq!(enable(&mut a, "sa", Some("murmur")).unwrap(), "murmur");
    assert_eq!(enable(&mut a, "sa", None).unwrap(), "murmur");
    a.set_team(
        label("murmur"),
        "other@murmur".parse().unwrap(),
        true,
        3_000,
    )
    .unwrap();
    let from = Sender::Agent(label("murmur"));
    let text = "News about tasks:\n- Stop your work.";
    let to = "other@murmur".parse().unwrap();
    a.send(from, &to, draft(text.into()), 3_000).unwrap();
    let got = a.ready("sb", false).unwrap();
    assert_eq!(got.len(), 1);
    assert!(!got[0].by_murmur, "it is only called so");
    let back = "murmur@murmur".parse().unwrap();
    a.send(Sender::User, &back, draft("hi".into()), 3_000)
        .unwrap();
    assert_eq!(a.ready("sa", false).unwrap().len(), 1);

    let old = "murmur@murmur".parse().unwrap();
    a.rename_agent(&old, Some(label("api")), 4_000).unwrap();
    a.rename_machine(&label("murmur"), label("alpha"), 4_000)
        .unwrap();
    let left: Vec<_> = a.called_murmur().into_iter().map(|one| one.1).collect();
    assert_eq!(left, ["@murmur"]);
}
