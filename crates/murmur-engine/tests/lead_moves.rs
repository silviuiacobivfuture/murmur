//! What the lead may do with projects without a question: move an agent to one that
//! the Human let into the room. Never more than that.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{
    shop::{agent, by, change, project, shop},
    *,
};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{AgentRef, Author, Change, PlaneId, ProjectRef, Refused};

fn work(agent: AgentRef, id: PlaneId, key: &str) -> Change {
    let key = key.into();
    let review = None;
    let project = Some(ProjectRef { id, key, review });
    Change::Work { agent, project }
}

fn other() -> PlaneId {
    PlaneId("22222222-0000-4000-8000-000000000002".into())
}

fn has(engine: &Engine, name: &str) -> Option<String> {
    let mut agents = engine.room_settings().agents.into_iter();
    let found = agents.find(|one| one.agent.agent.as_str() == name);
    found.unwrap().project
}

#[test]
fn the_lead_moves_agents_only_between_projects_of_the_room() {
    let (mut a, mut b) = shop();
    let (a, b) = (&mut a.engine, &mut b.engine);
    change(a, work(agent(2, "eye"), other(), "WEB"));
    sync(a, b);
    let to_web = |name: &str| work(agent(2, name), other(), "WEB");
    let tries = [
        // Not the lead, and nobody in particular.
        (by("two"), work(agent(2, "eye"), project(), "SHOP")),
        // `eye` is the last one there, so the project would leave the room.
        (by("one"), work(agent(2, "eye"), project(), "SHOP")),
        (
            by("one"),
            Change::Work {
                agent: agent(2, "two"),
                project: None,
            },
        ),
        // One that the Human never let in, under a known name.
        (
            by("one"),
            work(agent(1, "one"), PlaneId("33333333-0000".into()), "SHOP"),
        ),
        (by("one"), Change::RoomTasks { on: false }),
    ];
    for (who, what) in tries {
        let engine = if who == by("two") { &mut *b } else { &mut *a };
        assert!(
            !engine.move_as_lead(&who, &what, 2_000).unwrap(),
            "{what:?}"
        );
    }
    for who in [Author::Human, Author::Somebody] {
        assert!(!a.move_as_lead(&who, &to_web("two"), 2_000).unwrap());
    }
    assert_eq!(has(a, "two").as_deref(), Some("SHOP"));

    // The lead calls it what it likes. It stays as the Human let it in.
    let odd = work(agent(1, "one"), other(), "SHOP");
    assert!(a.move_as_lead(&by("one"), &odd, 2_000).unwrap());
    sync(a, b);
    for engine in [&*a, &*b] {
        assert_eq!(has(engine, "one").as_deref(), Some("WEB"));
        assert!(engine.changes().is_empty());
    }
    // Now `eye` is not the last one any more.
    let to_shop = work(agent(2, "eye"), project(), "SHOP");
    assert!(a.move_as_lead(&by("one"), &to_shop, 2_000).unwrap());
    let again = a.move_as_lead(&by("one"), &to_shop, 2_000);
    assert!(matches!(
        again,
        Err(EngineError::Refused(Refused::ChangeNothing))
    ));
}
