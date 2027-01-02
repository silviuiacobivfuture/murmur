use murmur_core::{Label, MachineId, Policy, PolicySource, Resolved};
use murmur_proto::{
    AgentInfo, AgentStatus, Author, MachineInfo, Mark, PlaneId, ProjectInfo, Written,
};

use super::*;

/// The longest name there can be.
fn long(place: usize) -> Label {
    format!("{place:0>63}").parse().unwrap()
}

fn written(text: String, by: Option<Author>) -> Written {
    Written {
        text,
        by,
        machine: Some(long(0)),
        ..Written::default()
    }
}

/// As much of everything as murmur allows, with letters of several bytes.
fn full(is_lead: bool) -> (Status, Address) {
    let address = |agent: usize, machine: usize| Address {
        agent: long(agent),
        machine: long(machine),
    };
    let me = address(0, 0);
    let agent = |name| AgentInfo {
        name,
        title: String::new(),
        status: AgentStatus::Offline,
        policy: Resolved {
            policy: Policy::Ask,
            source: PolicySource::Default,
        },
        folder: String::new(),
        activity: String::new(),
        since: 0,
        joined: 0,
        hue: None,
    };
    let machine = |place: usize| MachineInfo {
        id: MachineId([u8::try_from(place).unwrap(); 32]),
        name: long(place),
        is_this: place == 0,
        online: false,
        round_trip_micros: None,
        queued: 0,
        agents: (0..20).map(|one| agent(long(one))).collect(),
        facts: None,
        human: Some(long(place)),
        is_foreign: place > 0,
    };
    let by = Some(Author::Agent(long(1)));
    let key = "K".repeat(300);
    let settings = RoomSettings {
        purpose: written("ș".repeat(500), by.clone()),
        done: written("ă\n".repeat(500), by.clone()),
        rules: written("€ ".repeat(2_000), by),
        agents: vec![Work {
            agent: me.clone(),
            roles: WorkRole::ALL.to_vec(),
            project: Some(key.clone()),
            counts: true,
        }],
        projects: (0..10)
            .map(|place| ProjectInfo {
                missing: Vec::new(),
                off: Vec::new(),
                program: None,
                level: murmur_proto::Level::default(),
                id: PlaneId(place.to_string()),
                key: key.clone(),
                name: key.clone(),
                review: None,
                open: 9,
            })
            .collect(),
        lacks: vec![Lack::Lead, Lack::Worker],
        paces: vec![murmur_proto::ProjectPace {
            project: key.clone(),
            phase: murmur_proto::WorkPhase::Test,
            ..Default::default()
        }],
        finisher: Finisher::Human,
        tasks: true,
        ..RoomSettings::default()
    };
    let task = |_| TaskInfo {
        key: key.clone(),
        title: "€".repeat(500),
        project: key.clone(),
        state: TaskState::InWork,
        marks: vec![
            Mark::Waits {
                what: "€".repeat(2_000)
            };
            9
        ],
        worker: Some(me.clone()),
        reviewer: Some(address(1, 1)),
        since: 0,
        sent: true,
        seen: String::new(),
        place: Default::default(),
    };
    let lead = if is_lead { me.clone() } else { address(9, 9) };
    let status = Status {
        room: Some(long(0)),
        machines: (0..20).map(machine).collect(),
        settings,
        tasks: (0..500).map(task).collect(),
        lead: Some(lead),
        ..Status::default()
    };
    (status, me)
}

fn text_of(status: &Status, me: &Address, key: &str) -> Option<String> {
    let mut parts = parts(status, me).into_iter();
    parts.find(|part| part.key == key).map(|part| part.text)
}

#[test]
fn the_limits_hold_whatever_is_in_a_room() {
    for is_lead in [false, true] {
        let (status, me) = full(is_lead);
        let parts = parts(&status, &me);
        let bytes = |key: &str| text_of(&status, &me, key).unwrap().len();
        assert!(bytes("tasks") <= TASKS + 40, "{}", bytes("tasks"));
        assert!(bytes("steps") <= 2_800, "{}", bytes("steps"));
        assert!(bytes("work") <= 700, "{}", bytes("work"));
        // With the greeting, a hook has 10,000 characters.
        let all: usize = parts.iter().map(|part| part.text.len() + 1).sum();
        assert!(all <= 5_100, "{all}");
        for part in &parts {
            let opened = part.text.matches("<murmur-").count();
            assert_eq!(opened, part.text.matches("\n</murmur-").count());
        }
    }
}

/// A room as most are: short names and texts, and one project.
fn usual(roles: &[WorkRole], is_lead: bool) -> (Status, Address) {
    let me: Address = "api@desk".parse().unwrap();
    let mut status = full(false).0;
    status.room = "home".parse().ok();
    status.lead = match is_lead {
        true => Some(me.clone()),
        false => "web@laptop".parse().ok(),
    };
    status.tasks.clear();
    let settings = &mut status.settings;
    settings.purpose.text = "Customers find and buy shoes without help.".into();
    settings.done.text = "It was tried by hand on a phone, and the reviewer agreed.".into();
    settings.rules.text = "- Ask before you change prices\n- One branch for each task".into();
    settings.agents[0] = Work {
        agent: me.clone(),
        roles: roles.to_vec(),
        project: Some("SHOP".into()),
        counts: true,
    };
    settings.projects.truncate(1);
    settings.projects[0].key = "SHOP".into();
    settings.lacks.clear();
    settings.finisher = Finisher::Reviewer;
    settings.language = murmur_proto::Language::Romanian;
    (status, me)
}

#[test]
fn a_usual_agent_reads_little() {
    let (status, me) = usual(&[WorkRole::Worker], false);
    let all: usize = parts(&status, &me).iter().map(|part| part.text.len()).sum();
    assert!(all < 1_800, "{all}");
}

#[test]
fn an_agent_knows_its_one_project_and_how_tasks_go() {
    let (mut status, me) = usual(&[WorkRole::Worker], false);
    let work = text_of(&status, &me, "work").unwrap();
    assert_eq!(
        work,
        "Your roles: worker. Your project: SHOP. You have no other one. Tasks are on: written in \
         Română, and finished by the reviewer."
    );
    status.settings.lacks = vec![Lack::Lead];
    status.settings.finisher = Finisher::Human;
    let work = text_of(&status, &me, "work").unwrap();
    assert!(work.contains("finished by the Human"), "{work}");
    assert!(work.contains("not ready: it has no lead"), "{work}");

    // Without a project no task reaches it, whatever its role is.
    status.settings.agents[0].project = None;
    let work = text_of(&status, &me, "work").unwrap();
    assert!(work.contains("You have no project"), "{work}");
    assert_eq!(text_of(&status, &me, "steps"), None);
    // An agent of another Human gets neither roles nor projects.
    status.settings.agents.clear();
    assert_eq!(text_of(&status, &me, "work"), None);
}

#[test]
fn each_role_is_told_its_own_steps() {
    let (status, me) = usual(&[WorkRole::Worker], false);
    let worker = text_of(&status, &me, "steps").unwrap();
    assert!(worker.contains("As a worker") && !worker.contains("As a reviewer"));
    assert!(!worker.contains("You lead"), "{worker}");

    // The lead needs no project and no role.
    let (mut status, me) = usual(&[], true);
    status.settings.agents[0].project = None;
    let lead = text_of(&status, &me, "steps").unwrap();
    assert!(lead.contains("You lead") && !lead.contains("As a worker"));
    let work = text_of(&status, &me, "work").unwrap();
    assert!(work.contains("Projects here: SHOP."), "{work}");

    let (mut status, me) = usual(&[WorkRole::Reviewer], false);
    let reviewer = text_of(&status, &me, "steps").unwrap();
    assert!(reviewer.contains(ACCEPT), "{reviewer}");
    // It accepts with a proof, and the Human finishes the task.
    status.settings.finisher = Finisher::Human;
    let reviewer = text_of(&status, &me, "steps").unwrap();
    assert!(!reviewer.contains(ACCEPT) && reviewer.contains(LEAVE));
}

#[test]
fn tasks_off_ask_nothing_of_anybody() {
    let (mut status, me) = full(true);
    status.settings.tasks = false;
    assert_eq!(text_of(&status, &me, "steps"), None);
    assert!(
        text_of(&status, &me, "work")
            .unwrap()
            .contains("Tasks are off.")
    );
}

/// Whoever answers a task with a message as well wakes others for nothing.
#[test]
fn whoever_has_a_task_knows_how_to_answer_it() {
    let (mut status, me) = full(true);
    status.tasks.truncate(1);
    assert!(tasks(&status, &me).unwrap().ends_with(ANSWER));
    // The lead only looks after this one.
    status.tasks[0].worker = status.tasks[0].reviewer.clone();
    let told = tasks(&status, &me).unwrap();
    assert!(!told.contains(ANSWER), "{told}");
}

fn level(status: &mut Status, level: murmur_proto::Level) {
    status.settings.projects[0].level = level;
}

/// The Human turned the checks off, so that agents work as if there were no tasks.
#[test]
fn where_checks_are_off_an_agent_reads_nothing_of_tasks() {
    use murmur_proto::{Level, Preset};
    let (mut status, me) = usual(&[WorkRole::Worker, WorkRole::Reviewer], false);
    status.tasks = full(false).0.tasks;
    for task in &mut status.tasks {
        task.worker = Some(me.clone());
        task.project = "SHOP".into();
        task.marks.clear();
    }
    assert!(text_of(&status, &me, "tasks").is_some());
    assert!(crate::task_hook::reminder(&status, &me).is_some());
    level(&mut status, Level::of(Preset::Off));
    assert_eq!(
        text_of(&status, &me, "work").unwrap(),
        "Your project: SHOP."
    );
    let all: Vec<_> = parts(&status, &me)
        .into_iter()
        .map(|part| part.key)
        .collect();
    assert_eq!(all, ["you", "work"]);
    assert_eq!(crate::task_hook::reminder(&status, &me), None);

    // The lead of only such projects neither.
    status.lead = Some(me.clone());
    let all: String = parts(&status, &me)
        .into_iter()
        .map(|part| part.text)
        .collect();
    assert!(!all.contains("task_") && !all.contains("asdlc"), "{all}");
    assert!(!all.contains("Tasks are"), "{all}");
    // With another project it is told where not to make any.
    let mut other = status.settings.projects[0].clone();
    (other.key, other.level) = ("PAY".into(), Level::of(Preset::Normal));
    status.settings.projects.push(other);
    let work = text_of(&status, &me, "work").unwrap();
    assert!(work.contains("In SHOP agents work without tasks"), "{work}");
    assert!(text_of(&status, &me, "steps").unwrap().contains("You lead"));
}

/// It stops after its turn, so murmur does not send it back to work.
#[test]
fn an_agent_at_its_limit_is_not_reminded() {
    use murmur_proto::{AtLimit, LimitFacts, LimitKind};
    let (mut status, me) = usual(&[WorkRole::Worker], false);
    status.tasks = full(false).0.tasks;
    for task in &mut status.tasks {
        task.worker = Some(me.clone());
        task.project = "SHOP".into();
        task.marks.clear();
    }
    assert!(crate::task_hook::reminder(&status, &me).is_some());
    for (limit, is_reminded) in [
        (LimitKind::Minutes, false),
        (LimitKind::Week, false),
        // This one works already, so it has its place.
        (LimitKind::AtOnce, true),
    ] {
        let facts = LimitFacts {
            reached: Some(AtLimit {
                agent: me.agent.clone(),
                limit,
                most: 1,
                used: 1,
                since: 1,
                until: None,
                works: true,
                waits: 0,
            }),
            ..LimitFacts::default()
        };
        let mut machines = status.machines.iter_mut();
        let machine = machines.find(|one| one.name == me.machine).unwrap();
        let all = &mut machine.facts.get_or_insert_default().limits;
        all.insert(me.agent.clone(), facts);
        let reminder = crate::task_hook::reminder(&status, &me);
        assert_eq!(reminder.is_some(), is_reminded, "{limit:?}");
    }
}

#[test]
fn a_reviewer_has_no_part_where_nobody_reviews() {
    use murmur_proto::Level;
    let (mut status, me) = usual(&[WorkRole::Reviewer], false);
    level(&mut status, Level::default().with(Check::Review, false));
    assert_eq!(text_of(&status, &me, "steps"), None);
    let work = text_of(&status, &me, "work").unwrap();
    assert!(work.contains("finished by its worker"), "{work}");
    level(&mut status, Level::default().with(Check::YouFinish, true));
    let steps = text_of(&status, &me, "steps").unwrap();
    assert!(steps.contains(LEAVE), "{steps}");
}
