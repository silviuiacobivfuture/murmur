//! An agent stays who it is, in its project and in its tasks, whatever it is called
//! and whoever leads.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{
    changes::{accept, ask, room, why, yes},
    forged::{Dice, shuffled},
    shop::{act, agent, by, give, new, roles, works},
    *,
};
use murmur_core::Policy;
use murmur_engine::Engine;
use murmur_proto::{Change, TaskAct, TaskId, TaskState, WorkRole};

/// What the daemons do when machines meet, until nothing is left to tell.
fn meet(a: &mut Engine, b: &mut Engine) {
    for _ in 0..3 {
        sync_at(a, b, 5_000);
        let (of_a, of_b) = (a.agents(), b.agents());
        a.set_remote_agents(b.id(), of_b);
        b.set_remote_agents(a.id(), of_a);
    }
}

/// The agent on beta as this machine sees it: its name everywhere, and what it has.
fn seen(engine: &Engine) -> String {
    let settings = engine.room_settings();
    let mut agents = settings.agents.iter();
    let work = agents.find(|one| one.agent.machine.as_str() == "beta");
    let work = work.unwrap();
    assert_eq!(settings.agents.len(), 2);
    let task = shop::only(engine);
    format!(
        "{} {:?} {:?} counts {}, {:?} by {}",
        work.agent,
        work.roles,
        work.project,
        work.counts,
        task.info.state,
        task.info.worker.unwrap(),
    )
}

fn expect(engines: [&Engine; 2], name: &str, lead: &str) {
    let expected = format!(
        "{name}@beta [Worker, Reviewer] Some(\"SHOP\") counts true, {:?} by {name}@beta",
        TaskState::InWork
    );
    for engine in engines {
        assert_eq!(seen(engine), expected);
        assert_eq!(engine.lead().unwrap().to_string(), lead);
        let mut agents = engine.room_settings().agents;
        agents.retain(|one| one.agent.machine.as_str() == "alpha");
        let (one, two) = (agents[0].agent.to_string(), format!("{name}@beta"));
        // Its own setting counts for it, and that of the room for the other.
        assert_eq!(why(engine, &one, &two), "inbox agent");
        assert_eq!(why(engine, &two, &one), "auto room");
    }
}

#[test]
fn an_agent_with_a_task_is_renamed_leads_and_stops_leading() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    // Two that hear of everything later.
    for (seed, name) in [(3, "gamma"), (4, "delta")] {
        a.admit(key(seed).id(), name.parse().unwrap(), 1_000)
            .unwrap();
    }
    meet(a, b);
    let both = [WorkRole::Worker, WorkRole::Reviewer];
    roles(a, agent(2, "two"), &both);
    yes(a, room(Some(Policy::Auto)));
    yes(a, changes::agent("two@beta", Some(Policy::Inbox)));
    yes(a, Change::RoomTasks { on: true });
    shop::change(a, works(agent(2, "two"), true));
    meet(a, b);
    let task = TaskId::New(act(a, by("one"), new("Customers can pay by card")));
    act(a, by("one"), give(&task, agent(2, "two")));
    meet(a, b);
    let begin = TaskAct::Begin { task };
    b.act_alone(by("two"), begin, vec![], 1_000).unwrap();
    meet(a, b);
    expect([a, b], "two", "one@alpha");

    // Asked for from the other machine.
    let api = Some("api".parse().unwrap());
    a.rename_agent(&"two@beta".parse().unwrap(), api, 2_000)
        .unwrap();
    meet(a, b);
    expect([a, b], "api", "one@alpha");
    a.set_lead(&"api@beta".parse().unwrap(), 2_100).unwrap();
    meet(a, b);
    let lead = Some("lead".parse().unwrap());
    b.rename_agent(&"api@beta".parse().unwrap(), lead, 2_200)
        .unwrap();
    meet(a, b);
    expect([a, b], "lead", "lead@beta");
    // The name goes with the role, and nothing else does.
    let back = Change::Lead {
        agent: "one@alpha".parse().unwrap(),
    };
    let id = ask(a, by("one"), back).unwrap();
    accept(a, id).unwrap();
    meet(a, b);
    expect([a, b], "api", "one@alpha");

    // The same for whoever hears it in another order, and after a restart of it.
    for seed in 1..=60 {
        let mut dice = Dice::new(seed);
        let (disk, fresh) = shuffled(a, 3 + (seed % 2) as u8, &mut dice);
        for mut engine in [fresh, disk.engine(3 + (seed % 2) as u8)] {
            for of in [&*a, &*b] {
                engine.set_remote_agents(of.id(), of.agents());
            }
            expect([&engine, a], "api", "one@alpha");
            assert_eq!(engine.tasks(), a.tasks(), "seed {seed}");
        }
    }
}
