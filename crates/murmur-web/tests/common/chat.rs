//! A conversation with everything that a message can be, and what the daemon does when
//! the Human takes one back or writes it again.

use murmur_proto::{
    AgentStatus, Attachment, Delivery, Direction, EndedSubagent, Event, Item, LastTurn, MessageAsk,
    Moving, NamedSubagent, Packed, Reply, Sent, SubagentAsk, SubagentEnd, Transfer, TransferAsk,
    TurnEnd,
};

use super::{
    World,
    data::{self, MINUTE, id, label, message, now},
};

/// A drawing of a page to sign in.
const PICTURE: &str = "iVBORw0KGgoAAAANSUhEUgAAAUAAAADICAIAAAAWZq/8AAACXklEQVR42u3dsQmAMBBA0ewh2Nm4iJUDCFnYKcTKEYJdOhcIghcfvAku+eVxac47EFQyAhAwIGBAwCBgQMCAgAEBg4ABAQMCBgEDAgYEDAgYBAwIGBAwIGAQMCBgQMAgYEDAgIABAYOAgQ8GXMoNBCVgEDAgYEDAIGBAwICAAQGDgAEBAwIGAQMCBgQMCBgEDAgYEDAgYBAwIGBAwCBgQMCAgAEBg4ABAQMCBgQMAgb+F/CybnRMWgJGwAgYAQtYwAhYwAIWMAJGwAgYAQtYwAhYwAgYASNgAQsYAQtYwAJGwAgYASNgAQsYAQtYwALGQj8I2BRAwICAAQGDgAEBAwIGBAwCBgQMCBgEDAgYEDAgYBDwO47zgm4IGAQsYBCwgEHAAkbAAgYBCxgELGAQsIARsIBBwAIGAQsYAQsYBCxgELCAQcACRsACBgELGAQsYBAwCFjAIGABg4AFjIAFDAIWMAhYwCBgASNgAYOAHTcDx80AAQMCBgEDAgYEDAgYBAwIGBAwIGAQsGUGLDMIGAQsYBCwgEHAAkbAAgYBCxgELGAQsCdHwAIGAQsYBCxgBCxgELCAQcACBgELGAELGAQsYBCwgEHAIGABg4AFDAIWMAIWMAhYwCBgAYOABYyABQwCdtwMHDcDBAwIGAQMCBgQMCBgEDAgYCB6wMM48fAREbCAEbCABYyABSxgBCxgELCAEbCABYyABSxgBCxgELCAEbCABYyABQwCFjACFrCAEbCABYyABQwCFjACFrCAEbBoBYyABYyAAQEDAgYEDAIGBAwIGBAwCBgQMNCgAlR2Ov4KGHMUAAAAAElFTkSuQmCC";
const PICTURE_HASH: [u8; 32] = [0xee; 32];
const HOUR: u64 = 60;
const API: (u8, &str) = (1, "api-review@station");
const YOU: (u8, &str, &str) = (1, "station", "");
const AGENT: (u8, &str, &str) = (1, "station", "api-review");
const REPORT: &str = "# Error codes\n\nI compared **all handlers** with the guide. Two codes are missing there, see `routes.rs`:\n\n- `token_expired` in *login*\n- `too_many_requests` in the refunds\n  - it also needs a `Retry-After`\n\n1. First I add them to the guide.\n2. Then nightly@build-box runs the full matrix.\n\n| Handler | Codes | Missing |\n|---|---|---|\n| login | 4 | 1 |\n| refunds and invoices | 12 | 1 |\n\n```rust\npub fn status(code: Code) -> StatusCode {\n    match code { Code::TokenExpired => StatusCode::UNAUTHORIZED, Code::TooMany => StatusCode::TOO_MANY_REQUESTS }\n}\n```\n\n> A code that is not in the guide is a bug.\n\nMore is in [the standard](https://www.rfc-editor.org/rfc/rfc9110#status.codes) and at https://example.com/codes.";

pub fn said(n: u64, from: (u8, &str, &str), to: (u8, &str), minutes: u64, text: &str) -> Item {
    let mut item = message(n, from, to, minutes, text);
    item.state = Some(Delivery::Delivered);
    item
}

fn change(item: &mut Item, with: impl FnOnce(&mut murmur_proto::Message)) {
    if let Event::Message(message) = &mut item.event {
        with(message);
    }
}

fn to_subagent(n: u64, minutes: u64, text: &str, state: Delivery) -> Item {
    let mut item = said(n, YOU, API, minutes, text);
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

pub fn chat(world: &mut World) {
    let answer = |mut item: Item, to: u64| {
        change(&mut item, |message| {
            message.reply_to = Some(murmur_proto::EntryId {
                author: id(1),
                sequence: to,
            });
        });
        item
    };
    let mut picture = said(608, YOU, API, 3 * HOUR, "It looks like this.");
    change(&mut picture, |message| {
        message.attachments = vec![
            Attachment {
                hash: PICTURE_HASH,
                name: "login page.png".into(),
                size: 184_000,
                media_type: "image/png".into(),
            },
            Attachment {
                hash: super::data::LOG_HASH,
                name: "answers of the server.log".into(),
                size: 21_000,
                media_type: "text/plain".into(),
            },
        ];
    });
    let mut waits = said(612, YOU, API, 4, "Also check studio, please.");
    waits.state = Some(Delivery::Received);
    let mut late = said(613, YOU, API, 3, "Run the full matrix.");
    late.state = Some(Delivery::Expired);
    let mut taken = said(614, YOU, API, 2, "Forget the last one.");
    (taken.state, taken.taken_back) = (Some(Delivery::Expired), true);
    world.history = vec![
        said(
            601,
            YOU,
            API,
            50 * HOUR,
            "Which error codes does the guide not have?",
        ),
        answer(
            said(
                602,
                AGENT,
                API,
                49 * HOUR,
                "I look at all handlers now. This takes about **20 minutes**.",
            ),
            601,
        ),
        said(603, YOU, API, 25 * HOUR, "Take your time."),
        answer(said(604, AGENT, API, 24 * HOUR, REPORT), 601),
        said(
            605,
            (2, "build-box", "nightly"),
            API,
            5 * HOUR,
            "All twelve targets build. The Windows one needs a newer SDK.",
        ),
        said(
            606,
            AGENT,
            (2, "nightly@build-box"),
            4 * HOUR + 30,
            "Then please run the matrix for `routes.rs` only.",
        ),
        said(
            607,
            YOU,
            API,
            3 * HOUR + 1,
            "The page shows `token_expired` to people. That is not nice.",
        ),
        picture,
        answer(
            said(
                609,
                AGENT,
                API,
                2 * HOUR,
                "All 31 codes are in the table now. I added the missing one to the guide too.",
            ),
            607,
        ),
        to_subagent(610, 8, "Look in the old folder too.", Delivery::Ready),
        to_subagent(
            611,
            6,
            "Stop at the first one that you find.",
            Delivery::Expired,
        ),
        waits,
        late,
        taken,
    ];
    world.history.reverse();
    let agent = &mut world.status.machines[0].agents[0];
    agent.status = AgentStatus::Working;
    agent.activity = "Bash: cargo test routes".into();
    agent.since = now() - 3 * MINUTE;
    world.status.approvals.clear();
}

/// The agent stopped because the limit of its plan is reached.
pub fn stopped(world: &mut World) {
    let machine = &mut world.status.machines[0];
    let agent = &mut machine.agents[0];
    agent.status = AgentStatus::Idle;
    let ended = EndedSubagent {
        id: "sub611".into(),
        kind: "Explore".into(),
        task: "Find the login code".into(),
        since: now() - 9 * MINUTE,
        at: now() - 5 * MINUTE,
        how: SubagentEnd::Done,
        said: "Found it in login.rs.".into(),
    };
    let facts = machine.facts.as_mut().unwrap();
    facts
        .ended_subagents
        .insert(agent.name.clone(), vec![ended]);
    let end = TurnEnd::Error {
        kind: "rate_limit".into(),
        until: None,
    };
    let last = LastTurn {
        end,
        at: now() - 12 * MINUTE,
    };
    facts.turns.insert(agent.name.clone(), last);
}

pub fn transfers(world: &mut World) {
    let one = |id: u64, done: u64, failed: bool, cancelled: bool, name: &str| Transfer {
        id,
        name: name.into(),
        failed,
        cancelled,
        ..transfer(done)
    };
    world.status.transfers = vec![
        one(81, 20_000_000, false, false, "murmur-0.1.0-x86_64.tar.zst"),
        one(82, 9_000_000, true, false, "bench results.html"),
        one(83, 4_000_000, true, true, "video of the page.mp4"),
        one(84, 48_300_000, false, false, "notes.md"),
    ];
}

/// What the daemon answers, if it is about one of these.
pub fn answer(request: &murmur_proto::Request, world: &mut World) -> Option<Reply> {
    use murmur_proto::Request;
    match request {
        Request::Messages(MessageAsk::TakeBack { messages }) => {
            for item in &mut world.history {
                item.taken_back |= messages.contains(&item.id);
            }
            Some(Reply::Done)
        }
        Request::Messages(MessageAsk::Again { messages, text }) => {
            let mut sent = Vec::new();
            for (place, old) in messages.iter().enumerate() {
                let found = world.history.iter_mut().find(|item| item.id == *old)?;
                found.taken_back = true;
                let mut new = found.clone();
                new.id.sequence = 900 + world.history.len() as u64 + place as u64;
                new.timestamp.millis = now();
                (new.taken_back, new.state) = (false, Some(Delivery::Received));
                change(&mut new, |message| {
                    message.text = text.clone().unwrap_or(message.text.clone());
                });
                let Event::Message(message) = &new.event else {
                    return None;
                };
                sent.push(Sent {
                    id: new.id,
                    to: message.to.clone(),
                    state: Delivery::Received,
                });
                world.history.insert(0, new);
            }
            Some(Reply::Sent { messages: sent })
        }
        Request::Subagents(SubagentAsk::Tell { agent, .. }) => Some(Reply::Sent {
            messages: vec![Sent {
                id: murmur_proto::EntryId {
                    author: id(1),
                    sequence: 990,
                },
                to: agent.clone(),
                state: Delivery::Received,
            }],
        }),
        Request::Transfers(ask) => {
            let (TransferAsk::Cancel { id } | TransferAsk::Again { id }) = ask;
            let is_again = matches!(ask, TransferAsk::Again { .. });
            let all = &mut world.status.transfers;
            let one = all.iter_mut().find(|one| one.id == *id)?;
            (one.failed, one.cancelled) = (!is_again, !is_again);
            Some(Reply::Done)
        }
        _ => None,
    }
}

pub fn picture(hash: &[u8; 32]) -> Option<murmur_proto::Picture> {
    (*hash == PICTURE_HASH).then(|| murmur_proto::Picture {
        width: 320,
        height: 200,
        data: PICTURE.into(),
    })
}

pub fn play(name: &str, world: &mut World) -> bool {
    match name {
        "chat" => chat(world),
        "files" => super::files::show(world),
        "removed" => removed(world),
        "looks" => super::people::looks(world, "api-review@station"),
        "looks theirs" => super::people::looks(world, "docs@laptop"),
        "stopped" => stopped(world),
        "transfers" => transfers(world),
        _ => return false,
    }
    true
}

/// Two agents that are not in the room any more. One had a message that still waited,
/// and another that was denied before.
fn removed(world: &mut World) {
    const GONE: (u8, &str) = (1, "a1-lp@station");
    let entry = |sequence| murmur_proto::EntryId {
        author: id(1),
        sequence,
    };
    let rejected = |n, minutes, text| {
        let mut item = said(n, YOU, GONE, minutes, text);
        item.state = Some(Delivery::Rejected);
        item
    };
    let progress = |n, minutes, sequence| {
        let message = entry(sequence);
        let state = Delivery::Rejected;
        data::event(
            n,
            (1, "station"),
            minutes,
            Event::Progress { message, state },
        )
    };
    let agent = label("a1-lp");
    let dismissed = Event::AgentDismissed {
        machine: id(1),
        agent,
    };
    world.history.extend([
        said(701, YOU, GONE, 300, "Please read the price list once more."),
        said(
            702,
            (1, "station", "a1-lp"),
            (1, "release-notes@station"),
            290,
            "The price list has two prices for the same cup. Which one counts?",
        ),
        rejected(703, 280, "Use the lower one."),
        progress(704, 279, 703),
        rejected(705, 200, "Then write the page for it."),
        data::event(706, (1, "station"), 190, dismissed),
        progress(707, 190, 705),
        said(
            708,
            YOU,
            (1, "the-agent-with-a-very-long-name@station"),
            4000,
            "Good morning",
        ),
    ]);
    world
        .history
        .sort_by_key(|item| std::cmp::Reverse(item.timestamp));
}

pub fn preview(hash: &[u8; 32]) -> Reply {
    // Only what starts with this is a picture.
    let small = (hash[0] == 7).then(data::picture);
    let picture = small.or_else(|| picture(hash));
    Reply::Preview { picture }
}

pub fn transfer(done: u64) -> Transfer {
    Transfer {
        picture: None,
        set: None,
        cancelled: false,
        why: None,
        id: 71,
        direction: Direction::Receiving,
        what: Moving::File,
        machine: label("build-box"),
        name: "murmur-0.1.0-x86_64.tar.zst".into(),
        done,
        total: 48_300_000,
        failed: false,
    }
}
