//! Plays Plane, and the machine that asks it: carries out what the log has, and
//! tells both machines what is there.

use std::sync::{Arc, Mutex};

use murmur_engine::{Engine, task_text};
use murmur_proto::{
    Author, EntryId, Failure, Mark, PlaneId, PlaneInfo, PlanePerson, SharedTasks, Task, TaskAct,
    TaskId, TaskInfo, TaskState,
};
use tokio::{task::JoinHandle, time::sleep};

use super::{Machine, project};
use crate::{
    DaemonError,
    hub::{Hub, now},
};

pub(super) struct FalsePlane {
    pub(super) tasks: Arc<Mutex<Vec<Task>>>,
    /// Why it does not take the next act.
    refuses: Arc<Mutex<Option<String>>>,
    /// Why it does not answer.
    fails: Arc<Mutex<Option<Failure>>>,
    running: JoinHandle<()>,
}

impl Drop for FalsePlane {
    fn drop(&mut self) {
        self.running.abort();
    }
}

impl FalsePlane {
    pub(super) fn start(a: &Machine, b: &Machine) -> Self {
        Self::on(a, b, Vec::new())
    }

    /// The same Plane, after one of the machines was started again.
    pub(super) fn again(self, a: &Machine, b: &Machine) -> Self {
        let tasks = self.tasks.lock().unwrap().clone();
        Self::on(a, b, tasks)
    }

    fn on(a: &Machine, b: &Machine, tasks: Vec<Task>) -> Self {
        let tasks = Arc::new(Mutex::new(tasks));
        let (hubs, all) = ([a.hub.clone(), b.hub.clone()], tasks.clone());
        let refuses = Arc::new(Mutex::new(None));
        let no = refuses.clone();
        let fails = Arc::new(Mutex::new(None));
        let failure = fails.clone();
        let running = tokio::spawn(async move {
            let mut last = None;
            loop {
                // One of the machines may have been stopped.
                _ = round(&hubs, &all, &no, &failure, &mut last);
                sleep(std::time::Duration::from_millis(20)).await;
            }
        });
        Self {
            tasks,
            refuses,
            fails,
            running,
        }
    }

    /// Nobody can reach it until `again`.
    pub(super) fn is_gone(&self) {
        self.running.abort();
    }

    /// It does not take the next thing that is done to a task.
    pub(super) fn refuse(&self, why: &str) {
        *self.refuses.lock().unwrap() = Some(why.into());
    }

    /// It does not answer any more. What was known of it stays.
    pub(super) fn fail(&self, failure: Failure) {
        *self.fails.lock().unwrap() = Some(failure);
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
        proof: Default::default(),
        program: None,
        answers: Vec::new(),
        info: TaskInfo {
            key: format!("SHOP-{number}"),
            title: title.into(),
            project: "SHOP".into(),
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
            place: Default::default(),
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

/// What was shared last.
type Last = (Vec<Task>, Vec<EntryId>, Option<Failure>);

fn round(
    hubs: &[Arc<Hub>; 2],
    all: &Mutex<Vec<Task>>,
    refuses: &Mutex<Option<String>>,
    fails: &Mutex<Option<Failure>>,
    last: &mut Option<Last>,
) -> Result<(), DaemonError> {
    let unsent = hubs[0].with(|active| Ok::<_, DaemonError>(active.engine.unsent()))?;
    let mut tasks = all.lock().unwrap();
    // One at a time, since a new task gets its ID with the first.
    if let Some((entry, act)) = unsent.into_iter().next() {
        let mut made = None;
        let mut refused = refuses.lock().unwrap().take();
        if refused.is_some() {
            // Nothing happens there.
        } else if let TaskAct::New { draft, .. } = &act.act {
            let mut task = item(tasks.len() + 1, &draft.title, "murmur");
            task.text = task_text(draft);
            made.clone_from(&task.id);
            tasks.push(task);
        } else {
            let id = act.act.task().cloned();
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
            key: None,
        };
        hubs[0].update(|engine| engine.act_alone(Author::Somebody, done, vec![], now()))?;
    }
    let seen = hubs[0].with(|active| Ok::<_, DaemonError>(seen(&active.engine)))?;
    let problem = fails.lock().unwrap().clone();
    let list = (tasks.clone(), seen, problem);
    // A machine that just started again can be without the list, since only a real Plane
    // has it stored there.
    let is_there = |hub: &Arc<Hub>| {
        let plane = hub.with(|active| Ok::<_, DaemonError>(active.engine.plane().is_some()));
        plane.unwrap_or(true)
    };
    if last.as_ref() == Some(&list) && hubs.iter().all(is_there) {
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
                problem: list.2.clone(),
                connection: None,
            },
            tasks: list.0.clone(),
            seen: list.1.clone(),
            lacks: vec![],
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
