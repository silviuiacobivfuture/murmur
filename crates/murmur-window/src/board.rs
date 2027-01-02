//! What is known of tasks beyond the status, and what the Human chose there. It
//! belongs to one room, like Plane, where the tasks are kept.

mod marks;

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use murmur_core::Label;
use murmur_proto::{
    ControlAsk, ControlReply, Failure, MachineInfo, PlaneAsk, ProjectInfo, Reply, Request, RoomAsk,
    Sender, ShownNotes, Task, TaskAsk, TaskInfo, TaskState,
};

pub use self::marks::{Marked, Why, marked, marks, refusal, why_risky};
use crate::{
    app::{App, View},
    flow::Flows,
    setup::{Setup, Wish},
    views::way::Lifted,
};

/// The parts of the list, in their order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Yours,
    Stuck,
    Of(TaskState),
}

impl Group {
    pub const ALL: [Self; 8] = [
        Self::Yours,
        Self::Stuck,
        Self::Of(TaskState::Review),
        Self::Of(TaskState::InWork),
        Self::Of(TaskState::ToDo),
        Self::Of(TaskState::Later),
        Self::Of(TaskState::Done),
        Self::Of(TaskState::Cancelled),
    ];

    pub fn of(task: &TaskInfo) -> Self {
        match marked(task) {
            Some(mark) if mark.is_yours => Self::Yours,
            Some(_) => Self::Stuck,
            None => Self::Of(task.state),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Yours => "Needs you",
            Self::Stuck => "Does not go on",
            Self::Of(state) => state.word(),
        }
    }
}

/// What needs the Human first, then what does not go on.
pub fn by_group(tasks: &[TaskInfo]) -> Vec<(Group, Vec<TaskInfo>)> {
    let of = |group| {
        let found = tasks.iter().filter(move |task| Group::of(task) == group);
        (group, found.cloned().collect::<Vec<_>>())
    };
    let all = Group::ALL.into_iter().map(of);
    all.filter(|(_, found)| !found.is_empty()).collect()
}

/// Which tasks are listed.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Listed {
    #[default]
    Open,
    Only(Group),
    Closed,
}

/// What the daemon was asked for the board.
pub(crate) enum Asked {
    /// The task with this key.
    Task(String),
    Closed,
    /// What the leads wrote down.
    LeadNotes,
    Plane(Wish),
    /// The way of work of all projects.
    Flows,
}

/// What the page of one project shows.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Part {
    #[default]
    Way,
    List,
    Checks,
}

/// Finished tasks, with what is wrong with the list.
pub type Closed = (Vec<TaskInfo>, Option<Failure>);

#[derive(Default)]
pub struct Board {
    room: Option<String>,
    /// The key of the project whose tasks are listed. `None` for all.
    pub project: Option<String>,
    pub part: Part,
    pub flows: Flows,
    /// The lists that show all, by the project and their name.
    pub whole: HashSet<(String, &'static str)>,
    pub lifted: Option<Lifted>,
    /// The key of the task on the way that has the focus.
    pub marked: Option<String>,
    pub listed: Listed,
    pub closed: Option<Closed>,
    /// The proposal that is being refused, and why.
    pub refusing: Option<(String, String)>,
    pub lead_notes: Option<Result<Vec<ShownNotes>, Failure>>,
    /// The task that is open.
    pub key: Option<String>,
    pub task: Option<Task>,
    pub failure: Option<Failure>,
    /// What was known of the task when it was read last.
    sign: Option<(String, Option<TaskInfo>)>,
    asked: HashMap<u64, Asked>,
    pub setup: Setup,
    /// Different versions that were put off are shown in full.
    pub shows_versions: bool,
    /// Machines whose Human was asked here, and for which version.
    pub asked_owners: HashSet<(Label, String)>,
}

impl Board {
    pub(crate) fn is_asked(&self, what: impl Fn(&Asked) -> bool) -> bool {
        self.asked.values().any(what)
    }

    pub(crate) fn asked(&mut self, id: u64, what: Asked) {
        self.asked.insert(id, what);
    }
}

impl App {
    /// Follows the room that is shown. What belongs to another one is forgotten,
    /// and nothing secret stays once the view of Plane is left.
    pub(crate) fn tend_board(&mut self) {
        if self.board.room != self.room {
            self.board = Board {
                room: self.room.clone(),
                ..Board::default()
            };
        }
        if self.view != View::Plane {
            self.board.setup.leave();
        }
    }

    pub(crate) fn tasks(&self) -> &[TaskInfo] {
        let status = self.model.status.as_deref();
        status.map_or(&[], |status| &status.tasks)
    }

    /// The projects that the agents of the room work in, if tasks are on.
    pub(crate) fn task_projects(&self) -> &[ProjectInfo] {
        let settings = self.model.settings().filter(|settings| settings.tasks);
        settings.map_or(&[], |settings| &settings.projects)
    }

    pub(crate) fn open_task(&mut self, ctx: &eframe::egui::Context, room: &str, key: &str) {
        if self.cannot_go(room).is_some() {
            return;
        }
        if !self.is_here(room) {
            self.switch(ctx, room);
        }
        self.tend_board();
        let board = &mut self.board;
        (board.key, board.task) = (Some(key.to_owned()), None);
        (board.sign, board.failure) = (None, None);
        self.overlay = None;
        self.go(View::Task);
    }

    /// Reads the open task again whenever something about it changed.
    pub(crate) fn read_task(&mut self, key: &str) {
        let known = self.tasks().iter().find(|task| task.key == key).cloned();
        let sign = Some((key.to_owned(), known));
        let is_task = |asked: &Asked| matches!(asked, Asked::Task(_));
        if self.board.sign == sign
            || !self.model.is_online()
            || self.board.asked.values().any(is_task)
        {
            return;
        }
        let ask = TaskAsk::Show {
            task: key.to_owned(),
        };
        if let Some(id) = self.link.ask(Request::Task(ask)) {
            self.board.asked.insert(id, Asked::Task(key.to_owned()));
            self.board.sign = sign;
        }
    }

    /// The page of one project.
    pub(crate) fn show_project(&mut self, key: &str, part: Part) {
        self.tend_board();
        self.board.project = Some(key.to_owned());
        (self.board.part, self.board.listed) = (part, Listed::Open);
        self.overlay = None;
        self.go(View::Tasks);
    }

    pub(crate) fn read_closed(&mut self) {
        let ask = TaskAsk::List {
            project: None,
            closed: true,
        };
        if let Some(id) = self.link.ask(Request::Task(ask)) {
            self.board.asked.insert(id, Asked::Closed);
        }
    }

    pub(crate) fn read_lead_notes(&mut self) {
        let ask = RoomAsk::LeadNotes {
            from: Sender::User,
            text: None,
        };
        if let Some(id) = self.link.ask(Request::Room(ask)) {
            self.board.asked.insert(id, Asked::LeadNotes);
        }
    }

    /// Leads through the steps for a key of Plane that a machine gets.
    pub(crate) fn give_plane_key(&mut self, machine: &MachineInfo) {
        let plane = self.model.status.as_ref().and_then(|now| now.plane.clone());
        let on = (!machine.is_this).then(|| machine.name.clone());
        self.go(View::Plane);
        self.board.setup = Setup::for_machine(on, plane.as_ref());
    }

    /// Asks about Plane. The request holds the key, so it is kept nowhere.
    pub(crate) fn ask_plane(&mut self, wish: Wish, ask: PlaneAsk) {
        self.board.setup.failure = None;
        let request = match self.board.setup.on.clone() {
            Some(machine) => Request::Control(ControlAsk::Do {
                machine,
                room: None,
                change: Box::new(Request::Plane(ask)),
                sure: false,
                password: None,
            }),
            None => Request::Plane(ask),
        };
        match self.link.ask(request) {
            Some(id) => {
                self.board.asked.insert(id, Asked::Plane(wish));
                self.board.setup.busy = Some(wish);
            }
            None => {
                self.board.setup.failure = Some(Failure {
                    code: "window.busy".into(),
                    message: "too many requests are waiting".into(),
                    why: "the murmur daemon is answering slowly".into(),
                    fix: "wait a moment and try again; if it repeats, run `murmur doctor`".into(),
                });
            }
        }
    }

    /// Returns the answer if it belongs to somebody else.
    pub(crate) fn board_answered(
        &mut self,
        id: u64,
        result: Result<Reply, Failure>,
    ) -> Option<Result<Reply, Failure>> {
        let Some(asked) = self.board.asked.remove(&id) else {
            return Some(result);
        };
        let board = &mut self.board;
        match (asked, result) {
            (Asked::Task(key), result) if board.key.as_ref() == Some(&key) => match result {
                Ok(Reply::Task(task)) => {
                    // Plane gave it another name since.
                    board.key = Some(task.info.key.clone());
                    (board.task, board.failure) = (Some(task), None);
                }
                Ok(_) => {}
                Err(failure) => board.failure = Some(failure),
            },
            (Asked::Task(_), _) => {}
            (Asked::Flows, Ok(Reply::Flows(flows))) => {
                (board.flows.known, board.flows.failure) = (Some(Arc::new(flows)), None);
            }
            (Asked::Flows, Ok(_)) => {}
            (Asked::Flows, Err(failure)) => board.flows.failure = Some(failure),
            (Asked::LeadNotes, Ok(Reply::LeadNotes { notes })) => {
                board.lead_notes = Some(Ok(notes));
            }
            (Asked::LeadNotes, Ok(_)) => {}
            (Asked::LeadNotes, Err(failure)) => board.lead_notes = Some(Err(failure)),
            (Asked::Closed, Ok(Reply::Tasks(list))) => {
                let closed = list.tasks.into_iter().filter(|task| !task.state.is_open());
                board.closed = Some((closed.collect(), list.problem));
            }
            (Asked::Closed, Ok(_)) => board.closed = Some((Vec::new(), None)),
            (Asked::Closed, Err(failure)) => board.closed = Some((Vec::new(), Some(failure))),
            (Asked::Plane(wish), result) => {
                if matches!(&result, Err(failure) if failure.code == crate::control::LOCKED) {
                    self.model.unlocked = false;
                }
                let on = board.setup.on.clone();
                // What another machine did is inside its answer.
                let result = result.map(|reply| match reply {
                    Reply::Control(ControlReply::Done { answer }) => *answer,
                    reply => reply,
                });
                if board.setup.answered(wish, result) {
                    let done = on.as_ref().map(|on| format!("{on} has the key of Plane"));
                    let done = done.unwrap_or_else(|| "Plane is connected".into());
                    self.notices.done(done, None);
                    if on.is_some() && self.view == View::Plane {
                        self.go_back();
                    }
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
