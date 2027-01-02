//! What the daemon finds, and what it says was decided.

use murmur_core::Timestamp;
use murmur_proto::{
    EntryId, Event, FindAsk, Findings, Item, Past, PastBy, PastKind, PastLine, Reply, Status,
};

use super::{agent, ago};

/// `items` are the newest first.
pub fn find<'a>(status: &Status, items: impl Iterator<Item = &'a Item>, ask: &FindAsk) -> Reply {
    match ask {
        FindAsk::Words { text, before, .. } => {
            let words: Vec<_> = text.split_whitespace().map(str::to_lowercase).collect();
            let has = |text: &str| {
                let text = text.to_lowercase();
                !words.is_empty() && words.iter().all(|word| text.contains(word.as_str()))
            };
            let in_event = |item: &&Item| match &item.event {
                Event::Message(message) => {
                    let mut files = message.attachments.iter();
                    has(&message.text) || files.any(|file| has(&file.name))
                }
                Event::ClipText(text) => has(text),
                Event::ClipFiles(files) => files.iter().any(|file| has(&file.name)),
                Event::Question(question) => has(&question.text),
                _ => false,
            };
            let older = items.filter(|item| before.is_none_or(|before| item.timestamp < before));
            let tasks = status
                .tasks
                .iter()
                .filter(|task| has(&task.title) || has(&task.key));
            Reply::Found(Findings {
                items: older.filter(in_event).take(20).cloned().collect(),
                tasks: match before {
                    None => tasks.cloned().collect(),
                    Some(_) => Vec::new(),
                },
                next: None,
            })
        }
        FindAsk::Past {
            kind,
            agent: whose,
            before,
            ..
        } => {
            let mut lines = past(status);
            lines.retain(|line| kind.is_none_or(|kind| line.kind == kind));
            lines.retain(|line| {
                whose.as_ref().is_none_or(
                    |whose| matches!(&line.by, PastBy::Agent { agent } if agent == whose),
                )
            });
            // In two parts, as a long one comes.
            let half = lines.len().div_ceil(2);
            let (lines, next) = match before {
                None => (
                    lines[..half].to_vec(),
                    half.checked_sub(1).map(|last| lines[last].at),
                ),
                Some(_) => (lines[half..].to_vec(), None),
            };
            Reply::Past(Past { lines, next })
        }
    }
}

fn past(status: &Status) -> Vec<PastLine> {
    let own = status.machines[0].name.clone();
    let other = status.machines[1].name.clone();
    let by_agent = |n| PastBy::Agent {
        agent: agent(status, n),
    };
    let lead = agent(status, 1);
    let worker = agent(status, 0);
    let line = |n: u64, minutes, kind, by, what: String, note: &str, task: Option<&str>| PastLine {
        id: EntryId {
            author: murmur_core::MachineId([9; 32]),
            sequence: n,
        },
        at: Timestamp {
            millis: ago(minutes),
            counter: 0,
        },
        kind,
        machine: match &by {
            PastBy::You => own.clone(),
            PastBy::Agent { agent } => agent.machine.clone(),
            _ => other.clone(),
        },
        by,
        what,
        note: note.into(),
        task: task.map(String::from),
        unproven: false,
    };
    use PastKind::{Agent, Decision, Room, Task};
    vec![
        line(
            12,
            4,
            Decision,
            PastBy::You,
            format!("allowed a message from {worker} to {lead}"),
            "The new page for orders is ready. Can you look at the texts?",
            None,
        ),
        line(
            11,
            6,
            Task,
            by_agent(0),
            "sent “Customers get their money back without writing to us” to review".into(),
            "It works for orders of the last 30 days.",
            Some("SHOP-9"),
        ),
        line(
            10,
            42,
            Decision,
            PastBy::You,
            "answered “May customers change the address of a parcel that is on its way?”".into(),
            "No. Only until we pack it.",
            None,
        ),
        line(
            9,
            95,
            Room,
            PastBy::You,
            "changed: checks of SHOP: Normal".into(),
            "",
            None,
        ),
        line(
            8,
            180,
            Task,
            by_agent(0),
            "said what “Every page says what the delivery costs” waits for".into(),
            "the texts for the price list",
            Some("SHOP-17"),
        ),
        line(
            7,
            1_500,
            Decision,
            PastBy::You,
            "gave back “The basket is still full tomorrow”".into(),
            "On my phone it was empty again after an hour.",
            Some("SHOP-14"),
        ),
        line(
            6,
            1_620,
            Agent,
            PastBy::You,
            format!("made {lead} the lead"),
            "",
            None,
        ),
        line(
            5,
            2_900,
            Room,
            PastBy::Murmur,
            "changed the text for all agents".into(),
            "",
            None,
        ),
        line(
            4,
            3_100,
            Room,
            PastBy::You,
            format!("let {other} into the room"),
            "",
            None,
        ),
        line(
            3,
            4_400,
            Decision,
            PastBy::Other { name: "Bob".into() },
            "cancelled “The website has a page about the shop”".into(),
            "We have it already.",
            Some("WEB-1"),
        ),
    ]
}
