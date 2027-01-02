//! What waits for the Human.

use murmur_proto::{Ask, ChangeInfo, Event, Item, Leading, Status, TaskInfo, TaskWish};

use super::{Rows, SHOWN, Target};
use crate::{
    commands::{changes, limits, messages, tasks, versions},
    ids::short,
    look::Tone,
    text::{clean, count},
};

const CLAUDE: &str = "Claude asks you";

/// One of the things that wait.
#[derive(Clone, Copy)]
pub enum Waits<'a> {
    /// A message between agents that needs an approval.
    Approval(&'a Item),
    /// What an agent asks through murmur.
    Question(&'a Item),
    /// What Claude Code itself asks.
    Dialog(&'a Item),
    /// What somebody wants to change.
    Change(&'a ChangeInfo, &'a Status),
    /// A task that only the Human can let go on.
    Task(&'a TaskInfo, TaskWish),
}

impl<'a> Waits<'a> {
    pub fn all(status: &'a Status) -> Vec<Self> {
        let (permissions, asked): (Vec<_>, Vec<_>) =
            (status.dialogs.iter().map(Self::Dialog)).partition(|dialog| dialog.is_yes_or_no());
        let questions = status.questions.iter().map(Self::Question);
        let approvals = status.approvals.iter().map(Self::Approval);
        let changes = status.changes.iter().map(|it| Self::Change(it, status));
        let tasks = status.tasks.iter();
        let tasks = tasks.filter_map(|task| Some(Self::Task(task, tasks::wish(task)?)));
        // In the order of the groups.
        (asked.into_iter().chain(questions))
            .chain(permissions)
            .chain(approvals)
            .chain(changes)
            .chain(tasks)
            .collect()
    }

    /// The group it belongs to. The Inbox of the page has the same.
    fn group(self) -> &'static str {
        match self {
            Self::Question(_) => CLAUDE,
            Self::Dialog(_) if !self.is_yes_or_no() => CLAUDE,
            Self::Dialog(_) => "Permissions",
            Self::Approval(_) => "Between agents",
            Self::Change(..) | Self::Task(..) => "Changes and tasks",
        }
    }

    pub fn target(self) -> Target {
        Target::Waits(match self {
            Self::Approval(item) | Self::Question(item) | Self::Dialog(item) => item.id,
            Self::Change(change, _) => change.id,
            Self::Task(task, _) => return Target::Task(task.key.clone()),
        })
    }

    /// It is allowed or denied. Everything else needs words or a choice.
    pub fn is_yes_or_no(self) -> bool {
        match self {
            Self::Approval(_) => true,
            Self::Question(_) => false,
            Self::Change(..) | Self::Task(..) => true,
            Self::Dialog(item) => matches!(&item.event,
                Event::Dialog(dialog) if matches!(dialog.ask, Ask::Permission(_))),
        }
    }

    /// Who wants what.
    pub fn title(self) -> String {
        match self {
            Self::Approval(item) => match &item.event {
                Event::Message(message) => {
                    let sender = messages::sender(message, item);
                    format!("{sender} writes to {}", message.to)
                }
                _ => String::new(),
            },
            Self::Question(item) => match &item.event {
                Event::Question(question) => format!("{}@{} asks you", question.from, item.machine),
                _ => String::new(),
            },
            Self::Dialog(item) => match &item.event {
                Event::Dialog(dialog) => {
                    let what = match &dialog.ask {
                        Ask::Permission(asked) => format!("wants to use {}", clean(&asked.tool)),
                        Ask::Questions(asked) => {
                            let asked = count(asked.len(), "question", "questions");
                            format!("asks you {asked} in Claude Code")
                        }
                    };
                    format!("{}@{} {what}", dialog.from, item.machine)
                }
                _ => String::new(),
            },
            Self::Change(change, status) => changes::title(change, Some(status)),
            Self::Task(task, wish) => tasks::question(task, wish),
        }
    }

    /// The beginning of what it is about.
    fn preview(self) -> String {
        match self {
            Self::Approval(item) | Self::Question(item) => messages::preview(&item.event),
            Self::Dialog(item) => match &item.event {
                Event::Dialog(dialog) => match &dialog.ask {
                    Ask::Permission(asked) => clean(&asked.detail),
                    Ask::Questions(asked) => asked
                        .first()
                        .map_or(String::new(), |first| clean(&first.text)),
                },
                _ => String::new(),
            },
            Self::Change(change, _) => clean(&change.why),
            Self::Task(task, _) => clean(&task.key),
        }
    }

    /// How to answer without the live view.
    fn answer(self) -> String {
        match self {
            Self::Approval(item) => {
                let id = short(item.id);
                format!("`murmur approvals allow {id}` or `murmur approvals deny {id}`")
            }
            Self::Question(item) => {
                format!("`murmur questions answer {} <text>`", short(item.id))
            }
            Self::Dialog(item) if !self.is_yes_or_no() => {
                format!("`murmur questions answer {}`", short(item.id))
            }
            Self::Dialog(_) => {
                "`murmur status --live`, `murmur ui`, or the terminal of that Claude".into()
            }
            Self::Change(change, _) => {
                let id = short(change.id);
                format!("`murmur requests accept {id}` or `murmur requests deny {id}`")
            }
            Self::Task(task, _) => {
                let key = clean(&task.key);
                format!("`murmur requests accept {key}` or `murmur requests deny {key}`")
            }
        }
    }
}

pub fn show(rows: &mut Rows, status: &Status) {
    let all = Waits::all(status);
    // murmur looks after the lead. The Human has to do something only if it says so.
    let is_leaderless =
        matches!(status.roles.leading, Leading::Away { .. }) && status.roles.lead_asks.is_some();
    let elsewhere = status.rooms.iter().filter(|room| !room.is_shown);
    let elsewhere: Vec<_> = elsewhere.filter(|room| room.waiting > 0).collect();
    let updates = versions::blocks(rows.look, status);
    let reached = limits::reached(status);
    let soon = status.settings.timed.iter();
    let soon: Vec<_> = soon.filter(|rule| rule.is_soon(rows.look.now())).collect();
    let total = all.len() + usize::from(is_leaderless) + updates.len() + reached.len() + soon.len();
    if total == 0 && elsewhere.is_empty() {
        rows.blank();
        let line = rows.line().put(Tone::Good, "✓ Nothing waits for you.");
        return rows.push(line, None);
    }
    rows.heading(Tone::Warn, "Waits for you", &total.to_string());
    let shown = if rows.live { all.len() } else { SHOWN };
    let mut group = "";
    for waits in all.iter().take(shown) {
        if group != waits.group() {
            group = waits.group();
            rows.text(Tone::Title, 0, group);
        }
        let line = rows
            .line()
            .put(Tone::Warn, "? ")
            .put(Tone::Strong, &waits.title());
        rows.push(line, Some(waits.target()));
        let preview = waits.preview();
        if !preview.trim().is_empty() {
            let line = rows.line().put(Tone::Plain, &format!("  {preview}"));
            rows.push(line, None);
        }
        if !rows.live {
            rows.text(Tone::Quiet, 2, &waits.answer());
        }
    }
    if all.len() > shown {
        let more = format!(
            "and {} more. `murmur status --live` shows all of them.",
            all.len() - shown
        );
        rows.text(Tone::Quiet, 2, &more);
    }
    if !reached.is_empty() || !soon.is_empty() {
        rows.text(Tone::Title, 0, "Limits and rules");
    }
    for (agent, at) in reached {
        rows.text(Tone::Warn, 0, &format!("? {}", at.what(&agent.to_string())));
        rows.text(Tone::Quiet, 2, &format!("`murmur limit go-on {agent}`"));
    }
    for rule in soon {
        let at = rule.at.map_or(String::new(), |at| rows.look.time(at));
        rows.text(Tone::Warn, 0, &format!("? {} It ends {at}.", rule.what()));
        rows.text(
            Tone::Quiet,
            2,
            "To keep it, run `murmur policy set` again without an end.",
        );
    }
    if is_leaderless || !updates.is_empty() {
        rows.text(Tone::Title, 0, "From murmur");
    }
    for block in &updates {
        rows.drawn(block);
    }
    if let Leading::Away {
        agent,
        since,
        restartable,
        failure,
        missing,
        removed,
    } = &status.roles.leading
        && is_leaderless
    {
        let since = rows.look.since(*since);
        let gone = match removed {
            true => "This room has no lead".into(),
            false => format!("The lead {agent} is gone for {since}"),
        };
        let line = rows.line().put(Tone::Warn, "? ").put(Tone::Strong, &gone);
        rows.push(line, None);
        if let Some(failure) = failure {
            let text = format!(
                "The last start did not work: {}. {}. Fix: {}",
                clean(&failure.message),
                clean(&failure.why),
                clean(&failure.fix)
            );
            rows.text(Tone::Bad, 2, &text);
        }
        if let Some(missing) = missing {
            let text = format!("murmur can start none. {}", clean(missing));
            rows.text(Tone::Warn, 2, &text);
        }
        if *restartable {
            let restart = format!("`murmur agents restart {agent}` starts the same one again.");
            rows.text(Tone::Quiet, 2, &restart);
        }
        let answer = "As soon as that is done, murmur gives the room a lead by itself.";
        rows.text(Tone::Quiet, 2, answer);
    }
    for room in elsewhere {
        let text = format!(
            "{} more in your room {}: `murmur status --room {}`",
            room.waiting, room.name, room.name
        );
        rows.text(Tone::Plain, 2, &text);
    }
}
