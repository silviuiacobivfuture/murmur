//! Every machine writes what was done on it, and one reads for all. Nothing is written
//! twice, whoever does it.

use murmur_core::VersionVector;
use murmur_proto::Event;

use super::{
    super::write::external,
    daemons::{ask, asks, connect, pair, until_key},
    engine::{enable, on, set_up},
    *,
};
use crate::hub::lock;

fn machine(number: u8) -> MachineId {
    MachineId([number; 32])
}

fn by(number: u8, sequence: u64) -> EntryId {
    EntryId {
        author: machine(number),
        sequence,
    }
}

/// For a desk on machine 2, where 1 writes for itself.
fn seen_by_two(acts: &[(EntryId, TaskEntry)], reads: bool, others: &[u8]) -> Orders {
    Orders {
        reads,
        own: Some(machine(2)),
        others: others.iter().map(|one| machine(*one)).collect(),
        ..orders(acts)
    }
}

#[test]
fn each_writes_its_own_and_the_reader_what_is_left() {
    let task = TaskId::New(by(1, 1));
    let acts = [
        (by(1, 1), new_task("One can log in")),
        (by(2, 1), begin(&task)),
        (by(2, 2), new_task("One can log out")),
    ];
    // The first one makes the task, so what comes after it waits.
    let there = seen_by_two(&acts, true, &[1]);
    let mine: Vec<_> = acts.iter().map(|(id, _)| there.is_mine(*id)).collect();
    assert_eq!(mine, [false, true, true]);
    assert_eq!([0, 1, 2].map(|one| there.waits(one)), [false, true, false]);
    // It is gone, and the one that reads does it.
    let gone = seen_by_two(&acts, true, &[]);
    assert!(acts.iter().all(|(id, _)| gone.is_mine(*id)));
    assert!((0..3).all(|one| !gone.waits(one)));
    // One that only writes never does what others did.
    let writer = seen_by_two(&acts, false, &[]);
    assert!(!writer.is_mine(by(1, 1)) && writer.is_mine(by(2, 1)));
}

#[test]
fn a_machine_that_only_writes_reads_no_list() {
    let fake = plane();
    let item = {
        let mut world = fake.world.lock().unwrap();
        (0..30).for_each(|number| _ = world.add(&format!("Task {number}")));
        world.add("One can log in")
    };
    let acts = [
        (by(2, 1), begin(&of(item))),
        (by(2, 2), finish(&of(item))),
        (by(2, 3), new_task("One can log out")),
    ];
    let mut desk = desk(&fake);
    let done = work(&mut desk, &mut seen_by_two(&acts, false, &[1]));
    assert_eq!(done.len(), 3);
    assert!(done.iter().all(|one| one.refused.is_none()), "{done:?}");
    assert!(is_state(&fake, item, 24));
    assert!(desk.tasks().len() < 30, "it read the whole list");
    assert_eq!(fake.world.lock().unwrap().items.len(), 32);
}

/// The other machine did it, and was gone before it could say so.
#[test]
fn what_another_machine_did_already_is_not_done_again() {
    let fake = plane();
    let item = fake.world.lock().unwrap().add("One can log in");
    let acts = [
        (by(1, 1), new_task("One can log out")),
        (by(1, 2), begin(&of(item))),
        (by(1, 3), finish(&of(item))),
    ];
    let mut first = desk(&fake);
    assert_eq!(work(&mut first, &mut orders(&acts)).len(), 3);
    // Since then the task went on.
    let accept = act(Some(TaskState::Review), TaskAct::Accept { task: of(item) });
    work(&mut first, &mut orders(&[(by(3, 1), accept)]));
    assert!(is_state(&fake, item, 21));
    let count = || {
        let world = fake.world.lock().unwrap();
        (world.items.len(), world.comments.len())
    };
    let before = count();
    let mut second = desk(&fake);
    let done = work(
        &mut second,
        &mut seen_by_two(&[acts[0].clone(), acts[2].clone()], true, &[]),
    );
    assert!(done.iter().all(|one| one.refused.is_none()), "{done:?}");
    assert_eq!(count(), before, "it was written twice");
    assert!(is_state(&fake, item, 21), "it went back");
    assert_ne!(external(by(1, 1)), external(by(2, 1)));
}

#[tokio::test(flavor = "multi_thread")]
async fn each_machine_brings_to_plane_what_was_done_on_it() {
    let fake = plane();
    let (a, b, log) = pair().await;
    enable(&a, "api").await;
    b.until("api leads", |s| s.lead.is_some()).await;
    enable(&b, "web").await;
    a.until("web is there", |s| {
        s.machines.iter().map(|one| one.agents.len()).sum::<usize>() == 2
    })
    .await;
    lock(&log).is_real = true;
    on(&log, &a, set_up).await;
    ask(&a, connect(&fake)).await.unwrap();
    b.until("alpha asks", asks("alpha")).await;
    until_key(&b, true).await;
    for (one, agent) in [(&a, "api"), (&b, "web")] {
        on(&log, one, move |engine| {
            let by = Author::Agent(agent.parse().unwrap());
            let new = new_task(&format!("A task of {agent}")).act;
            let now = crate::hub::now();
            engine.act_alone(by, new, vec![], now).unwrap();
        })
        .await;
    }
    let all_sent = |status: &murmur_proto::Status| {
        status.tasks.len() == 2 && status.tasks.iter().all(|task| task.sent)
    };
    for machine in [&a, &b] {
        machine.until("both are in Plane", all_sent).await;
    }
    assert_eq!(fake.world.lock().unwrap().items.len(), 2);
    let pairs = on(&log, &a, |engine| {
        let all = engine.missing_from(&VersionVector::default(), 10_000);
        let all = all.unwrap().into_iter().filter_map(|entry| {
            let Event::Task(said) = murmur_engine::read_event(&entry.body).unwrap() else {
                return None;
            };
            match &said.read().unwrap().act {
                TaskAct::Carried { entry: of, .. } => Some((of.author, entry.author)),
                _ => None,
            }
        });
        all.collect::<Vec<_>>()
    })
    .await;
    assert_eq!(pairs.len(), 2, "once each");
    assert!(pairs.iter().all(|(of, by)| of == by), "{pairs:?}");
}
