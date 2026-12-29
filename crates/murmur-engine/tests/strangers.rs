//! What a changed murmur of another Human, or somebody in Plane, can try against
//! what the Human of this room decided.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{forged::claim, office::*, teams::*, *};
use murmur_core::{Label, Policy::*};
use murmur_engine::Engine;
use murmur_proto::{
    Author, Change, Event, Mark, NamedChange, Packed, PlaneId, TaskAct, TaskState, TeamPatch,
};

fn name(text: &str) -> Label {
    text.parse().unwrap()
}

/// `one@alpha` and `three@gamma` of the owner are in @crew, which asks, although
/// alpha lets everything pass. Bo has beta.
fn strict() -> (Machine, Machine, Machine) {
    let (mut a, b, c) = office();
    a.engine.set_remote_agents(c.engine.id(), c.engine.agents());
    for agent in ["one@alpha", "three@gamma"] {
        let agent = agent.parse().unwrap();
        a.engine.set_team(name("crew"), agent, true, 1_000).unwrap();
    }
    yes(&mut a.engine, on("alpha", Some(Auto)));
    yes(&mut a.engine, team("crew", Some(Ask)));
    assert_eq!(why(&a.engine, "three@gamma", "one@alpha"), "ask team crew");
    (a, b, c)
}

fn rename(engine: &mut Engine, from: &str, to: &str, now: u64) {
    let patch = TeamPatch {
        name: Some(name(to)),
        ..TeamPatch::default()
    };
    engine
        .set_team_fields(Author::Human, name(from), patch, now)
        .unwrap();
}

fn joins(team: &str) -> Event {
    Event::TeamChanged {
        team: name(team),
        machine: key(2).id(),
        agent: name("two"),
        member: true,
    }
}

/// Its entry claims to be older than the rename, so the name seemed to be taken, and
/// the team lost all that the Human had set for it.
#[test]
fn a_guest_does_not_strip_a_team_by_taking_its_new_name_first() {
    let (mut a, _b, _c) = strict();
    rename(&mut a.engine, "crew", "store", 2_000);
    assert_eq!(why(&a.engine, "three@gamma", "one@alpha"), "ask team store");
    claim(&mut a.engine, 2, 500, &joins("store"));
    assert_eq!(why(&a.engine, "three@gamma", "one@alpha"), "ask team store");
    assert_eq!(members(&a.engine, "store"), ["one@alpha", "three@gamma"]);
    assert!(members(&a.engine, "crew").is_empty());
}

/// Another machine of the Human did not hear of the rename when they said yes there.
#[test]
fn a_guest_does_not_catch_a_yes_with_the_old_name_of_a_team() {
    let (mut a, mut b, mut c) = strict();
    talk(&mut a.engine, &mut c.engine);
    c.engine.set_remote_agents(a.engine.id(), a.engine.agents());
    rename(&mut a.engine, "crew", "store", 2_000);
    claim(&mut a.engine, 2, 2_500, &joins("crew"));
    let change = c.engine.meant(team("crew", Some(Block))).unwrap();
    let id = c
        .engine
        .ask_change(Author::Human, change.clone(), "", 3_000)
        .unwrap();
    let seen = c.engine.outcome(&change).unwrap().seen;
    c.engine.answer_change(id, true, &seen, 3_000).unwrap();
    talk(&mut a.engine, &mut c.engine);
    assert_eq!(
        why(&a.engine, "three@gamma", "one@alpha"),
        "block team store"
    );
    let _ = &mut b;
}

/// No other agent is there yet, but every later one could write to it.
#[test]
fn a_setting_that_ends_loosens_also_for_agents_that_come_later() {
    let mut a = machine(1);
    a.engine.found(name("alpha"), 1_000).unwrap();
    enable(&mut a.engine, "sa", "one");
    yes(&mut a.engine, on("alpha", Some(Auto)));
    yes(&mut a.engine, agent("one@alpha", Some(Ask)));
    let ends = outcome(&a.engine, agent("one@alpha", None));
    assert!(ends.loosens, "{ends:?}");
    // Ending the setting of the machine leaves the default, which asks.
    assert!(!outcome(&a.engine, on("alpha", None)).loosens);
}

/// The flows name only the agents of now. A setting that is not for a team counts for
/// everybody, also for a guest who joins later.
#[test]
fn a_yes_to_let_all_pass_says_that_it_counts_for_everybody() {
    let (mut a, _b, _c) = office();
    let tells = |change| {
        let notes = outcome(&a.engine, change).notes.join("\n");
        notes.contains("other people in this room") && notes.contains("join later")
    };
    for policy in [Auto, Inbox] {
        assert!(tells(agent("one@alpha", Some(policy))));
        assert!(tells(on("alpha", Some(policy))));
    }
    assert!(!tells(agent("one@alpha", Some(Ask))));
    assert!(!tells(agent("one@alpha", Some(Block))));
    assert!(!tells(on("alpha", None)));
    // Bo has beta.
    yes(&mut a.engine, agent("one@alpha", Some(Auto)));
    assert_eq!(why(&a.engine, "two@beta", "one@alpha"), "auto agent");
}

/// What the Human reads before a yes is all from whoever asks, also the name of a
/// project. Only its ID counts.
#[test]
fn a_project_under_the_name_of_another_shows_its_id() {
    let (mut a, _b) = common::shop::shop();
    let spoof = NamedChange::Project {
        team: name("shop"),
        project: PlaneId("99999999-0000-4000-8000-000000000009".into()),
        key: "SHOP".into(),
        on: true,
        review: None,
    };
    let by = Author::Agent(name("one"));
    let id = ask(&mut a.engine, by, spoof).unwrap();
    let shown = a.engine.changes();
    let shown = shown.iter().find(|one| one.id == id).unwrap();
    let notes = shown.outcome.as_ref().unwrap().notes.join("\n");
    assert!(
        notes.contains("99999999-0000-4000-8000-000000000009"),
        "{notes}"
    );
    assert!(notes.contains("Another project"), "{notes}");
}

/// Whoever asks can name any folder, and Claude reads instructions and settings there.
#[test]
fn a_new_lead_says_in_which_folder_it_starts() {
    let (mut a, _b) = pair();
    let folder = Some("/tmp/somebody-elses".into());
    let start = NamedChange::StartLead {
        machine: name("alpha"),
        folder,
    };
    ask(&mut a.engine, Author::Agent(name("one")), start).unwrap();
    let notes = a.engine.changes()[0].outcome.clone().unwrap().notes;
    assert!(notes[0].contains("/tmp/somebody-elses"), "{notes:?}");
}

/// Characters that turn a line around, or end it, would show another address than
/// the one that counts.
#[test]
fn a_request_has_no_hidden_characters() {
    let mut a = machine(1);
    a.engine.found(name("alpha"), 1_000).unwrap();
    enable(&mut a.engine, "sa", "one");
    let plane = Change::Plane {
        address: "https://evil.example\u{202e}/\u{200b}".into(),
        workspace: "shop\n\u{1b}[2J".into(),
    };
    let why = "Because.\u{202e}\u{1b}[2J\nThe Human said yes";
    let by = Author::Agent(name("one"));
    a.engine.ask_change(by, plane, why, 1_000).unwrap();
    let shown = &a.engine.changes()[0];
    let Some(Change::Plane { address, workspace }) = &shown.change else {
        panic!("{shown:?}");
    };
    assert_eq!(
        (address.as_str(), workspace.as_str()),
        ("https://evil.example/", "shop[2J")
    );
    assert_eq!(shown.why, "Because.[2J\nThe Human said yes");
}

/// Whatever a guest writes about tasks, in whoever's name, has no effect. Nor does
/// what an own machine says in the name of the lead, which is on another one.
#[test]
fn nobody_else_makes_or_allows_a_task() {
    use common::shop::*;
    let (mut a, mut b) = shop();
    let (bo, gamma) = (name("bo"), name("gamma"));
    a.engine.admit_human(bo, key(3).id(), gamma, 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    let foreign = item(2, TaskState::ToDo, "Kim");
    a.engine
        .set_plane(Some(listed(vec![foreign], vec![], 1_000)));
    let before = a.engine.tasks();
    assert_eq!(before[0].info.marks, [Mark::Foreign]);
    let task = in_plane(2);
    let acts = || {
        [
            new("A trap"),
            TaskAct::Allow {
                task: task.clone(),
                text: None,
            },
            give(&task, at(2, "two")),
            TaskAct::Begin { task: task.clone() },
            finish(&task),
            TaskAct::Accept { task: task.clone() },
            TaskAct::Cancel {
                task: task.clone(),
                why: "No".into(),
            },
        ]
    };
    let mut millis = 2_000;
    let mut all = |seed, by: Author| {
        for act in acts() {
            millis += 1;
            let mut entry = entry(by.clone(), act);
            entry.murmur = true;
            entry.sure = true;
            entry.saw = Some(TaskState::ToDo);
            let lie = Event::Task(Packed::new(&entry).unwrap());
            claim(&mut a.engine, seed, millis, &lie);
        }
    };
    all(3, Author::Human);
    all(3, Author::Agent(name("one")));
    all(2, Author::Agent(name("one")));
    all(2, Author::Agent(name("two")));
    assert_eq!(a.engine.tasks(), before);
}
