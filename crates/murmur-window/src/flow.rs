//! The way of work of the projects, as the daemon tells it, and the words for it. They
//! are the same as in `page/flow` of the page.

use std::sync::Arc;

use murmur_proto::{
    Check, Failure, FlowTask, Preset, ProjectFlow, ProjectInfo, Request, Stage, Status, StuckWhy,
    TaskAsk, TaskFlows, TaskInfo, TaskState, Wanted,
};

use crate::{
    app::App,
    board::Asked,
    icons,
    look::Look,
    text::{self, plural},
    theme::Tone,
};

/// What was read last. It stays while it is read again.
#[derive(Default)]
pub struct Flows {
    pub known: Option<Arc<TaskFlows>>,
    pub failure: Option<Failure>,
    /// What was known when it was read, and in which ten minutes.
    sign: Option<(Arc<Status>, u64)>,
}

/// How long the picture is true while nothing changes, in milliseconds.
const LASTS: u64 = 600_000;

impl Flows {
    fn is_old(&self, status: &Arc<Status>) -> bool {
        let Some((before, at)) = &self.sign else {
            return true;
        };
        let is_same = |one: &Status, other: &Status| {
            one.tasks == other.tasks
                && one.settings.projects == other.settings.projects
                && one.settings.finisher == other.settings.finisher
                && one.lead == other.lead
        };
        *at != text::now() / LASTS || !(Arc::ptr_eq(before, status) || is_same(before, status))
    }

    pub fn read_again(&mut self) {
        self.sign = None;
    }
}

impl App {
    /// Reads the way of work if something about the tasks changed. Only what shows it
    /// calls this.
    pub(crate) fn read_flows(&mut self) {
        let Some(status) = self.model.status.clone() else {
            return;
        };
        let is_asked = self.board.is_asked(|asked| matches!(asked, Asked::Flows));
        if !self.model.is_online() || is_asked || !self.board.flows.is_old(&status) {
            return;
        }
        let ask = TaskAsk::Flow { project: None };
        if let Some(id) = self.link.ask(Request::Task(ask)) {
            self.board.asked(id, Asked::Flows);
            self.board.flows.sign = Some((status, text::now() / LASTS));
        }
    }

    pub(crate) fn project(&self, key: &str) -> Option<&ProjectInfo> {
        self.task_projects().iter().find(|one| one.key == key)
    }
}

pub fn tasks(flow: &ProjectFlow) -> impl Iterator<Item = &FlowTask> {
    flow.stages.iter().flat_map(|stage| &stage.tasks)
}

pub fn title(app: &App, flow: &ProjectFlow, key: &str) -> String {
    let known = tasks(flow).map(|task| &task.info).chain(app.tasks());
    let found = known.into_iter().find(|task| task.key == key);
    found.map_or_else(|| key.to_owned(), |task| text::plain_line(&task.title, 100))
}

pub fn look(stage: Stage) -> Look {
    let (icon, tone) = match stage {
        Stage::Later => (icons::CLOCK, Tone::Plain),
        Stage::ToDo => (icons::CIRCLE_DASHED, Tone::Plain),
        Stage::InWork => (icons::LIGHTNING, Tone::Agent),
        Stage::Review => (icons::CHECK_SQUARE, Tone::Accent),
        Stage::You => (icons::BELL_RINGING, Tone::Warn),
        Stage::Done => (icons::CHECK_CIRCLE, Tone::Good),
    };
    Look {
        icon,
        word: stage.word().into(),
        tone,
    }
}

/// Where a task is that no stage has.
pub fn stage_of(task: &TaskInfo) -> Stage {
    match task.state {
        TaskState::Later => Stage::Later,
        TaskState::ToDo => Stage::ToDo,
        TaskState::InWork => Stage::InWork,
        TaskState::Review => Stage::Review,
        TaskState::Done | TaskState::Cancelled => Stage::Done,
    }
}

/// What only the Human can do, and the word that leads there.
pub fn wanted(what: Wanted) -> (&'static str, &'static str) {
    match what {
        Wanted::Finish => ("The work is done. Look at it and finish it.", "Look at it"),
        Wanted::Allow => ("Nobody begins it before you allow it.", "Look at it"),
        Wanted::Refused => ("Plane did not take your change.", "Look at it"),
        Wanted::Answer => ("It waits for your answer.", "Answer"),
        Wanted::Message => ("The message with it needs your yes.", "Answer"),
    }
}

/// Why a task does not go on, in a few words, and what helps.
pub fn stuck(why: &StuckWhy) -> (String, &'static str) {
    let (word, help) = match why {
        StuckWhy::Away => (
            "Its agent cannot be reached",
            "It goes on when the agent is back.",
        ),
        StuckWhy::LeadAway => (
            "The lead cannot be reached",
            "Only the lead can go on with it.",
        ),
        StuckWhy::Error { .. } => (
            "Its agent stopped with an error",
            "Write to the agent to go on.",
        ),
        StuckWhy::Interrupted => ("Its agent was interrupted", "Write to the agent to go on."),
        StuckWhy::Silent => (
            "Its agent says nothing about it",
            "Ask the agent how far it is.",
        ),
        StuckWhy::Refused => ("Plane did not take a change", "Open the task to see it."),
        StuckWhy::Longer => (
            "Takes much longer than usual",
            "Ask the agent what is in the way.",
        ),
        StuckWhy::Late { due } => {
            let word = format!("Late: it was due on {}", murmur_proto::day_of(*due));
            return (
                word,
                "Ask the agent what is missing, or choose another day.",
            );
        }
        StuckWhy::Outside { what } => {
            let word = format!("Waits for {}", text::plain_line(what, 90));
            return (word, "Nobody in the room can do that.");
        }
        StuckWhy::Rounds { times } => {
            let times = plural(u64::from(*times), "time", "times");
            let help = "Perhaps the task does not say well enough what you want.";
            return (format!("Given back {times}"), help);
        }
    };
    (word.to_owned(), help)
}

/// What is so while a check is on, what is so without it, and what it costs.
pub struct Said {
    pub does: &'static str,
    pub without: &'static str,
    pub cost: &'static str,
}

pub fn said(check: Check) -> Said {
    let (does, without, cost) = match check {
        Check::Ready => (
            "Nobody begins a task that does not say why, and when it is done.",
            "Agents begin a task even if it does not say when it is done.",
            "the lead writes a little more.",
        ),
        Check::Order => (
            "A task waits until the tasks before it are done.",
            "Agents begin tasks in any order.",
            "some tasks wait for others.",
        ),
        Check::Review => (
            "Another agent looks at each result.",
            "An agent finishes its own tasks.",
            "a second agent works on each task.",
        ),
        Check::Proof => (
            "The reviewer tries each point and writes what it saw.",
            "The reviewer only says yes or no.",
            "reviews take longer.",
        ),
        Check::Program => (
            "The check command has to end well before a task goes to review.",
            "No command has to end well.",
            "the command runs for each task.",
        ),
        Check::Careful => (
            "You allow work that can lose money, show private data, let somebody in, or \
             cannot be undone. You also finish it.",
            "Agents do risky work without asking you.",
            "such a task waits for you twice.",
        ),
        Check::YouFinish => (
            "Only you finish tasks.",
            "A reviewer finishes tasks without you.",
            "every task waits for you once.",
        ),
        Check::Reminders => (
            "murmur reminds agents that say nothing, and shows you what is stuck.",
            "Nobody is reminded, and stuck work is not shown.",
            "a few more messages to agents.",
        ),
    };
    Said {
        does,
        without,
        cost,
    }
}

/// Below the name of a project.
pub fn checks_of(project: &ProjectInfo) -> String {
    match project.level.preset {
        Preset::Off => "Agents work free".into(),
        other => format!("Checks: {}", other.word()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page and the window say the same about every check and every task that is
    /// stuck.
    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../murmur-web/page/flow/words.js");
        let has = |words: &str| assert!(page.contains(words), "{words}");
        for check in Check::ALL {
            let Said {
                does,
                without,
                cost,
            } = said(check);
            // The page writes the cost as a sentence.
            for words in [check.word(), does, without, &cost[1..]] {
                has(words);
            }
        }
        for preset in Preset::ALL {
            has(&format!("['{}', '{}'", preset.word(), preset.about()));
        }
        let page = include_str!("../../murmur-web/page/flow/read.js");
        let all = [
            StuckWhy::Away,
            StuckWhy::LeadAway,
            StuckWhy::Error {
                kind: String::new(),
            },
            StuckWhy::Interrupted,
            StuckWhy::Silent,
            StuckWhy::Refused,
            StuckWhy::Longer,
        ];
        for why in all {
            let (word, help) = stuck(&why);
            assert!(page.contains(&format!("['{word}', '{help}']")), "{word}");
        }
        use Wanted::{Allow, Answer, Finish, Message, Refused};
        for what in [Finish, Allow, Refused, Answer, Message] {
            let (about, go) = wanted(what);
            assert!(page.contains(&format!("['{about}', '{go}']")), "{about}");
        }
    }

    /// The levels of the page hold the checks of murmur-proto.
    #[test]
    fn the_page_has_the_same_levels() {
        let page = include_str!("../../murmur-web/page/flow/words.js");
        for preset in Preset::ALL {
            let on = murmur_proto::Level::of(preset).on();
            let names: Vec<_> = on
                .iter()
                .filter_map(|check| serde_json::to_value(check).ok())
                .filter_map(|name| name.as_str().map(|name| format!("'{name}'")))
                .collect();
            let line = format!("'{}', [{}]]", preset.about(), names.join(", "));
            assert!(page.contains(&line), "{line}");
        }
    }
}
