//! Tasks in lists and in full, in the same words and order as on the page.

use murmur_proto::{Mark, Task, TaskInfo, TaskPart, TaskState, TaskStep, TaskWish};

use super::{
    place::{answers, asks_first, place, program, risk},
    time::{checks, short, time},
};
use crate::{
    look::{Look, State, Tone},
    text::{clean, clean_lines, count, indent},
};

/// Why a task does not go on.
pub struct Reason {
    /// What matters most comes first.
    rank: u8,
    pub word: String,
    about: String,
    /// Only the Human can do something about it.
    pub is_yours: bool,
}

const REFUSED: &str = "Refused by Plane";
const REFUSED_HOW: &str = "Try it again, or put this away.";

fn reason(mark: &Mark) -> Reason {
    let (rank, word, about) = match mark {
        Mark::Refused { yours: true, .. } => (0, REFUSED, REFUSED_HOW),
        Mark::Rewritten => (
            1,
            "Changed after your yes",
            "Somebody else changed this in Plane after you allowed it. No agent goes on with it \
             before you allow it again.",
        ),
        Mark::NeedsFinish => (
            2,
            "Ready for you",
            "The work is done. Only you can finish it now.",
        ),
        Mark::Foreign => (
            3,
            "Written by somebody else",
            "Somebody else wrote this in Plane. No agent begins it before you allow it.",
        ),
        Mark::AsksYou => (
            4,
            "Asks you",
            "Its agent asked you something and waits for your answer.",
        ),
        Mark::NeedsYes => (
            5,
            "Needs your yes",
            "The message with this task waits until you allow it.",
        ),
        Mark::Error { .. } => (
            6,
            "Stopped by an error",
            "Claude stopped with an error. Write to its agent to go on.",
        ),
        Mark::Interrupted => (
            7,
            "Interrupted",
            "Its agent was interrupted. Write to it to go on.",
        ),
        Mark::Silent => (
            8,
            "No news",
            "Its agent stopped working and said nothing about this task. Ask it how far it is.",
        ),
        Mark::AgentAway => (
            9,
            "Agent away",
            "Its agent cannot be reached now. It goes on when that is back.",
        ),
        Mark::Waits { .. } => (10, "Waits", "Something else has to happen first."),
        Mark::Refused { .. } => (11, REFUSED, REFUSED_HOW),
    };
    let (word, about) = match mark {
        Mark::Waits { what } => (format!("Waits: {}", clean(what)), about.into()),
        Mark::Error { kind } => (word.into(), format!("{about} {}", clean(kind))),
        Mark::Refused { what, .. } => (word.into(), format!("{} {about}", clean(what))),
        _ => (word.into(), about.into()),
    };
    Reason {
        rank,
        word,
        about,
        is_yours: rank < 6,
    }
}

/// The mark that counts most.
pub fn why_not(task: &TaskInfo) -> Option<Reason> {
    reasons(task).into_iter().next()
}

/// The mark that counts most, and all others that only the Human can do something
/// about: none of them may hide another.
fn reasons(task: &TaskInfo) -> Vec<Reason> {
    let is_rewritten = task.marks.contains(&Mark::Rewritten);
    // Whoever changed it is somebody else as well.
    let marks = task.marks.iter();
    let marks = marks.filter(|mark| !(is_rewritten && **mark == Mark::Foreign));
    let mut all: Vec<_> = marks.map(reason).collect();
    if asks_first(task) {
        all.push(Reason {
            rank: 3,
            word: "Needs your yes first".into(),
            about: format!(
                "{} No agent goes on with it before you allow it, and you finish it at the end.",
                risk(&task.place)
            ),
            is_yours: true,
        });
    }
    if !task.place.questions.is_empty() {
        all.push(reason(&Mark::AsksYou));
    }
    all.sort_by_key(|reason| reason.rank);
    let mut is_first = true;
    all.retain(|reason| std::mem::take(&mut is_first) || reason.is_yours);
    all
}

/// What the Human is asked about a task, if they are.
pub fn wish(task: &TaskInfo) -> Option<TaskWish> {
    let is_refused = |mark: &Mark| matches!(mark, Mark::Refused { yours: true, .. });
    if task.marks.iter().any(is_refused) {
        return Some(TaskWish::Refused);
    }
    if task.marks.contains(&Mark::Rewritten) {
        return Some(TaskWish::Allow);
    }
    if asks_first(task) {
        return Some(TaskWish::Allow);
    }
    if task.marks.contains(&Mark::NeedsFinish) {
        return Some(TaskWish::Finish);
    }
    let is_new = matches!(task.state, TaskState::ToDo | TaskState::Later);
    (is_new && task.marks.contains(&Mark::Foreign)).then_some(TaskWish::Allow)
}

pub fn state(state: TaskState) -> State {
    let (sign, tone) = match state {
        TaskState::Later => ("◦", Tone::Quiet),
        TaskState::ToDo => ("○", Tone::Plain),
        TaskState::InWork => ("●", Tone::Good),
        TaskState::Review => ("◐", Tone::Move),
        TaskState::Done => ("✓", Tone::Good),
        TaskState::Cancelled => ("✗", Tone::Quiet),
    };
    (sign, state.word(), tone)
}

/// Its place and its heading in a list.
pub fn group(task: &TaskInfo) -> (usize, &'static str) {
    match why_not(task) {
        Some(reason) if reason.is_yours => return (0, "Needs you"),
        Some(_) => return (1, "Does not go on"),
        None => {}
    }
    let place = match task.state {
        TaskState::Review => 2,
        TaskState::InWork => 3,
        TaskState::ToDo => 4,
        TaskState::Later => 5,
        TaskState::Done => 6,
        TaskState::Cancelled => 7,
    };
    (place, task.state.word())
}

/// Who has it now.
fn who(task: &TaskInfo) -> Option<&murmur_core::Address> {
    match task.state {
        TaskState::Review => task.reviewer.as_ref().or(task.worker.as_ref()),
        _ => task.worker.as_ref(),
    }
}

/// `tasks` are in the order of their groups.
pub fn list(look: &Look, tasks: &[TaskInfo]) -> String {
    let mut text = String::new();
    let mut last = None;
    for task in tasks {
        let (place, name) = group(task);
        if last != Some(place) {
            let same = tasks.iter().filter(|one| group(one).0 == place).count();
            if last.is_some() {
                text.push('\n');
            }
            text += &look.heading(&format!("{name} ({same})"));
            last = Some(place);
        }
        text += &line(look, task);
    }
    text
}

fn line(look: &Look, task: &TaskInfo) -> String {
    let title = format!("{}  {}", clean(&task.key), clean(&task.title));
    let mut text = indent(&title, 2, look.width);
    let (sign, word, _) = state(task.state);
    let mut about = vec![format!("{sign} {word}"), clean(&task.project)];
    about.extend(who(task).map(ToString::to_string));
    about.push(format!("for {}", look.since(task.since)));
    about.extend(why_not(task).map(|reason| reason.word));
    about.extend(short(look, task));
    if !task.sent {
        about.push("not in Plane yet".into());
    }
    let about = indent(&about.join(", "), 4, look.width);
    text += &look.paint(Tone::Quiet, about.trim_end_matches('\n'));
    text.push('\n');
    text
}

/// All that there is about one.
pub fn full(look: &Look, task: &Task) -> String {
    let info = &task.info;
    let (sign, word, tone) = state(info.state);
    let title = clean(&info.title);
    let mut text = format!(
        "{}\n",
        look.paint(Tone::Strong, &format!("{}  {title}", clean(&info.key)))
    );
    text += &format!(
        "  {}  {}, for {}\n",
        look.paint(tone, &format!("{sign} {word}")),
        clean(&info.project),
        look.since(info.since)
    );
    for reason in reasons(info) {
        let tone = if reason.is_yours {
            Tone::Warn
        } else {
            Tone::Plain
        };
        let words = format!("{}. {}", reason.word, reason.about);
        text += &look.paint(tone, indent(&words, 2, look.width).trim_end_matches('\n'));
        text.push('\n');
    }
    let worker = match &info.worker {
        Some(worker) => format!("Agent: {worker}"),
        None => "No agent has it yet".into(),
    };
    text += &format!("  {worker}\n");
    if let Some(reviewer) = &info.reviewer {
        text += &format!("  Reviewed by {reviewer}\n");
    }
    if task.rounds > 0 {
        let times = count(task.rounds.into(), "time", "times");
        text += &format!("  Given back {times}\n");
    }
    if !info.sent {
        text += &indent(
            "Not in Plane yet. murmur sends the last change as soon as Plane answers.",
            2,
            look.width,
        );
    }
    text += &place(look, task);
    text += &time(look, info);
    if let Some(url) = &task.url {
        text += &format!("  {}\n", clean(url));
    }
    text += &program(look, task);
    text += &checks(look, info);
    text += &answers(look, task);
    if !task.result.trim().is_empty() {
        text += &format!("\n{}", look.heading("Result"));
        text += &indent(clean_lines(&task.result).trim(), 2, look.width);
    }
    if !task.proof.points.is_empty() {
        text += &format!("\n{}", look.heading("What its reviewer tried"));
        for one in &task.proof.points {
            let point = clean(&one.point);
            if !point.trim().is_empty() {
                text += &indent(&format!("✓ {}", point.trim()), 2, look.width);
            }
            text += &indent(clean_lines(&one.tried).trim(), 4, look.width);
        }
    }
    text += &format!("\n{}", look.heading("What it says"));
    text += &match clean_lines(&task.text).trim() {
        "" => "  Nothing more than its title.\n".into(),
        words => indent(words, 2, look.width),
    };
    if !task.written_by.trim().is_empty() {
        let words = format!(
            "Plane says that {} wrote it. That is not proven.",
            clean(&task.written_by)
        );
        text += &indent(&words, 2, look.width);
    }
    if !task.steps.is_empty() {
        text += &format!("\n{}", look.heading("What happened"));
        for step in &task.steps {
            text += &happened(look, step);
        }
    }
    text
}

fn happened(look: &Look, step: &TaskStep) -> String {
    // Plane does not say who did something there.
    const IN_PLANE: &str = "In Plane";
    let is_plane = step.by.is_none() && step.note == IN_PLANE;
    let who = match (&step.by, step.part) {
        (Some(agent), _) => agent.to_string(),
        (None, _) if is_plane => "Somebody in Plane".into(),
        (None, TaskPart::Human) => "You".into(),
        (None, TaskPart::Murmur) => "murmur".into(),
        (None, _) => "An agent that left".into(),
    };
    let what = match clean(&step.what) {
        nothing if nothing.is_empty() => step.state.word().to_owned(),
        what => what,
    };
    let mut line = format!("{}  {who} -> {what}", look.time(step.at));
    let note = clean(&step.note);
    if !note.trim().is_empty() && !is_plane {
        line += &format!(": {}", note.trim());
    }
    indent(&line, 2, look.width)
}

pub fn question(task: &TaskInfo, wish: TaskWish) -> String {
    let title = clean(&task.title);
    match wish {
        TaskWish::Allow => format!("May your agents do “{title}”?"),
        TaskWish::Finish => format!("Is “{title}” finished?"),
        TaskWish::Refused => format!("Plane did not take your change of “{title}”"),
    }
}

/// What a task that waits for the Human is about.
pub fn card(look: &Look, task: &TaskInfo, wish: TaskWish) -> String {
    let key = clean(&task.key);
    let mut text = format!(
        "{}  {}\n",
        look.paint(Tone::Warn, &format!("? {}", question(task, wish))),
        look.paint(Tone::Strong, &key)
    );
    let mut about = format!("{}, for {}", clean(&task.project), look.since(task.since));
    if let Some(worker) = &task.worker {
        about += &match wish {
            TaskWish::Allow => format!(", for {worker}"),
            TaskWish::Finish => format!(", done by {worker}"),
            TaskWish::Refused => format!(", its agent is {worker}"),
        };
    }
    text += &indent(&about, 2, look.width);
    let words = match wish {
        TaskWish::Allow if task.marks.contains(&Mark::Rewritten) => {
            "Somebody else changed this task in Plane after you allowed it. Read it again: your \
             agents do what it says."
                .to_owned()
        }
        TaskWish::Allow if asks_first(task) => {
            format!(
                "{} Read it first, and allow it only if you want it done.",
                risk(&task.place)
            )
        }
        TaskWish::Allow => {
            "Somebody else wrote this task in Plane. Read it first: your agents do what it says."
                .to_owned()
        }
        TaskWish::Finish => {
            "The work is done. Look at the result, and finish it or say what is missing.".to_owned()
        }
        TaskWish::Refused => {
            let mut all = reasons(task).into_iter();
            let mut words = all.next().map_or_else(String::new, |reason| reason.about);
            for more in all.filter(|one| one.word != REFUSED) {
                words += &format!(" It also needs you: {}.", more.word);
            }
            words
        }
    };
    text += &indent(&words, 2, look.width);
    let how = match wish {
        TaskWish::Allow => format!(
            "`murmur tasks show {key}` shows it, `murmur tasks allow {key}` allows it, and \
             `murmur tasks cancel {key}` cancels it."
        ),
        TaskWish::Finish => format!(
            "`murmur tasks show {key}` shows the result, `murmur tasks finish {key}` finishes \
             it, and `murmur tasks give-back {key}` says what is missing."
        ),
        TaskWish::Refused => format!(
            "`murmur tasks show {key}` shows it, and `murmur tasks put-away {key}` puts this away."
        ),
    };
    text + &indent(&how, 2, look.width)
}
