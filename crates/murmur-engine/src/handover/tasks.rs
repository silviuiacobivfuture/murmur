//! What the Human wanted and what became of it. It comes first, since the agent
//! that kept track of it is gone.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

use murmur_core::{Label, Timestamp};
use murmur_proto::{Delivery, EntryId, Event, Item, Message, Sender};

use super::{
    layout::{Piece, Quote, Section},
    past::{Agent, Past, at, attribution, short},
};

/// Messages and answers that are shown for one task.
const MAX_STEPS: usize = 8;
/// Tasks that are probably done. They are only shown to be sure.
const MAX_LIKELY_DONE: usize = 3;
const MAX_RECEIVERS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    /// At least one agent that got it has not answered.
    Open,
    /// All have answered, but an agent they asked has not.
    Underway,
    /// It has no answer, but the agent answered a later message.
    LikelyDone,
}

/// A message from the Human. One to a group is a message to each of its agents.
struct Task<'a> {
    stage: Stage,
    messages: Vec<(&'a Item, &'a Message)>,
    /// What agents wrote because of it, to each other or to the Human. Oldest
    /// first.
    steps: Vec<&'a Item>,
    others: usize,
}

pub(super) struct Tasks<'a> {
    tasks: Vec<Task<'a>>,
}

/// Whether a message of the Human belongs to something an agent said. Such a
/// decision or answer is no task of its own.
pub(super) fn is_reaction(past: &Past<'_>, message: &Message) -> bool {
    message.reply_to.is_some_and(|to| {
        let messages = &past.engine.messages;
        past.engine.is_question(to) || messages.is_known(to) && !messages.is_from_user(to)
    })
}

/// Whether an agent still owes the sender of a message something.
pub(super) fn is_pending(past: &Past<'_>, item: &Item, message: &Message) -> bool {
    match item.state {
        Some(Delivery::Delivered) => {
            past.is_start(item, message) && !past.has_written_back(item, message)
        }
        state => state.is_some_and(|state| !state.is_final()),
    }
}

/// How far a message between agents is.
pub(super) fn progress(past: &Past<'_>, item: &Item, message: &Message) -> &'static str {
    match item.state {
        Some(Delivery::Delivered) if past.has_written_back(item, message) => {
            "delivered, and it wrote back later"
        }
        Some(Delivery::Delivered) => "delivered, nothing came back yet",
        state => on_its_way(state),
    }
}

fn on_its_way(state: Option<Delivery>) -> &'static str {
    match state {
        Some(Delivery::Queued) => "waits until that machine can be reached",
        Some(Delivery::Received | Delivery::Ready) => "arrived, not read yet",
        Some(Delivery::AwaitingApproval) => "waits for the Human's approval",
        Some(Delivery::Delivered) => "delivered",
        Some(Delivery::Rejected) => "never read: refused, or that agent is gone",
        Some(Delivery::Expired) | None => "never read: it expired",
    }
}

impl<'a> Tasks<'a> {
    pub(super) fn find(past: &'a Past<'a>) -> Self {
        let mut groups: Vec<Vec<(&Item, &Message)>> = Vec::new();
        let mut sent_to: BTreeMap<(EntryId, &Label), usize> = BTreeMap::new();
        // The last message of the Human that each agent answered.
        let mut answered: BTreeMap<Agent, Timestamp> = BTreeMap::new();
        for (item, message) in past.messages() {
            if message.from != Sender::User || item.other_human.is_some() {
                continue;
            }
            if past.is_answered(item.id, message.machine) {
                let last = answered.entry(past.receiver(message)).or_default();
                *last = item.timestamp.max(*last);
            }
            if is_reaction(past, message) {
                continue;
            }
            // Messages to a group are written at once. Between two of them there
            // is at most the reason of the later one.
            let near = message.group.as_ref().and_then(|to| {
                (1..=2).find_map(|step| {
                    let sequence = item.id.sequence + step;
                    sent_to
                        .get(&(
                            EntryId {
                                sequence,
                                ..item.id
                            },
                            to,
                        ))
                        .copied()
                })
            });
            let near = near.filter(|index| {
                let same = groups.get(*index).and_then(|group| group.last());
                same.is_some_and(|(_, known)| known.text == message.text)
            });
            let index = near.unwrap_or(groups.len());
            match groups.get_mut(index) {
                Some(group) => group.push((item, message)),
                None => groups.push(vec![(item, message)]),
            }
            if let Some(to) = &message.group {
                sent_to.insert((item.id, to), index);
            }
        }

        let mut steps = steps(past);
        let mut tasks: Vec<_> = groups
            .into_iter()
            .filter_map(|messages| {
                let ids = messages.iter().map(|(item, _)| item.id);
                let mut own: Vec<_> = ids.filter_map(|id| steps.remove(&id)).flatten().collect();
                own.sort_by_key(|item| (item.timestamp, item.id));
                let stage = stage(past, &messages, &own, &answered)?;
                let others = own.len().saturating_sub(MAX_STEPS);
                Some(Task {
                    stage,
                    messages,
                    steps: own.split_off(others),
                    others,
                })
            })
            .collect();
        // Nobody else looks after what the last lead had.
        tasks.sort_by_key(|task| {
            let is_leads = |(_, message): &(_, &Message)| past.is_lead(&past.receiver(message));
            let newest = task.messages.first().map(|(item, _)| item.timestamp);
            let is_leads = task.messages.iter().any(is_leads);
            (task.stage, !is_leads, Reverse(newest))
        });
        let certain = tasks
            .iter()
            .filter(|task| task.stage != Stage::LikelyDone)
            .count();
        tasks.truncate(certain + MAX_LIKELY_DONE);
        Self { tasks }
    }

    /// Entries that are shown together with a task.
    pub(super) fn covered(&self) -> BTreeSet<EntryId> {
        let steps = self.tasks.iter().flat_map(|task| &task.steps);
        steps.map(|item| item.id).collect()
    }

    /// Messages of the Human that each agent has not answered.
    pub(super) fn left_to(&self, past: &Past<'_>) -> BTreeMap<Agent, Vec<EntryId>> {
        let mut left: BTreeMap<Agent, Vec<EntryId>> = BTreeMap::new();
        for task in self.tasks.iter().filter(|task| task.stage == Stage::Open) {
            for (item, message) in &task.messages {
                left.entry(past.receiver(message))
                    .or_default()
                    .push(item.id);
            }
        }
        left
    }

    pub(super) fn section(&self, past: &Past<'_>) -> Section {
        let open = self.tasks.iter();
        let open = open.filter(|task| task.stage != Stage::LikelyDone).count();
        let mut pieces = Vec::new();
        for (place, task) in self.tasks.iter().enumerate() {
            pieces.push(task.piece(past, place));
            let count = task.steps.len();
            for (index, item) in task.steps.iter().enumerate() {
                // The newest step of a task comes with the next task, and so on.
                let rank = place + 1 + 2 * (count - 1 - index);
                pieces.extend(step(past, item).map(|piece| Piece { rank, ..piece }));
            }
        }
        if pieces.is_empty() {
            pieces.push(Piece {
                head: "None that murmur knows of. The Human may have given some in a terminal.\n"
                    .into(),
                ..Piece::default()
            });
        }
        Section {
            title: format!("\n# Open tasks from the Human ({open})\n"),
            share: 3,
            pieces,
            others: self.tasks.iter().map(|task| task.others).sum(),
        }
    }
}

/// What agents wrote because of each message of the Human.
fn steps<'a>(past: &'a Past<'a>) -> BTreeMap<EntryId, Vec<&'a Item>> {
    let mut steps: BTreeMap<EntryId, Vec<&Item>> = BTreeMap::new();
    for (item, message) in past.messages() {
        let task = item.reason.as_ref().and_then(|reason| reason.task);
        // Another Human's agent could name any task.
        if let Some(task) =
            task.filter(|_| item.other_human.is_none() && past.sender(item, message).is_some())
        {
            steps.entry(task).or_default().push(item);
        }
    }
    for (item, answer) in past.answers() {
        steps.entry(answer.to).or_default().push(item);
    }
    steps
}

/// `None` if nothing seems to be left to do.
fn stage(
    past: &Past<'_>,
    messages: &[(&Item, &Message)],
    steps: &[&Item],
    answered: &BTreeMap<Agent, Timestamp>,
) -> Option<Stage> {
    let left = messages
        .iter()
        .filter(|(item, message)| !past.is_answered(item.id, message.machine));
    let mut stage = None;
    for (item, message) in left {
        // An agent answers the last message it was given, and may mean all.
        let later = answered.get(&past.receiver(message));
        let is_later = later.is_some_and(|later| *later > item.timestamp);
        if !is_later || item.state != Some(Delivery::Delivered) {
            return Some(Stage::Open);
        }
        stage = Some(Stage::LikelyDone);
    }
    let is_underway = steps.iter().any(|item| match &item.event {
        Event::Message(message) => is_pending(past, item, message),
        _ => false,
    });
    if is_underway {
        stage = Some(Stage::Underway);
    }
    stage
}

impl Task<'_> {
    fn piece(&self, past: &Past<'_>, rank: usize) -> Piece {
        let Some((first, message)) = self.messages.last() else {
            return Piece::default();
        };
        let to: Vec<_> = self
            .messages
            .iter()
            .rev()
            .take(MAX_RECEIVERS)
            .map(|(item, message)| {
                let state = if past.is_answered(item.id, message.machine) {
                    "answered"
                } else if item.state == Some(Delivery::Delivered) {
                    "delivered, no answer yet"
                } else {
                    on_its_way(item.state)
                };
                format!("{} ({state})", past.address(&past.receiver(message)))
            })
            .collect();
        let more = match self.messages.len().saturating_sub(MAX_RECEIVERS) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        let group = message.group.as_ref();
        let group = group.map_or(String::new(), |group| format!("@{group}: "));
        let note = match self.stage {
            Stage::Open => "",
            Stage::Underway => " An agent that was asked for a part of it has not replied.",
            Stage::LikelyDone => " Probably done: the agent answered a later message.",
        };
        let (by, text) = past.quote(first, message);
        Piece {
            rank,
            head: format!(
                "\n## Task {}, {}, to {group}{}{more}.{note}\n{by}",
                short(first.id),
                at(first),
                to.join(", "),
            ),
            text,
        }
    }
}

/// One thing that an agent wrote because of a task.
fn step(past: &Past<'_>, item: &Item) -> Option<Piece> {
    let (head, text) = match &item.event {
        Event::Message(message) => {
            let (by, text) = past.quote(item, message);
            let head = format!(
                "- {}, {}, {}: {}. {by}",
                past.route(item, message),
                short(item.id),
                at(item),
                progress(past, item, message),
            );
            (head, text)
        }
        Event::Answer(answer) => {
            let by = attribution(item, &Sender::Agent(answer.from.clone()));
            let head = format!(
                "- {}@{} answered the Human, {}. {by}",
                answer.from,
                item.machine,
                at(item)
            );
            (head, Some(Quote::new(&answer.text, 1, "")))
        }
        _ => return None,
    };
    Some(Piece {
        head,
        text,
        ..Piece::default()
    })
}
