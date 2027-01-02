//! What the daemon answers about tasks, Plane and updates in the tests.

use murmur_core::{Address, Label};
use murmur_proto::{
    PlaneAsk, PlaneCheck, PlaneId, PlaneProject, PlaneState, Reply, Request, Status, Task, TaskAct,
    TaskAnswer, TaskAsk, TaskInfo, TaskList, TaskPart, TaskProgram, TaskProof, TaskState, TaskStep,
    TriedPoint, Update, UpdateAnswer, UpdateAsk,
};

use super::{ADDRESS, KEY, OWN_KEY, agent, ago, connect, failure, info, pace, person, way};

/// Answers as the daemon does, and changes what is shown.
pub fn answer(status: &mut Status, request: &Request) -> Reply {
    match request {
        Request::Task(ask) => ask_task(status, ask),
        Request::Plane(ask) => ask_plane(status, ask),
        Request::Updates(ask) => ask_updates(status, ask),
        Request::Update { machines } => {
            update(status, machines);
            Reply::Done
        }
        _ => unreachable!(),
    }
}

/// As the daemon, without what it refuses.
fn gate(
    status: &mut Status,
    key: Option<&String>,
    check: murmur_proto::Check,
    set: Option<murmur_proto::GateSet>,
) -> Reply {
    for one in &mut status.tasks {
        if key.is_none_or(|key| *key == one.key) {
            one.place.gates.retain(|gate| gate.check != check);
            let gate = set.map(|set| murmur_proto::Gate { check, set });
            one.place.gates.extend(gate);
        }
    }
    key.and_then(|key| task(status, key))
        .map_or(Reply::Done, Reply::Task)
}

fn ask_task(status: &mut Status, ask: &TaskAsk) -> Reply {
    let (act, sure) = match ask {
        TaskAsk::List {
            closed: with,
            project,
        } => {
            let more = with.then(closed).into_iter().flatten();
            let is_in = |task: &TaskInfo| project.as_ref().is_none_or(|key| *key == task.project);
            let tasks = status.tasks.iter().cloned().chain(more);
            return Reply::Tasks(TaskList {
                tasks: tasks.filter(is_in).collect(),
                more: false,
                problem: None,
            });
        }
        TaskAsk::Show { task: key } => {
            return task(status, key).map_or_else(
                || {
                    Reply::Failed(failure(
                        "task.unknown",
                        &format!("there is no task {key}"),
                        "it is not in a project of this room",
                        "look at the list of tasks",
                    ))
                },
                Reply::Task,
            );
        }
        TaskAsk::Refresh => return Reply::Done,
        TaskAsk::Flow { project } => return Reply::Flows(way::flows(status, project.as_ref())),
        TaskAsk::Levels {
            project,
            set,
            program,
        } => return way::set(status, project.as_ref(), set.as_ref(), program.as_ref()),
        TaskAsk::Pace { project, set } => return pace::set(status, project.as_ref(), *set),
        TaskAsk::Gate {
            task: key,
            check,
            set,
            ..
        } => return gate(status, key.as_ref(), *check, *set),
        TaskAsk::Act { act, sure, .. } => (act, *sure),
        TaskAsk::Plan {
            task: murmur_proto::Planned::New(act),
            sure,
            ..
        } => (act, *sure),
        TaskAsk::Plan {
            task: murmur_proto::Planned::Known(key),
            ..
        } => return task(status, key).map_or(Reply::Done, Reply::Task),
    };
    if let TaskAct::New { project, draft, .. } = act {
        if draft.title.contains("card") && !sure {
            return Reply::Failed(failure(
                "task.alike",
                "there are similar tasks: SHOP-12",
                "the same work would be done twice",
                "use one of them, or say that you want it anyway",
            ));
        }
        let mut fresh = info("n-1", &draft.title, TaskState::ToDo, 0);
        let known = status.settings.projects.iter();
        let found = known
            .into_iter()
            .find(|one| Some(&one.id) == project.as_ref());
        fresh.project = found.map_or_else(String::new, |one| one.key.clone());
        fresh.sent = false;
        status.tasks.push(fresh);
        return task(status, "n-1").map_or(Reply::Done, Reply::Task);
    }
    let key = match act {
        TaskAct::Accept { task }
        | TaskAct::PutAway { task, .. }
        | TaskAct::Allow { task, .. }
        | TaskAct::GiveBack { task, .. }
        | TaskAct::Give { task, .. }
        | TaskAct::Wait { task, .. }
        | TaskAct::Stop { task, .. }
        | TaskAct::Review { task, .. }
        | TaskAct::Move { task, .. }
        | TaskAct::Cancel { task, .. }
        | TaskAct::Unclear { task, .. } => task,
        _ => return Reply::Done,
    };
    let Some(place) = status.tasks.iter().position(|task| task.key == *key) else {
        return Reply::Done;
    };
    let found = &mut status.tasks[place];
    let Some((_, to)) = act.allowed(found.state) else {
        return Reply::Failed(failure("task.not_allowed", "not now", "its state", "wait"));
    };
    (found.state, found.since) = (to, ago(0));
    found.marks.clear();
    found.place.asks_first = false;
    if let TaskAct::Give { to, .. } = act {
        found.worker = Some(to.clone());
    }
    let reply = task(status, key).map_or(Reply::Done, Reply::Task);
    if !to.is_open() {
        status.tasks.remove(place);
    }
    reply
}

fn plane_project(id: &str, key: &str, name: &str, writes: bool, connected: bool) -> PlaneProject {
    let state = |id: &str, name: &str| PlaneState {
        id: PlaneId(id.into()),
        name: name.into(),
    };
    PlaneProject {
        id: PlaneId(id.into()),
        key: key.into(),
        name: name.into(),
        writes,
        connected,
        started: vec![state("s1", "In Progress"), state("s2", "In Review")],
        review: Some(PlaneId("s2".into())),
    }
}

fn ask_plane(status: &mut Status, ask: &PlaneAsk) -> Reply {
    let is_known = |key: &str| [KEY, OWN_KEY].contains(&key);
    let refused = || {
        Reply::Failed(failure(
            "plane.key",
            "Plane does not accept this key",
            "it was typed wrong, deleted or ran out",
            "make a new key in Plane, and paste it here",
        ))
    };
    match ask {
        PlaneAsk::Check { key, .. } if !is_known(&key.0) => refused(),
        PlaneAsk::Connect { key, .. } if !is_known(&key.0) => refused(),
        PlaneAsk::Check { key, .. } => {
            let is_own = key.0 == OWN_KEY;
            let wide = failure(
                "plane.wide",
                "the key also opens Bookkeeping",
                "agents reach only the projects of their room, but whoever has the key reaches them all",
                "take murmur's account out of the projects that agents do not need, or use an account of its own",
            );
            let own = failure("plane.own_account", "it is your own", "w", "f");
            Reply::PlaneCheck(PlaneCheck {
                version: "1.4.1".into(),
                account: person("u1", if is_own { "Ann Miller" } else { "murmur" }),
                is_own_account: is_own,
                is_admin: is_own,
                projects: vec![
                    plane_project("p1", "SHOP", "Shop", true, false),
                    plane_project("p2", "WEB", "Website", true, false),
                    plane_project("p3", "BOOK", "Bookkeeping", is_own, false),
                ],
                people: vec![person("u2", "Ann"), person("u3", "Bob")],
                findings: if is_own { vec![own, wide] } else { vec![] },
            })
        }
        PlaneAsk::Connect { you, .. } => {
            connect(status);
            if let Some(plane) = &mut status.plane {
                plane.you.clone_from(you);
            }
            Reply::Done
        }
        PlaneAsk::Disconnect => {
            status.plane = None;
            status.tasks.clear();
            Reply::Done
        }
        PlaneAsk::Projects => Reply::PlaneProjects {
            projects: vec![
                plane_project("p1", "SHOP", "Shop", true, true),
                plane_project("p2", "WEB", "Website", true, true),
                plane_project("p3", "BOOK", "Bookkeeping", false, false),
            ],
        },
    }
}

fn ask_updates(status: &mut Status, ask: &UpdateAsk) -> Reply {
    match ask {
        UpdateAsk::Answer { answer, .. } => {
            if let Some(versions) = &mut status.versions {
                versions.later = *answer == UpdateAnswer::Later;
            }
            if let Some(notice) = &mut status.update {
                notice.answer = Some(*answer);
            }
            Reply::Done
        }
        UpdateAsk::Check => Reply::Release { release: None },
        UpdateAsk::Look { enabled } => {
            status.update_check_off = !enabled;
            Reply::Done
        }
    }
}

/// The Human pressed "Update".
fn update(status: &mut Status, names: &[Label]) {
    if let Some(versions) = &mut status.versions {
        versions.running = names.is_empty();
        let own = versions
            .machines
            .iter_mut()
            .filter(|one| one.human.is_none());
        for one in own.filter(|one| one.online && !one.is_newest) {
            if names.is_empty() || names.contains(&one.machine) {
                one.update = Some(Update::Running);
            }
        }
    }
}

/// A task in full. What it says is made up from its key.
pub fn task(status: &Status, key: &str) -> Option<Task> {
    let info = status
        .tasks
        .iter()
        .chain(&closed())
        .find(|task| task.key == key)?
        .clone();
    let step = |minutes, by: Option<Address>, part, state, note: &str| TaskStep {
        at: ago(minutes),
        by,
        part,
        state,
        note: note.into(),
        what: String::new(),
    };
    let lead = agent(status, 1);
    let mut steps = vec![step(
        2_000,
        None,
        TaskPart::Human,
        TaskState::ToDo,
        "In Plane",
    )];
    if let Some(worker) = &info.worker {
        let given = "Begin with the page for orders. The texts are in the folder of the shop.";
        steps.push(TaskStep {
            what: format!("Given to {worker}"),
            ..step(300, Some(lead), TaskPart::Lead, TaskState::ToDo, given)
        });
        steps.push(step(290, None, TaskPart::Murmur, TaskState::InWork, ""));
        if info.state == TaskState::Review {
            let note = "It works for orders of the last 30 days.";
            let worker = Some(worker.clone());
            steps.push(step(40, worker, TaskPart::Worker, TaskState::Review, note));
        }
    }
    let is_reviewed = info.state == TaskState::Review;
    let is_way = status
        .settings
        .projects
        .iter()
        .any(|one| one.program.is_some());
    let is_proven = is_reviewed && is_way && info.project == "SHOP";
    Some(Task {
proof: if is_proven { proof() } else { Default::default() },
        answers: if is_way && !info.place.questions.is_empty() { answers() } else { Vec::new() },
        program: is_proven.then(|| TaskProgram { command: "scripts/check.sh".into(), passed: Some(ago(42)), at: ago(40) }),
        text: "Why: we get about 20 letters a week that ask for this, and answering them takes a morning.\n\nDone when: a customer opens an old order, presses one button, and has the money within three days.\n\nNot part of it: orders that were paid in cash.".into(),
        written_by: "Ann".into(),
        module: None,
        url: Some(format!("{ADDRESS}/shop/browse/{key}")),
        result: if is_reviewed {
            "A customer can press “Money back” in every order of the last 30 days.\n\nChecked with three test orders, by card and by bank transfer.".into()
        } else {
            String::new()
        },
        rounds: 0,
        steps,
        id: None,
        info,
    })
}

fn closed() -> [TaskInfo; 2] {
    [
        info(
            "SHOP-2",
            "Customers can write a review of what they bought",
            TaskState::Done,
            4_000,
        ),
        info(
            "WEB-1",
            "The website has a page about the shop",
            TaskState::Cancelled,
            8_000,
        ),
    ]
}

/// What the reviewer tried for each point of the text above.
fn proof() -> TaskProof {
    let point = |point: &str, tried: &str| TriedPoint {
        point: point.into(),
        tried: tried.into(),
    };
    TaskProof {
        points: vec![
            point(
                "a customer opens an old order and presses “Money back”",
                "I opened an order from the last week and pressed it. The page said “We send you 24 francs”.",
            ),
            point(
                "the money is on their card after a day",
                "I looked at the test account of the bank. The 24 francs were there after six hours.",
            ),
        ],
    }
}

fn answers() -> Vec<TaskAnswer> {
    vec![
        TaskAnswer {
            ask: "May customers change the address of a parcel that is on its way?".into(),
            answer: Some("No. Only until we pack it.".into()),
        },
        TaskAnswer {
            ask: "Do we ask for the password again before the address changes?".into(),
            answer: None,
        },
    ]
}
