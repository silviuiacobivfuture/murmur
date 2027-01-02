//! Agents of one name on two machines, which only the machine tells apart.

use murmur_core::{Policy, PolicySource, Resolved};
use murmur_proto::{AgentInfo, AgentStatus, Answer, Delivery, EntryId, Event, Question, Reason};

use super::{
    State,
    data::{self, BUILD, DESK, LAPTOP, Letter, MINUTE, item, letter, now},
};

fn agent(name: &str, title: &str, activity: &str) -> AgentInfo {
    AgentInfo {
        name: name.parse().unwrap(),
        title: title.into(),
        status: AgentStatus::Working,
        policy: Resolved {
            policy: Policy::Ask,
            source: PolicySource::Default,
        },
        folder: format!("/home/dev/projects/{name}"),
        activity: activity.into(),
        since: now() - 9 * MINUTE,
        joined: 0,
        hue: None,
    }
}

/// `reviewer` has the same title on two machines, `nightly` has none and is on
/// two as well, and one title is longer than any line.
pub fn twins() -> State {
    let mut state = data::busy();
    let long = "Move the shop to the new way of paying without losing a single order";
    state.status.machines[1].agents.extend([
        agent("reviewer", "Code reviewer", "Comparing the answers of both"),
        agent("nightly", "", "Reading the results of last night"),
        agent("shop", long, "Writing the last test"),
    ]);
    state.status.machines[2]
        .agents
        .push(agent("nightly", "", "Building everything again"));
    let said = |n, minutes, from, on, to, text| {
        let written = Letter {
            from,
            on,
            to,
            group: None,
            text,
            state: Delivery::Delivered,
        };
        letter(n, minutes * MINUTE, &written)
    };
    let nightly = Some("nightly");
    state.history.extend([
        said(
            501,
            2,
            nightly,
            "laptop",
            "reviewer@desk",
            "All of it passed here.",
        ),
        said(
            502,
            4,
            nightly,
            "build-box",
            "reviewer@desk",
            "Two targets fail here.",
        ),
        said(
            503,
            7,
            None,
            "desk",
            "reviewer@laptop",
            "Which of the two answers is right?",
        ),
        said(
            504,
            11,
            Some("shop"),
            "laptop",
            "docs@desk",
            "Orders are safe now.",
        ),
        item(
            LAPTOP,
            "laptop",
            506,
            MINUTE,
            Event::Answer(Answer {
                from: "nightly".parse().unwrap(),
                to: EntryId {
                    author: DESK,
                    sequence: 503,
                },
                group: None,
                text: "Done. Everything passed on this machine.".into(),
            }),
        ),
    ]);
    state
        .history
        .sort_by_key(|item| std::cmp::Reverse(item.timestamp));
    let mut asked = letter(
        507,
        MINUTE,
        &Letter {
            from: nightly,
            on: "build-box",
            to: "nightly@laptop",
            group: None,
            text: "Please run the two that fail here as well.",
            state: Delivery::AwaitingApproval,
        },
    );
    asked.reason = Some(Reason {
        why: "They fail only on this machine".into(),
        next: "I compare both results".into(),
        ..Reason::default()
    });
    debug_assert_eq!(asked.id.author, BUILD);
    state.status.approvals = vec![asked];
    state.status.questions = vec![item(
        LAPTOP,
        "laptop",
        508,
        3 * MINUTE,
        Event::Question(Question {
            from: "reviewer".parse().unwrap(),
            text: "Shall I keep the old answers for one more release?".into(),
            why: "Two apps still read them".into(),
            options: vec!["Keep them".into(), "Remove them".into()],
        }),
    )];
    let members = ["nightly@laptop", "nightly@build-box", "reviewer@laptop"];
    let members = members.iter().map(|name| murmur_proto::Work {
        agent: name.parse().unwrap(),
        roles: vec![murmur_proto::WorkRole::Worker],
        project: Some("WEB".into()),
        counts: true,
    });
    state.status.settings.agents.extend(members);
    state
}
