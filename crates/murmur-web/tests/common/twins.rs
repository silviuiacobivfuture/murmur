//! Agents of one name on two machines, which only the machine tells apart.

use murmur_core::{Policy, PolicySource, Resolved};
use murmur_proto::{AgentInfo, AgentStatus, Answer, Delivery, Event, Item, Question, Reason};

use super::{
    World,
    data::{MINUTE, event, label, message, now},
};

fn agent(name: &str, title: &str, activity: &str) -> AgentInfo {
    AgentInfo {
        name: label(name),
        title: title.into(),
        status: AgentStatus::Working,
        policy: Resolved {
            policy: Policy::Ask,
            source: PolicySource::Default,
        },
        folder: format!("~/code/{name}"),
        activity: activity.into(),
        since: now() - 9 * MINUTE,
        joined: 0,
        hue: None,
    }
}

fn said(n: u64, from: (u8, &str, &str), to: (u8, &str), minutes: u64, text: &str) -> Item {
    let mut item = message(n, from, to, minutes, text);
    item.state = Some(Delivery::Delivered);
    item
}

/// `nightly` has no title and is on two machines, `api-review` has the same
/// title on two machines, and one title is longer than any line.
pub fn twins(world: &mut World) {
    let long = "Move the shop to the new way of paying without losing a single order";
    world.status.machines[2].agents.extend([
        agent("nightly", "", "Reading the results of last night"),
        agent("api-review", "API review", "Comparing the answers of both"),
        agent("shop", long, "Writing the last test"),
    ]);
    let hour = 60 * MINUTE;
    world.history.extend([
        said(
            501,
            (3, "laptop", "nightly"),
            (1, "api-review@station"),
            2,
            "All of it passed here.",
        ),
        said(
            502,
            (2, "build-box", "nightly"),
            (1, "api-review@station"),
            4,
            "Two targets fail here.",
        ),
        said(
            503,
            (1, "station", ""),
            (3, "api-review@laptop"),
            7,
            "Which of the two answers is right?",
        ),
        said(
            504,
            (3, "laptop", "shop"),
            (1, "release-notes@station"),
            11,
            "Orders are safe now.",
        ),
        said(
            505,
            (3, "laptop", ""),
            (1, "api-review@station"),
            hour / MINUTE,
            "Start with the errors.",
        ),
        event(
            506,
            (3, "laptop"),
            1,
            Event::Answer(Answer {
                from: label("nightly"),
                text: "Done. Everything passed on this machine.".into(),
                to: murmur_proto::EntryId {
                    author: super::data::id(1),
                    sequence: 505,
                },
                group: None,
            }),
        ),
    ]);
    world
        .history
        .sort_by_key(|item| std::cmp::Reverse(item.timestamp));
    let mut asked = message(
        507,
        (2, "build-box", "nightly"),
        (3, "nightly@laptop"),
        1,
        "Please run the two that fail here as well.",
    );
    asked.reason = Some(Reason {
        why: "They fail only on this machine".into(),
        next: "I compare both results".into(),
        ..Reason::default()
    });
    world.status.approvals = vec![asked];
    world.status.questions = vec![event(
        508,
        (3, "laptop"),
        3,
        Event::Question(Question {
            from: label("api-review"),
            text: "Shall I keep the old answers for one more release?".into(),
            why: "Two apps still read them".into(),
            options: vec!["Keep them".into(), "Remove them".into()],
        }),
    )];
    let web = |agent: &str| murmur_proto::Work {
        agent: agent.parse().unwrap(),
        roles: vec![murmur_proto::WorkRole::Worker],
        project: Some("WEB".into()),
        counts: true,
    };
    let agents = &mut world.status.settings.agents;
    agents.retain(|work| work.agent.agent.as_str() != "nightly");
    agents.extend([web("nightly@laptop"), web("nightly@build-box")]);
}
