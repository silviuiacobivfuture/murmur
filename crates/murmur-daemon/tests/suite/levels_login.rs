//! Who can make murmur check less in a project, in a room without a PIN.

use murmur_client::place::Place;
use murmur_proto::*;

use crate::common::*;

fn place(machine: &Machine, place: Place) {
    *machine.place.lock().unwrap() = place;
}

fn levels(set: Option<Preset>, program: Option<&str>) -> Request {
    Request::Task(TaskAsk::Levels {
        project: Some("SHOP".into()),
        set: set.map(Level::of),
        program: program.map(Into::into),
    })
}

/// Over a connection of its own, which showed nothing before.
async fn set(machine: &Machine, request: Request) -> Result<ProjectLevel, String> {
    match machine.client().await.request(&request).await {
        Ok(Reply::Levels(mut levels)) => Ok(levels.projects.remove(0)),
        Ok(other) => panic!("unexpected {other:?}"),
        Err(error) => Err(error.failure().code),
    }
}

/// `one@alpha` works in SHOP. The terminal "human" is logged in, and no PIN is set.
async fn shop() -> Machine {
    let machine = Machine::start(&Addresses::default()).await;
    place(&machine, Place::Terminal("human".into()));
    machine.create("alpha").await;
    machine.enable("s-one", "one").await;
    let change = Change::Work {
        agent: "one@alpha".parse().unwrap(),
        project: Some(ProjectRef {
            id: PlaneId("p-shop".into()),
            key: "SHOP".into(),
            review: None,
        }),
    };
    let ask = ChangeAsk::Ask {
        from: Sender::User,
        change,
        why: String::new(),
    };
    let Reply::ChangeWaits { change } = machine.ask(Request::Change(ask)).await.unwrap() else {
        panic!("done without a yes")
    };
    let yes = ChangeAsk::Answer {
        id: change.id,
        allow: true,
        seen: change.outcome.unwrap().seen,
        note: String::new(),
    };
    machine.ask(Request::Change(yes)).await.unwrap();
    machine
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_cannot_make_checks_looser_nor_choose_the_program_and_a_login_can() {
    let machine = shop().await;
    let before = set(&machine, levels(None, None)).await.unwrap();
    assert!(!machine.status().await.pin_set);
    let looser = || levels(Some(Preset::Off), None);
    let program = || levels(None, Some("true"));
    for (who, code) in [
        (Place::Agent, "login.agent"),
        (Place::Terminal("other".into()), "login.needed"),
        (Place::Nowhere, "login.needed"),
    ] {
        place(&machine, who.clone());
        for request in [looser(), program(), levels(Some(Preset::Off), Some("true"))] {
            assert_eq!(set(&machine, request).await.unwrap_err(), code, "{who:?}");
        }
        // Nothing of it is left behind.
        let now = set(&machine, levels(None, None)).await.unwrap();
        assert_eq!((&now.level, &now.program), (&before.level, &before.program));
    }

    place(&machine, Place::Terminal("human".into()));
    let now = set(&machine, program()).await.unwrap();
    assert_eq!(now.program.as_deref(), Some("true"));
    let now = set(&machine, looser()).await.unwrap();
    assert_eq!(now.level, Level::of(Preset::Off));

    // To check more needs nobody, and an agent cannot take the program away.
    place(&machine, Place::Agent);
    let strict = levels(Some(Preset::Strict), None);
    assert_eq!(
        set(&machine, strict).await.unwrap().level,
        Level::of(Preset::Strict)
    );
    let none = levels(None, Some(""));
    assert_eq!(set(&machine, none).await.unwrap_err(), "login.agent");
}
