//! What two versions of murmur wrote about teams, changes and tasks ends the same on
//! every machine once all have one version, whatever order the entries came in.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;
#[path = "common/desk.rs"]
mod desk;

use common::{
    forged::{Dice, claim},
    shop::{act, agent, by, entry, finish, give, new, project},
    teams::{accept, ask, join, member_of, team, view, yes},
    *,
};
use desk::{Desk, NEW, OLD, is_later};
use murmur_core::Policy::{Ask, Auto, Block, Inbox};
use murmur_core::VersionVector;
use murmur_engine::{Engine, Retention};
use murmur_proto::{
    Author, Change, MemberRoles, TaskAct, TaskId, TaskState, TeamPatch, TeamRole, encode,
};

const DAY: u64 = 24 * 60 * 60 * 1000;

/// What the daemons do when machines meet, until nothing is left to tell.
fn meet(a: (&mut Desk, &str), b: (&mut Desk, &str)) {
    for _ in 0..3 {
        desk::meet((&mut *a.0, Some(a.1)), (&mut *b.0, Some(b.1)), 5_000);
        let (one, other) = (a.0.get(), b.0.get());
        one.set_remote_agents(other.id(), other.agents());
        other.set_remote_agents(one.id(), one.agents());
    }
}

/// `one` on alpha leads and `two` on beta works, in a team that has tasks. Gamma and
/// delta may join.
fn shop() -> (Desk, Desk) {
    let (mut a, mut b) = desk::both();
    let engine = a.get();
    for (seed, name) in [(3, "gamma"), (4, "delta")] {
        let name = name.parse().unwrap();
        engine.admit(key(seed).id(), name, 1_000).unwrap();
    }
    let name = || "shop".parse().unwrap();
    for member in ["one@alpha", "two@beta"] {
        let member = member.parse().unwrap();
        engine.set_team(name(), member, true, 1_000).unwrap();
    }
    let roles = TeamPatch {
        roles: vec![MemberRoles {
            agent: agent(2, "two"),
            roles: vec![TeamRole::Worker, TeamRole::Reviewer],
        }],
        ..TeamPatch::default()
    };
    engine
        .set_team_fields(Author::Human, name(), roles, 1_000)
        .unwrap();
    yes(engine, team("shop", Some(Auto)));
    let (team, on) = (name(), true);
    yes(engine, Change::Tasks { team, on });
    let works_in = Change::Project {
        team: name(),
        project: project(),
        key: "SHOP".into(),
        on: true,
        review: None,
    };
    yes(engine, works_in);
    meet((&mut a, OLD), (&mut b, OLD));
    (a, b)
}

/// All that has to be the same everywhere.
fn all(engine: &Engine) -> String {
    format!("{} {:#?}", view(engine), engine.tasks())
}

fn random_step(engine: &mut Engine, dice: &mut Dice, is_a: bool, now: u64) {
    let own = if is_a { "one" } else { "two" };
    let who = |dice: &mut Dice| match dice.roll(3) {
        0 => Author::Human,
        _ => by(own),
    };
    match dice.roll(10) {
        0 => {
            let change = match dice.roll(3) {
                0 => team("shop", [Some(Auto), Some(Ask), None][dice.roll(3) as usize]),
                1 => member_of(
                    "shop",
                    "one@alpha",
                    [Some(Block), None][dice.roll(2) as usize],
                ),
                _ => join("crew", "one@alpha", dice.roll(3) > 0),
            };
            drop(ask(engine, Author::Human, change));
        }
        1 => {
            let open = engine.changes();
            if let Some(one) = open.get(dice.roll(open.len().max(1) as u64) as usize) {
                let id = one.id;
                match dice.roll(4) {
                    0 => drop(engine.answer_change(id, false, "", 1_000)),
                    _ => drop(accept(engine, id)),
                }
            }
        }
        2 => {
            let session = if is_a { "sa" } else { "sb" };
            let name = format!("{own}{}", dice.roll(3)).parse().unwrap();
            let folder = std::path::Path::new("/a");
            drop(engine.enable_agent(session, Some(name), None, folder, now));
        }
        3 => {
            let patch = TeamPatch {
                purpose: Some(format!("purpose {now}")),
                ..TeamPatch::default()
            };
            let name = "shop".parse().unwrap();
            drop(engine.set_team_fields(Author::Human, name, patch, now));
        }
        4 | 5 => drop(engine.act(who(dice), new(&format!("Matter{now} x")), None, false, now)),
        _ => {
            let tasks = engine.tasks();
            let Some(task) = tasks.get(dice.roll(tasks.len().max(1) as u64) as usize) else {
                return;
            };
            let task = task.id.clone().unwrap();
            let what = match dice.roll(5) {
                0 | 1 => give(&task, agent(2, "two")),
                2 => TaskAct::Begin { task },
                3 => finish(&task),
                _ => TaskAct::Accept { task },
            };
            drop(engine.act(who(dice), what, None, false, now));
        }
    }
}

/// `seed`'s machine with this version, after it got everything of `engine` in an order
/// of its own. In between it hears which version the others have, or not.
fn latecomer(engine: &Engine, seed: u8, dice: &mut Dice) -> Desk {
    let mut desk = Desk::new(seed, Some(NEW));
    let everything = engine.missing_from(&VersionVector::default(), 10_000);
    let everything = everything.unwrap();
    let fresh = desk.get();
    while fresh.versions() != engine.versions() {
        let author = key(1 + dice.roll(2) as u8).id();
        if dice.roll(8) == 0 {
            let says = [OLD, NEW][dice.roll(2) as usize];
            fresh.heard_version(author, Some(says), 5_000).unwrap();
        }
        let seen = fresh.versions().seen(author);
        let next = everything
            .iter()
            .filter(|one| one.author == author && one.sequence > seen);
        let some: Vec<_> = next.take(1 + dice.roll(6) as usize).cloned().collect();
        fresh.receive_from(Some(author), some, 5_000).unwrap();
    }
    for seed in [1, 2] {
        fresh
            .heard_version(key(seed).id(), Some(NEW), 5_000)
            .unwrap();
    }
    desk
}

#[test]
fn whatever_two_versions_wrote_ends_the_same_in_any_order() {
    let (mut waited, mut with_tasks) = (0, 0);
    for seed in 1..=6 {
        let mut dice = Dice::new(seed);
        let (mut a, mut b) = shop();
        // Both know some of it from before the update.
        for step in 0..20 {
            let is_a = dice.roll(2) == 0;
            let engine = if is_a { a.get() } else { b.get() };
            random_step(engine, &mut dice, is_a, 2_000 + step);
            if dice.roll(4) == 0 {
                meet((&mut a, OLD), (&mut b, OLD));
            }
        }
        a.run(Some(NEW));
        for step in 0..60 {
            let is_a = dice.roll(2) == 0;
            let engine = if is_a { a.get() } else { b.get() };
            random_step(engine, &mut dice, is_a, 3_000 + step);
            match dice.roll(12) {
                0..=2 => meet((&mut a, NEW), (&mut b, OLD)),
                3 => a.run(Some(NEW)),
                4 => b.run(Some(OLD)),
                _ => {}
            }
        }
        meet((&mut a, NEW), (&mut b, OLD));
        // Teams and changes pass at once, tasks do not.
        assert_eq!(view(a.get()), view(b.get()), "seed {seed}");
        waited += usize::from(a.get().tasks() != b.get().tasks());

        b.run(Some(NEW));
        meet((&mut a, NEW), (&mut b, NEW));
        let agreed = all(a.get());
        assert_eq!(all(b.get()), agreed, "seed {seed}");
        with_tasks += usize::from(a.get().tasks().len() > 1);
        for desk in [&mut a, &mut b] {
            desk.run(Some(NEW));
            assert_eq!(all(desk.get()), agreed, "seed {seed}: after a restart");
        }
        for _ in 0..3 {
            let mut late = latecomer(a.get(), 3, &mut dice);
            assert_eq!(all(late.get()), agreed, "seed {seed}");
            late.run(Some(NEW));
            assert_eq!(all(late.get()), agreed, "seed {seed}: after a restart");
        }
    }
    // Otherwise this shows nothing.
    assert!(waited > 3 && with_tasks > 3, "{waited} {with_tasks}");
}

/// The request is from before the update, and either side may answer it.
#[test]
fn a_yes_to_a_change_that_was_asked_before_the_update_counts_at_once() {
    for asks_on_a in [true, false] {
        for answers_on_a in [true, false] {
            let (mut a, mut b) = shop();
            let engine = if asks_on_a { a.get() } else { b.get() };
            let who = by(if asks_on_a { "one" } else { "two" });
            let id = ask(engine, who, member_of("shop", "two@beta", Some(Inbox))).unwrap();
            meet((&mut a, OLD), (&mut b, OLD));
            a.run(Some(NEW));
            meet((&mut a, NEW), (&mut b, OLD));
            accept(if answers_on_a { a.get() } else { b.get() }, id).unwrap();
            for beta in [OLD, NEW] {
                b.run(Some(beta));
                meet((&mut a, NEW), (&mut b, beta));
                for desk in [&mut a, &mut b] {
                    let engine = desk.get();
                    let line = teams::why(engine, "one@alpha", "two@beta");
                    assert_eq!(line, "inbox member of shop", "{asks_on_a} {answers_on_a}");
                    assert!(engine.changes().is_empty());
                }
            }
        }
    }
}

/// Its agent gets another name while the task waits.
#[test]
fn a_task_waits_for_an_update_and_follows_a_rename() {
    let (mut a, mut b) = shop();
    a.run(Some(NEW));
    meet((&mut a, NEW), (&mut b, OLD));
    let id = act(a.get(), by("one"), new("Customers can pay by card"));
    let task = TaskId::New(id);
    act(a.get(), by("one"), give(&task, agent(2, "two")));
    let of_b = act(b.get(), Author::Human, new("The shop opens at eight"));
    assert!(is_later(a.get(), id));
    meet((&mut a, NEW), (&mut b, OLD));
    assert_eq!((a.get().tasks().len(), b.get().tasks().len()), (1, 1));
    let api = Some("api".parse().unwrap());
    let two = "two@beta".parse().unwrap();
    b.get().rename_agent(&two, api, 2_000).unwrap();
    meet((&mut a, NEW), (&mut b, OLD));
    let worker = |engine: &Engine| {
        let mut tasks = engine.tasks().into_iter();
        let task = tasks.find(|one| one.id.as_ref() == Some(&task)).unwrap();
        task.info.worker.unwrap().to_string()
    };
    assert_eq!(worker(a.get()), "api@beta");
    b.run(Some(NEW));
    meet((&mut a, NEW), (&mut b, NEW));
    for desk in [&mut a, &mut b] {
        let tasks = desk.get().tasks();
        assert_eq!(tasks.len(), 2);
        let of_b = Some(TaskId::New(of_b));
        assert!(tasks.iter().any(|task| task.id == of_b));
        assert_eq!(worker(desk.get()), "api@beta");
        let settings = desk.get().teams().remove(0).settings.unwrap();
        let mut members = settings.members.iter();
        let member = members.find(|one| one.agent.to_string() == "api@beta");
        assert!(member.unwrap().roles.contains(&TeamRole::Reviewer));
    }
    let begin = TaskAct::Begin { task };
    b.get().act_alone(by("api"), begin, vec![], 6_000).unwrap();
    meet((&mut a, NEW), (&mut b, NEW));
    let tasks = a.get().tasks();
    let is_begun = |state| state == TaskState::InWork;
    assert!(tasks.iter().any(|task| is_begun(task.info.state)));
}

/// However long the update takes, and however little may be kept.
#[test]
fn what_waits_is_not_deleted() {
    let (mut a, mut b) = shop();
    a.run(Some(NEW));
    meet((&mut a, NEW), (&mut b, OLD));
    act(b.get(), Author::Human, new("The shop opens at eight"));
    act(a.get(), by("one"), new("Customers can pay by card"));
    meet((&mut a, NEW), (&mut b, OLD));
    let strict = Retention {
        messages: Some(1),
        clips: Some(1),
        bytes: Some(1),
    };
    for desk in [&mut a, &mut b] {
        desk.get().set_retention(strict, 10_000).unwrap();
        while desk.get().clean(200 * DAY).unwrap() {}
    }
    a.run(Some(NEW));
    while a.get().clean(400 * DAY).unwrap() {}
    b.run(Some(NEW));
    meet((&mut a, NEW), (&mut b, NEW));
    for desk in [&mut a, &mut b] {
        assert_eq!(desk.get().tasks().len(), 2);
    }
}

/// Only work waits. Murmur never writes this, so that it means the same to all
/// whatever they know, and may be deleted.
#[test]
fn knowledge_that_claims_to_wait_never_counts() {
    use murmur_proto::Event::{AgentRenamed, ChangeAnswered, Later, Task, TeamSet};
    let (mut a, mut b) = shop();
    let change = member_of("shop", "two@beta", Some(Block));
    let asked = ask(a.get(), by("one"), change).unwrap();
    meet((&mut a, OLD), (&mut b, OLD));
    let before = all(a.get());
    let patch = TeamPatch {
        deleted: true,
        ..TeamPatch::default()
    };
    let wrap = |event: &murmur_proto::Event| Later {
        since: OLD.into(),
        event: encode(event).unwrap(),
    };
    let act = murmur_proto::Packed::new(&entry(by("two"), new("Twice in there"))).unwrap();
    let inner = [
        TeamSet {
            team: "shop".parse().unwrap(),
            by: Author::Human,
            patch: murmur_proto::Packed::new(&patch).unwrap(),
        },
        AgentRenamed {
            from: "two".parse().unwrap(),
            to: "odd".parse().unwrap(),
            chosen: true,
        },
        ChangeAnswered {
            request: asked,
            allow: true,
            members: vec![agent(2, "two")],
        },
        wrap(&Task(act)),
    ];
    for event in &inner {
        claim(a.get(), 2, 5_000, &wrap(event));
        assert_eq!(all(a.get()), before, "{event:?}");
    }
    a.run(Some(OLD));
    assert_eq!(all(a.get()), before);
}
