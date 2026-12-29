//! Plays Plane, and the machine that asks it: carries out what the log has, and
//! tells both machines what is there.

use std::sync::{Arc, Mutex};

use murmur_engine::{Engine, task_text};
use murmur_proto::{
    Author, EntryId, Mark, PlaneId, PlaneInfo, PlanePerson, SharedTasks, Task, TaskAct, TaskId,
    TaskInfo, TaskState,
};
use tokio::{task::JoinHandle, time::sleep};

use super::{Machine, project};
use crate::{
    DaemonError,
    hub::{Hub, now},
};

pub(super) struct FalsePlane {
    pub(super) tasks: Arc<Mutex<Vec<Task>>>,
    running: JoinHandle<()>,
}

impl Drop for FalsePlane {
    fn drop(&mut self) {
        self.running.abort();
    }
}

impl FalsePlane {
    pub(super) fn start(a: &Machine, b: &Machine) -> Self {
        let tasks = Arc::new(Mutex::new(Vec::new()));
        let (hubs, all) = ([a.hub.clone(), b.hub.clone()], tasks.clone());
        let running = tokio::spawn(async move {
            let mut last = None;
            loop {
                // One of the machines may have been stopped.
                _ = round(&hubs, &all, &mut last);
                sleep(std::time::Duration::from_millis(20)).await;
            }
        });
        Self { tasks, running }
    }

    /// Somebody changes a task there.
    pub(super) fn change(&self, key: &str, change: impl FnOnce(&mut Task)) {
        let mut tasks = self.tasks.lock().unwrap();
        change(tasks.iter_mut().find(|task| task.info.key == key).unwrap());
    }

    /// Somebody writes a task there. Returns its key.
    pub(super) fn add(&self, title: &str, written_by: &str) -> String {
        let mut tasks = self.tasks.lock().unwrap();
        let task = item(tasks.len() + 1, title, written_by);
        let key = task.info.key.clone();
        tasks.push(task);
        key
    }
}

fn item(number: usize, title: &str, written_by: &str) -> Task {
    Task {
        info: TaskInfo {
            key: format!("SHOP-{number}"),
            title: title.into(),
            team: "shop".parse().unwrap(),
            state: TaskState::ToDo,
            // As the asker does it, by the author.
            marks: match written_by {
                "Sam" | "murmur" => vec![],
                _ => vec![Mark::Foreign],
            },
            worker: None,
            reviewer: None,
            since: now(),
            sent: true,
            seen: String::new(),
        },
        text: String::new(),
        written_by: written_by.into(),
        module: None,
        url: None,
        result: String::new(),
        rounds: 0,
        steps: vec![],
        id: Some(TaskId::Plane {
            project: project(),
            item: PlaneId(format!("22222222-0000-4000-8000-{number:012}")),
        }),
    }
}

fn person(name: &str) -> PlanePerson {
    PlanePerson {
        id: PlaneId(name.into()),
        name: name.into(),
    }
}

fn round(
    hubs: &[Arc<Hub>; 2],
    all: &Mutex<Vec<Task>>,
    last: &mut Option<(Vec<Task>, Vec<EntryId>)>,
) -> Result<(), DaemonError> {
    let unsent = hubs[0].with(|active| Ok::<_, DaemonError>(active.engine.unsent()))?;
    let mut tasks = all.lock().unwrap();
    // One at a time, since a new task gets its ID with the first.
    if let Some((entry, act)) = unsent.into_iter().next() {
        let mut made = None;
        let mut refused = None;
        if let TaskAct::New { draft, .. } = &act.act {
            let mut task = item(tasks.len() + 1, &draft.title, "murmur");
            task.text = task_text(draft);
            made.clone_from(&task.id);
            tasks.push(task);
        } else {
            let id = subject(&act.act);
            let task = tasks.iter_mut().find(|task| task.id == id).unwrap();
            let state = task.info.state;
            match act.act.allowed(state).filter(|_| act.saw == Some(state)) {
                Some((_, to)) => task.info.state = to,
                None => refused = Some("changed".to_owned()),
            }
            if let TaskAct::Edit { draft, .. } = &act.act {
                (task.info.title, task.text) = (draft.title.clone(), task_text(draft));
            }
        }
        let task = made;
        let done = TaskAct::Carried {
            entry,
            task,
            refused,
        };
        hubs[0].update(|engine| engine.act_alone(Author::Somebody, done, vec![], now()))?;
    }
    let seen = hubs[0].with(|active| Ok::<_, DaemonError>(seen(&active.engine)))?;
    let list = (tasks.clone(), seen);
    if last.as_ref() == Some(&list) {
        return Ok(());
    }
    for hub in hubs {
        let shared = SharedTasks {
            plane: PlaneInfo {
                address: "https://plane.example.com".into(),
                workspace: "shop".into(),
                account: person("murmur"),
                you: Some(person("Sam")),
                asker: Some("alpha".into()),
                keepers: vec![],
                at: Some(now()),
                unsent: 0,
                problem: None,
            },
            tasks: list.0.clone(),
            seen: list.1.clone(),
        };
        let set = |engine: &mut Engine| {
            engine.set_plane(Some(shared));
            Ok::<_, DaemonError>(())
        };
        _ = hub.update(set);
    }
    *last = Some(list);
    Ok(())
}

fn seen(engine: &Engine) -> Vec<EntryId> {
    let machines = engine.machines().into_iter();
    let last = |(author, _)| EntryId {
        author,
        sequence: engine.versions().seen(author),
    };
    machines.map(last).collect()
}

fn subject(act: &TaskAct) -> Option<TaskId> {
    // The engine names the task in each act that it hands out.
    let json = serde_json::to_value(act).unwrap();
    let task = json.as_object().unwrap().values();
    let mut found = task.filter_map(|value| {
        let inner = value.get("task").unwrap_or(value);
        serde_json::from_value(inner.clone()).ok()
    });
    found.next()
}
