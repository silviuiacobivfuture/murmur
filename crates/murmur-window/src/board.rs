//! What is known of tasks beyond the status, and what the Human chose there. It
//! belongs to one room, like Plane, where the tasks are kept.

use std::collections::{HashMap, HashSet};

use murmur_core::Label;
use murmur_proto::{
    Failure, Mark, PlaneAsk, Reply, Request, Task, TaskAsk, TaskInfo, TaskState, TeamInfo,
};

use crate::{
    app::{App, View},
    icons,
    setup::{Setup, Wish},
    text,
};

/// Why a task does not go on.
pub struct Marked {
    pub glyph: &'static str,
    pub word: String,
    pub about: String,
    /// Only the Human can do something about it.
    pub is_yours: bool,
}

struct Kind {
    fits: fn(&Mark) -> bool,
    glyph: &'static str,
    word: &'static str,
    about: &'static str,
    is_yours: bool,
}

const fn kind(
    fits: fn(&Mark) -> bool,
    glyph: &'static str,
    word: &'static str,
    about: &'static str,
    is_yours: bool,
) -> Kind {
    Kind {
        fits,
        glyph,
        word,
        about,
        is_yours,
    }
}

/// By what matters most, as on the page.
const MARKS: [Kind; 12] = [
    kind(
        |mark| matches!(mark, Mark::Refused { yours: true, .. }),
        icons::WARNING,
        "Refused by Plane",
        "Try it again, or put this away.",
        true,
    ),
    kind(
        |mark| matches!(mark, Mark::NeedsFinish),
        icons::BELL_RINGING,
        "Ready for you",
        "The work is done. Only you can finish it now.",
        true,
    ),
    kind(
        |mark| matches!(mark, Mark::Rewritten),
        icons::BELL_RINGING,
        "Changed after your yes",
        "Somebody else changed this in Plane after you allowed it. No agent goes on with it \
         before you allow it again.",
        true,
    ),
    kind(
        |mark| matches!(mark, Mark::Foreign),
        icons::BELL_RINGING,
        "Written by somebody else",
        "Somebody else wrote this in Plane. No agent begins it before you allow it.",
        true,
    ),
    kind(
        |mark| matches!(mark, Mark::AsksYou),
        icons::BELL_RINGING,
        "Asks you",
        "Its agent asked you something and waits for your answer.",
        true,
    ),
    kind(
        |mark| matches!(mark, Mark::NeedsYes),
        icons::BELL_RINGING,
        "Needs your yes",
        "The message with this task waits until you allow it.",
        true,
    ),
    kind(
        |mark| matches!(mark, Mark::Error { .. }),
        icons::WARNING,
        "Stopped by an error",
        "Claude stopped with an error. Write to its agent to go on.",
        false,
    ),
    kind(
        |mark| matches!(mark, Mark::Interrupted),
        icons::WARNING,
        "Interrupted",
        "Its agent was interrupted. Write to it to go on.",
        false,
    ),
    kind(
        |mark| matches!(mark, Mark::Silent),
        icons::WARNING,
        "No news",
        "Its agent stopped working and said nothing about this task. Ask it how far it is.",
        false,
    ),
    kind(
        |mark| matches!(mark, Mark::AgentAway),
        icons::WIFI_SLASH,
        "Agent away",
        "Its agent cannot be reached now. It goes on when that is back.",
        false,
    ),
    kind(
        |mark| matches!(mark, Mark::Waits { .. }),
        icons::CLOCK,
        "Waits",
        "Something else has to happen first.",
        false,
    ),
    kind(
        |mark| matches!(mark, Mark::Refused { .. }),
        icons::WARNING,
        "Refused by Plane",
        "Try it again, or put this away.",
        false,
    ),
];

/// The mark of a task that counts most.
pub fn main_mark(task: &TaskInfo) -> Option<&Mark> {
    MARKS
        .iter()
        .find_map(|kind| task.marks.iter().find(|mark| (kind.fits)(mark)))
}

pub fn marked(task: &TaskInfo) -> Option<Marked> {
    let mark = main_mark(task)?;
    let kind = MARKS.iter().find(|kind| (kind.fits)(mark))?;
    let (word, more) = match mark {
        Mark::Waits { what } => (format!("Waits: {}", text::one_line(what, 80)), what.trim()),
        Mark::Error { kind: error } => (kind.word.to_owned(), error.trim()),
        _ => (kind.word.to_owned(), ""),
    };
    let about = match mark {
        // It comes as sentences, and what to do follows them.
        Mark::Refused { what, .. } => format!("{} {}", text::clean(what), kind.about),
        _ => format!("{} {}", kind.about, text::clean(more)),
    };
    Some(Marked {
        glyph: kind.glyph,
        word,
        about: about.trim().to_owned(),
        is_yours: kind.is_yours,
    })
}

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

enum Asked {
    /// The task with this key.
    Task(String),
    Closed,
    Plane(Wish),
}

/// Finished tasks, with what is wrong with the list.
pub type Closed = (Vec<TaskInfo>, Option<Failure>);

#[derive(Default)]
pub struct Board {
    room: Option<String>,
    pub team: Option<Label>,
    pub listed: Listed,
    pub closed: Option<Closed>,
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

    /// The teams that work with tasks.
    pub(crate) fn task_teams(&self) -> Vec<TeamInfo> {
        let teams = self.model.status.iter().flat_map(|status| &status.teams);
        let has_tasks = |team: &&TeamInfo| team.settings.as_ref().is_some_and(|s| s.tasks);
        teams.filter(has_tasks).cloned().collect()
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

    pub(crate) fn read_closed(&mut self) {
        let ask = TaskAsk::List {
            team: None,
            closed: true,
        };
        if let Some(id) = self.link.ask(Request::Task(ask)) {
            self.board.asked.insert(id, Asked::Closed);
        }
    }

    /// Asks about Plane. The request holds the key, so it is kept nowhere.
    pub(crate) fn ask_plane(&mut self, wish: Wish, ask: PlaneAsk) {
        self.board.setup.failure = None;
        match self.link.ask(Request::Plane(ask)) {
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
                if board.setup.answered(wish, result) {
                    self.notices.done("Plane is connected".into(), None);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
