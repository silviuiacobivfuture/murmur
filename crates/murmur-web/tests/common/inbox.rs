//! What waits in all rooms, as the real daemon lists it, and states of it to
//! look at.

use murmur_proto::{
    Answer, Ask, Choice, Dialog, EntryId, Event, InboxItem, Item, Leading, Offer, Permission,
    Question, Reply, Request, Role, RoleRequest, Waiting,
};

use super::{
    World,
    data::{self, MINUTE, label, now},
    people::HOME,
};

/// What blocks an agent first, then answers that were not read, oldest first.
pub fn list(world: &World) -> Reply {
    let (mut blocking, mut answers) = (Vec::new(), Vec::new());
    for (id, one) in worlds(world) {
        let status = &one.status;
        let Some(name) = &status.room else {
            continue;
        };
        let entry = |since: u64, what| {
            let item = InboxItem {
                room: id.into(),
                room_name: name.clone(),
                what,
            };
            (since, item)
        };
        let time = |item: &Item| item.timestamp.millis;
        for item in status.approvals.iter().cloned() {
            blocking.push(entry(time(&item), Waiting::Approval { item }));
        }
        for change in status.changes.iter().cloned() {
            blocking.push(entry(change.at, Waiting::Change { change }));
        }
        for item in status.questions.iter().cloned() {
            blocking.push(entry(time(&item), Waiting::Question { item }));
        }
        for item in status.dialogs.iter().cloned() {
            blocking.push(entry(time(&item), Waiting::Dialog { item }));
        }
        for request in status.role_requests.iter().cloned() {
            blocking.push(entry(request.at, Waiting::Role { request }));
        }
        if let Leading::Away { agent, since, .. } = &status.roles.leading {
            let (agent, since) = (agent.clone(), *since);
            blocking.push(entry(since, Waiting::Leaderless { agent, since }));
        }
        for (since, what) in super::board::waiting(status) {
            blocking.push(entry(since, what));
        }
        for item in one.history.iter().filter(|item| is_unread(one, item)) {
            answers.push(entry(time(item), Waiting::Answer { item: item.clone() }));
        }
    }
    blocking.sort_by_key(|(since, _)| *since);
    answers.sort_by_key(|(since, _)| *since);
    let items = blocking.into_iter().chain(answers);
    Reply::Inbox {
        items: items.map(|(_, item)| item).collect(),
        more: false,
    }
}

fn worlds(world: &World) -> impl Iterator<Item = (&str, &World)> {
    let others = world.elsewhere.iter().map(|(id, one)| (id.as_str(), one));
    [(HOME, world)].into_iter().chain(others)
}

fn is_unread(world: &World, item: &Item) -> bool {
    let is_read = |request: &Request| match request {
        Request::MarkRead { answers } => answers.contains(&item.id),
        _ => false,
    };
    matches!(item.event, Event::Answer(_)) && !world.asked.iter().any(is_read)
}

fn answer(n: u64, author: (u8, &str), from: &str, minutes: u64, text: &str) -> Item {
    let answer = Answer {
        from: label(from),
        to: EntryId {
            author: data::id(1),
            sequence: 1,
        },
        group: None,
        text: text.into(),
    };
    data::event(n, author, minutes, Event::Answer(answer))
}

fn question(n: u64, author: (u8, &str), from: &str, minutes: u64, text: &str) -> Item {
    let question = Question {
        from: label(from),
        text: text.into(),
        why: "The numbers of November depend on it".into(),
        options: vec!["Round them".into(), "Keep every digit".into()],
    };
    data::event(n, author, minutes, Event::Question(question))
}

fn clear(world: &mut World) {
    let status = &mut world.status;
    status.approvals.clear();
    status.questions.clear();
    status.dialogs.clear();
    status.role_requests.clear();
    status.roles.leading = Leading::Here;
    let answers = |item: &Item| matches!(item.event, Event::Answer(_));
    world.history.retain(|item| !answers(item));
}

/// Tells each room how much waits in the others.
fn count(world: &mut World) {
    let size = |world: &World| {
        let status = &world.status;
        let away = usize::from(matches!(status.roles.leading, Leading::Away { .. }));
        let open = status.approvals.len() + status.questions.len() + status.dialogs.len();
        open + status.role_requests.len() + away
    };
    let sizes: Vec<_> = worlds(world)
        .map(|(id, one)| (id.to_owned(), size(one)))
        .collect();
    let mut all = vec![&mut world.status];
    all.extend(world.elsewhere.iter_mut().map(|(_, one)| &mut one.status));
    for room in all.into_iter().flat_map(|status| &mut status.rooms) {
        let own = sizes.iter().find(|(id, _)| *id == room.id);
        room.waiting = own.map_or(0, |(_, size)| *size);
    }
}

fn dialog(n: u64, ask: Ask) -> Item {
    let from = label("docs");
    data::event(n, (3, "laptop"), 2, Event::Dialog(Dialog { from, ask }))
}

/// Changes what waits, by the name of a state. Whether there is one.
pub fn play(state: &str, world: &mut World) -> bool {
    match state {
        "nothing" => {
            clear(world);
            world.elsewhere.iter_mut().for_each(|(_, one)| clear(one));
        }
        "answers" => {
            let text = "The changelog is ready. Two entries still need a decision: whether the new limit counts as a fix, and who gets the credit for the Windows build.";
            let first = answer(301, (1, "station"), "release-notes", 14, text);
            world.history.insert(0, first);
            for (_, office) in &mut world.elsewhere {
                let text = "November is done: 41 pages, all numbers checked.";
                let one = answer(302, (1, "station"), "reports", 4, text);
                office.history.insert(0, one);
            }
        }
        "office-asks" => {
            for (_, office) in &mut world.elsewhere {
                let text = "Should the report round the numbers?";
                let asked = question(303, (1, "station"), "reports", 8, text);
                office.status.questions.push(asked);
            }
        }
        "many" => {
            for n in 0..14 {
                let text = format!("Part {n} is ready for a look. Please check the numbers.");
                let to = (3, "docs@laptop");
                let item = data::message(400 + n, (2, "build-box", "bench"), to, 60 - n, &text);
                world.status.approvals.push(item);
                let one = answer(500 + n, (2, "build-box"), "nightly", 90 - n, &text);
                world.history.insert(0, one);
            }
        }
        "long" => {
            let long = "a-very-long-name-for-an-agent-that-somebody-really-gave-it-once";
            world.status.machines[0].agents[0].name = label(long);
            let to = format!("{long}@station");
            let text = "word ".repeat(400);
            let item = data::message(601, (2, "build-box", long), (1, &to), 9, &text);
            world.status.approvals.push(item);
            world
                .history
                .insert(0, answer(602, (1, "station"), long, 5, &text));
            let name = label("the-room-for-everything-around-the-yearly-report-of-the-shop");
            for (_, one) in &mut world.elsewhere {
                one.status.room = Some(name.clone());
            }
            let mut all = vec![&mut world.status];
            all.extend(world.elsewhere.iter_mut().map(|(_, one)| &mut one.status));
            for status in all {
                status.rooms[1].name = name.clone();
            }
        }
        "rare" => {
            let offer = |label: &str| Offer {
                label: label.into(),
                description: String::new(),
            };
            let choice = Choice {
                text: "Which blue should the links have?".into(),
                header: "Colour".into(),
                options: vec![offer("Dark"), offer("Light")],
                several: false,
            };
            let permission = Permission {
                tool: "Bash".into(),
                detail: "cargo build --release".into(),
                is_cut: false,
            };
            let status = &mut world.status;
            status
                .dialogs
                .push(dialog(701, Ask::Questions(vec![choice])));
            status
                .dialogs
                .push(dialog(702, Ask::Permission(permission)));
            status.role_requests.push(RoleRequest {
                id: EntryId {
                    author: data::id(3),
                    sequence: 703,
                },
                role: Role::Main,
                from: label("laptop"),
                holder: label("station"),
                to: label("laptop"),
                at: now() - MINUTE,
                holder_accepted: false,
                receiver_accepted: false,
                is_side: true,
                is_page: true,
                holder_away: false,
            });
            for (_, office) in &mut world.elsewhere {
                office.status.roles.leading = Leading::Away {
                    missing: None,
                    agent: "docs@laptop".parse().unwrap(),
                    since: now() - 5 * MINUTE,
                    restartable: false,
                    failure: None,
                };
            }
        }
        _ => return false,
    }
    count(world);
    true
}
