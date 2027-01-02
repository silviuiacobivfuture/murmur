use super::*;
use crate::{Ask, TaskAct, TaskId, encode};

/// Another order would make machines take one kind of entry for another.
#[test]
fn the_newest_kinds_keep_their_numbers() {
    let machine = MachineId([1; 32]);
    let id = EntryId {
        author: machine,
        sequence: 1,
    };
    let phone = PhoneId([2; 16]);
    let new = [
        Event::Main {
            page: true,
            main: machine,
            order: vec![],
        },
        Event::LeadPlace { machine },
        Event::RoleAsked {
            role: Role::Lead,
            holder: machine,
            to: machine,
        },
        Event::RoleAnswered {
            request: id,
            allow: true,
            page: false,
        },
        Event::RoleClosed {
            request: id,
            how: RoleEnd::Done,
        },
        Event::LeadWait { chosen: id },
        Event::Phone { phone, name: None },
        Event::PhonePass {
            phone,
            machine,
            hash: [3; 32],
            pairs: false,
        },
        Event::Dialog(Dialog {
            from: "api".parse().unwrap(),
            ask: Ask::Questions(vec![]),
        }),
        Event::DialogAnswer {
            dialog: id,
            reply: DialogReply::Allow(false),
        },
        Event::DialogClosed {
            dialog: id,
            how: Closed::Terminal,
        },
    ];
    let kinds: Vec<_> = new.iter().map(|event| encode(event).unwrap()[0]).collect();
    // The last one of 0.2.1, `HumanNamed`, is 20.
    assert_eq!(kinds, (21..32).collect::<Vec<u8>>());
    // Those of 0.4.0.
    let api = AgentRef {
        machine,
        agent: "api".parse().unwrap(),
    };
    let name: Label = "shop".parse().unwrap();
    let task = TaskEntry {
        free: false,
        by: Author::Human,
        saw: None,
        sure: false,
        after: None,
        murmur: false,
        text: None,
        act: TaskAct::Accept {
            task: TaskId::New(id),
        },
    };
    let new = [
        Event::TeamSet {
            team: name.clone(),
            by: Author::Human,
            patch: Packed::new(&TeamPatch::default()).unwrap(),
        },
        Event::AgentRenamed {
            from: name.clone(),
            to: name.clone(),
            chosen: true,
        },
        Event::ChangeAsked {
            by: Author::Human,
            why: String::new(),
            change: Packed::new(&Change::Lead { agent: api.clone() }).unwrap(),
        },
        Event::ChangeAnswered {
            request: id,
            allow: true,
            members: vec![api.clone()],
        },
        Event::Template {
            name: name.clone(),
            body: None,
        },
        Event::Task(Packed::new(&task).unwrap()),
        Event::RoomRenamed { name },
        Event::ConversationRemoved {
            with: Talk::Agent(api.clone()),
            removed: true,
        },
        Event::UpdateAnswered {
            version: "0.4.1".into(),
            answer: UpdateAnswer::Later,
        },
        Event::AgentNamed {
            machine,
            agent: api.agent,
            name: None,
        },
        Event::Later {
            since: "0.4.0".into(),
            event: vec![],
        },
    ];
    let kinds: Vec<_> = new.iter().map(|event| encode(event).unwrap()[0]).collect();
    assert_eq!(kinds, (32..43).collect::<Vec<u8>>());
    let leads = [
        Event::LeadStep(Packed::raw(String::new())),
        Event::LeadNotes(Packed::raw(String::new())),
        Event::RouterSet(Packed::raw(String::new())),
        Event::Routed(Packed::raw(String::new())),
    ];
    let kinds: Vec<_> = leads
        .iter()
        .map(|event| encode(event).unwrap()[0])
        .collect();
    assert_eq!(kinds, [51, 52, 53, 54]);
    let start = Order::Start {
        folder: None,
        replaces: None,
    };
    assert_eq!(encode(&start).unwrap(), [2, 0, 0]);
}
