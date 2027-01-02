//! A conversation with everything that a message can be, and what the daemon does when
//! the Human takes one back or writes it again. The page has the same.

use murmur_proto::{
    AgentStatus, Delivery, EntryId, Event, Item, LastTurn, MessageAsk, NamedSubagent, Packed,
    Reply, Request, Sent, SubagentAsk, Transfer, TransferAsk, TurnEnd,
};

use super::{
    State,
    data::{self, Letter, MINUTE, letter, now},
};

pub const WITH: &str = "api-refactor@desk";
const HOUR: u64 = 60;
const REPORT: &str = "# Error codes\n\nI compared **all handlers** with the guide. Two codes are missing there, see `routes.rs`:\n\n- `token_expired` in *login*\n- `too_many_requests` in the refunds\n  - it also needs a `Retry-After`\n\n1. First I add them to the guide.\n2. Then nightly@build-box runs the full matrix.\n\n| Handler | Codes | Missing |\n|---|---|---|\n| login | 4 | 1 |\n| refunds and invoices | 12 | 1 |\n\n```rust\npub fn status(code: Code) -> StatusCode {\n    match code { Code::TokenExpired => StatusCode::UNAUTHORIZED, Code::TooMany => StatusCode::TOO_MANY_REQUESTS }\n}\n```\n\n> A code that is not in the guide is a bug.\n\nMore is in [the standard](https://www.rfc-editor.org/rfc/rfc9110#status.codes) and at https://example.com/codes.";

fn said(n: u64, from: Option<&str>, minutes: u64, text: &str) -> Item {
    let (from, on) = match from.and_then(|from| from.split_once('@')) {
        Some((agent, machine)) => (Some(agent), machine),
        None => (None, "desk"),
    };
    let written = Letter {
        from,
        on,
        to: WITH,
        group: None,
        text,
        state: Delivery::Delivered,
    };
    letter(n, minutes * MINUTE, &written)
}

fn change(item: &mut Item, with: impl FnOnce(&mut murmur_proto::Message)) {
    if let Event::Message(message) = &mut item.event {
        with(message);
    }
}

fn aside(n: u64, minutes: u64, text: &str, state: Delivery) -> Item {
    let mut item = said(n, None, minutes, text);
    let Event::Message(message) = item.event else {
        unreachable!()
    };
    let named = NamedSubagent {
        id: format!("sub{n}"),
        kind: "Explore".into(),
        task: "Find the login code".into(),
    };
    item.event = Event::ToSubagent {
        message,
        subagent: Packed::new(&named).unwrap(),
    };
    item.state = Some(state);
    item
}

pub fn chat() -> State {
    let mut state = data::busy();
    let first = said(
        601,
        None,
        50 * HOUR,
        "Which error codes does the guide not have?",
    );
    let answers = |mut item: Item, to: EntryId| {
        change(&mut item, |message| message.reply_to = Some(to));
        item
    };
    let asked = said(
        607,
        None,
        3 * HOUR + 1,
        "The page shows `token_expired` to people. That is not nice.",
    );
    let mut picture = said(608, None, 3 * HOUR, "It looks like this.");
    let files = vec![
        data::file("login page.png", 184_000),
        data::file("answers of the server.log", 21_000),
    ];
    change(&mut picture, |message| message.attachments = files);
    let mut waits = said(612, None, 4, "Also check studio, please.");
    waits.state = Some(Delivery::Received);
    let mut late = said(613, None, 3, "Run the full matrix.");
    late.state = Some(Delivery::Expired);
    let mut taken = said(614, None, 0, "Forget the last one.");
    (taken.state, taken.taken_back) = (Some(Delivery::Expired), true);
    let done = "All 31 codes are in the table now. I added the missing one to the guide too.";
    state.history = vec![
        taken,
        late,
        waits,
        aside(
            611,
            6,
            "Stop at the first one that you find.",
            Delivery::Expired,
        ),
        aside(610, 8, "Look in the old folder too.", Delivery::Ready),
        answers(said(609, Some(WITH), 2 * HOUR, done), asked.id),
        picture,
        asked,
        said(
            605,
            Some("frontend@laptop"),
            5 * HOUR,
            "All twelve targets build. The Windows one needs a newer SDK.",
        ),
        answers(said(604, Some(WITH), 24 * HOUR, REPORT), first.id),
        said(603, None, 25 * HOUR, "Take your time."),
        answers(
            said(
                602,
                Some(WITH),
                49 * HOUR,
                "I look at all handlers now. This takes about **20 minutes**.",
            ),
            first.id,
        ),
        first,
    ];
    let agent = &mut state.status.machines[0].agents[0];
    agent.status = AgentStatus::Working;
    agent.activity = "Bash: cargo test routes".into();
    agent.since = now() - 3 * MINUTE;
    state.status.approvals.clear();
    state
}

/// The agent stopped because the limit of its plan is reached.
pub fn stopped() -> State {
    let mut state = chat();
    let machine = &mut state.status.machines[0];
    machine.agents[0].status = AgentStatus::Idle;
    let kind = "rate_limit".into();
    let last = LastTurn {
        end: TurnEnd::Error { kind, until: None },
        at: now() - 12 * MINUTE,
    };
    let facts = machine.facts.get_or_insert_default();
    facts.turns.insert(machine.agents[0].name.clone(), last);
    state
}

pub fn transfers() -> State {
    let mut state = data::busy();
    let one = |id, done, failed, cancelled, name: &str| Transfer {
        id,
        direction: murmur_proto::Direction::Receiving,
        what: murmur_proto::Moving::File,
        machine: "laptop".parse().unwrap(),
        name: name.into(),
        done,
        total: 48_300_000,
        failed,
        picture: None,
        set: None,
        cancelled,
        why: None,
    };
    state.status.transfers = vec![
        one(81, 20_000_000, false, false, "murmur-0.1.0-x86_64.tar.zst"),
        one(82, 9_000_000, true, false, "bench results.html"),
        one(83, 4_000_000, true, true, "video of the page.mp4"),
        one(84, 48_300_000, false, false, "notes.md"),
    ];
    state
}

/// What the daemon answers, if it is about one of these.
pub fn answer(request: &Request, state: &mut State) -> Option<Reply> {
    match request {
        Request::Messages(MessageAsk::TakeBack { messages }) => {
            for item in &mut state.history {
                item.taken_back |= messages.contains(&item.id);
            }
            Some(Reply::Done)
        }
        Request::Messages(MessageAsk::Again { messages, text }) => {
            let mut sent = Vec::new();
            for old in messages {
                let found = state.history.iter_mut().find(|item| item.id == *old)?;
                found.taken_back = true;
                let mut new = found.clone();
                new.id.sequence += 300;
                new.timestamp.millis = now();
                (new.taken_back, new.state) = (false, Some(Delivery::Received));
                let mut to = None;
                change(&mut new, |message| {
                    message.text = text.clone().unwrap_or(message.text.clone());
                    to = Some(message.to.clone());
                });
                sent.push(Sent {
                    id: new.id,
                    to: to?,
                    state: Delivery::Received,
                });
                state.history.insert(0, new);
            }
            Some(Reply::Sent { messages: sent })
        }
        Request::Subagents(SubagentAsk::Tell { .. }) => Some(Reply::Sent {
            messages: Vec::new(),
        }),
        Request::Transfers(ask) => {
            let (TransferAsk::Cancel { id } | TransferAsk::Again { id }) = ask;
            let is_again = matches!(ask, TransferAsk::Again { .. });
            let all = &mut state.status.transfers;
            let one = all.iter_mut().find(|one| one.id == *id)?;
            (one.failed, one.cancelled) = (!is_again, !is_again);
            Some(Reply::Done)
        }
        _ => None,
    }
}
