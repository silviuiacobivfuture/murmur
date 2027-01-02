//! Who may ask for what, and what passes between versions, in words. If a line
//! here has to change, somebody gets to do more or less than before: say so in
//! docs/ARCHITECTURE.md.
#![allow(clippy::unwrap_used, clippy::panic)]

use murmur_proto::{
    DialogReply, Event, Needs, Packed, Passage, PeerAsk, PeerMessage, Request, TaskAct, TaskPart,
    TaskState,
};
use serde_json::Value;

/// Other forms of requests whose rule depends on what is in them.
const MORE: &str = r#"{"request":"send","from":{"agent":"api"},"to":"@shop","text":"t","files":[],"reply_to":null}
{"request":"decide","message":{"author":[ID],"sequence":3},"allow":false,"note":" "}
{"request":"decide","message":{"author":[ID],"sequence":3},"allow":false,"note":"no"}
{"request":"decide","message":{"author":[ID],"sequence":3},"allow":true}
{"request":"answer_dialog","dialog":{"author":[ID],"sequence":3},"reply":{"allow":false}}
{"request":"answer_dialog","dialog":{"author":[ID],"sequence":3},"reply":{"allow":true}}
{"request":"answer_role","id":{"author":[ID],"sequence":3},"allow":false}
{"request":"enable_agent","claude_session":"c","name":null,"title":null,"folder":"/a","switch":false}
{"request":"context","ask":"set","from":{"agent":"api"},"of":"room","text":"t"}
{"request":"context","ask":"propose","from":{"agent":"api"},"of":"room","way":"add","text":"t"}
{"request":"context","ask":"refuse","id":{"author":[ID],"sequence":3},"note":" "}
{"request":"dismiss_agent","agent":{"agent":"api","machine":"desk"},"next":{"agent":{"agent":"web","machine":"desk"}}}
{"request":"dismiss_agent","agent":{"agent":"api","machine":"desk"},"next":"nobody"}"#;

/// `rules.txt` has one line for each request in `frozen/requests.txt`.
#[test]
fn every_request_has_its_rule() {
    let mut found = String::new();
    let more = MORE.replace("ID", &["1"; 32].join(","));
    for line in include_str!("frozen/requests.txt")
        .lines()
        .chain(more.lines())
    {
        let request: Request = serde_json::from_str(line).unwrap();
        let rule = request.rule();
        let json: Value = serde_json::from_str(line).unwrap();
        let word = |key: &str| json[key].as_str().unwrap_or_default().to_owned();
        let mut name = format!("{} {}", word("request"), word("ask"));
        // Where it depends on what is in it.
        for key in ["allow", "switch", "from", "note", "reply", "around", "next"] {
            if let Some(value) = json.get(key).filter(|_| depends(&request)) {
                name += &format!(" {key}={value}");
            }
        }
        let needs = format!("{:?}", rule.needs).to_lowercase();
        let passage = format!("{:?}", rule.passage).to_lowercase();
        let manages = if rule.manages { " manages" } else { "" };
        found += &format!("{}: {needs} {passage}{manages}\n", name.trim_end());
    }
    let mut lines: Vec<_> = found.lines().collect();
    lines.sort_unstable();
    lines.dedup();
    let expected: Vec<_> = include_str!("rules.txt").lines().collect();
    for (found, expected) in lines.iter().zip(&expected) {
        assert_eq!(found, expected);
    }
    assert_eq!(lines.len(), expected.len(), "{lines:#?}");
}

fn depends(request: &Request) -> bool {
    matches!(
        request,
        Request::Send { .. }
            | Request::Decide { .. }
            | Request::AnswerDialog { .. }
            | Request::People(murmur_proto::PeopleAsk::Around(_))
            | Request::AnswerRole { .. }
            | Request::DismissAgent { .. }
            | Request::EnableAgent { .. }
            | Request::Task(murmur_proto::TaskAsk::Act { .. } | murmur_proto::TaskAsk::Plan { .. })
            | Request::Change(murmur_proto::ChangeAsk::Answer { .. })
            | Request::Context(
                murmur_proto::ContextAsk::Set { .. }
                    | murmur_proto::ContextAsk::Propose { .. }
                    | murmur_proto::ContextAsk::Refuse { .. }
            )
    )
}

/// What protects the Human is never open to a program, whatever else changes.
#[test]
fn nothing_that_loosens_is_open() {
    for line in [
        r#"{"request":"set_policy","scope":{"machine":"desk"},"policy":"auto"}"#,
        r#"{"request":"enable_agent","claude_session":"c","name":null,"title":null,"folder":"/a","switch":true}"#,
    ] {
        let request: Request = serde_json::from_str(line).unwrap();
        assert_eq!(request.rule().needs, Needs::Human, "{line}");
    }
}

/// Nothing of the work passes, and all that is needed to mend it does.
#[test]
fn every_event_and_message_has_its_passage() {
    let mut found = Vec::new();
    for line in include_str!("frozen/events.txt").lines() {
        let event: Event = serde_json::from_str(line).unwrap();
        let json: Value = serde_json::from_str(line).unwrap();
        let mut name = json.as_object().unwrap().keys().next().unwrap().clone();
        if let Event::Order { .. } = event {
            let order = &json["order"]["order"];
            let kind = order
                .as_object()
                .map(|order| order.keys().next().unwrap().clone());
            name += &format!(
                " {}",
                kind.unwrap_or_else(|| order.as_str().unwrap().into())
            );
        }
        found.push(format!("{name}: {:?}", event.passage()).to_lowercase());
    }
    found.sort_unstable();
    found.dedup();
    let expected: Vec<_> = include_str!("passages.txt").lines().collect();
    assert_eq!(found, expected);

    let secret = PeerMessage::Secret(Packed::raw(String::new()));
    let tasks = PeerMessage::Tasks(Packed::raw(String::new()));
    let pin = PeerMessage::Pin {
        changed: 1,
        hash: None,
    };
    let facts = PeerMessage::Facts(String::new());
    assert_eq!(secret.passage(), Passage::Waits);
    assert_eq!(tasks.passage(), Passage::Waits);
    assert_eq!(pin.passage(), Passage::Passes);
    assert_eq!(facts.passage(), Passage::Passes);
    assert_eq!(PeerAsk::Work(String::new()).passage(), Passage::Refused);
}

/// Saying no keeps the Human safe, whatever version runs where.
#[test]
fn every_no_passes_between_versions() {
    let id = murmur_proto::EntryId {
        author: murmur_core::MachineId([1; 32]),
        sequence: 3,
    };
    let answers = |allow| {
        [
            Event::Decision { message: id, allow },
            Event::DialogAnswer {
                dialog: id,
                reply: DialogReply::Allow(allow),
            },
            Event::RoleAnswered {
                request: id,
                allow,
                page: false,
            },
        ]
    };
    assert!(
        answers(false)
            .iter()
            .all(|no| no.passage() == Passage::Passes)
    );
    assert!(
        answers(true)
            .iter()
            .all(|yes| yes.passage() != Passage::Passes)
    );
}

#[test]
fn a_key_never_shows_in_debug_output() {
    let secret = PeerMessage::Secret(Packed::raw("plane_api_123".into()));
    assert!(!format!("{secret:?}").contains("plane_api_123"));
    let line =
        r#"{"request":"plane","ask":"check","address":"a","key":"hunter2","workspace":null}"#;
    let request: Request = serde_json::from_str(line).unwrap();
    assert!(!format!("{request:?}").contains("hunter2"));
}

fn acts() -> Vec<TaskAct> {
    let lines = include_str!("frozen/events.txt").lines();
    let events = lines.map(|line| serde_json::from_str::<Event>(line).unwrap());
    let acts = events.filter_map(|event| match event {
        Event::Task(entry) => Some(entry.read().unwrap().act),
        _ => None,
    });
    acts.collect()
}

/// The table of docs/ARCHITECTURE.md, for every act in every state.
#[test]
fn only_these_moves_of_a_task_are_possible() {
    use TaskState::{Cancelled, Done, InWork, Later, Review, ToDo};
    for act in acts() {
        for from in TaskState::ALL {
            let Some((who, to)) = act.allowed(from) else {
                continue;
            };
            let is_new = matches!(act, TaskAct::New { .. });
            let moves = from != to && !is_new;
            let expected = match (from, to) {
                _ if !moves => true,
                (Later, ToDo) | (ToDo, Later | InWork) => true,
                // A goal goes with its tasks, whatever its own state was.
                (Later, InWork) => matches!(act, TaskAct::Follow { .. }),
                (InWork, Review | ToDo) | (Review, InWork | Done) => true,
                (Done | Cancelled, ToDo) => true,
                (Later | ToDo | InWork, Done) => who == [TaskPart::Human],
                (_, Cancelled) => from.is_open(),
                _ => false,
            };
            assert!(expected, "{act:?} from {from:?} to {to:?}");
            // Nobody finishes their own work.
            assert!(from == to || to != Done || !who.contains(&TaskPart::Worker));
            // Only the lead and the Human say what there is to do. A worker takes a task, and
            // the engine makes sure that it gives one to nobody else.
            if matches!(
                act,
                TaskAct::New { .. } | TaskAct::Edit { .. } | TaskAct::Judge { .. }
            ) {
                assert_eq!(who, [TaskPart::Human, TaskPart::Lead]);
            }
            if matches!(act, TaskAct::Give { .. }) {
                assert_eq!(who, [TaskPart::Human, TaskPart::Lead, TaskPart::Worker]);
            }
        }
    }
}

/// Nobody chooses a lead, so no machine passes that on, also not to an older one that would
/// still do it.
#[test]
fn a_choice_of_the_lead_goes_nowhere() {
    for line in [
        r#"{"request":"set_orchestrator","agent":{"agent":"api","machine":"desk"}}"#,
        r#"{"request":"start_orchestrator","machine":"desk","folder":null}"#,
        r#"{"request":"wait_for_orchestrator"}"#,
        r#"{"request":"dismiss_agent","agent":{"agent":"api","machine":"desk"},"next":"nobody"}"#,
    ] {
        let request: Request = serde_json::from_str(line).unwrap();
        assert_eq!(request.rule().passage, Passage::Refused, "{line}");
        assert!(request.change().is_none(), "{line}");
    }
}
