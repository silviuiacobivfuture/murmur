//! A daemon with texts that tell agents how to work.

use murmur_core::MachineId;
use murmur_proto::{
    Author, ContextAsk, ContextInfo, ContextOf, ContextPart, ContextProposal, ContextRead,
    ContextReply, ContextVersion, ContextWay, EntryId, HelpText, Reply, Request, Sender,
};

use super::*;

pub fn version(id: &str, text: &str) -> ContextVersion {
    ContextVersion {
        id: id.into(),
        text: text.into(),
        by: Author::Human,
        machine: "desk".parse().ok(),
        at: 0,
        from: None,
        unseen: false,
    }
}

pub fn info(of: ContextOf, may_write: bool) -> ContextInfo {
    ContextInfo {
        of,
        versions: match may_write {
            true => vec![
                version("bb-2", "The new text"),
                version("bb-1", "The old text"),
            ],
            false => Vec::new(),
        },
        most: 4_000,
        may_write,
        shared: false,
        subagents: false,
        notes: Vec::new(),
    }
}

pub fn proposal(way: ContextWay) -> ContextProposal {
    ContextProposal {
        id: EntryId {
            author: MachineId([0xcc; 32]),
            sequence: 4,
        },
        of: ContextOf::Agent("builder@desk".parse().unwrap()),
        by: Author::Human,
        machine: "tower".parse().unwrap(),
        human: "ana".parse().ok(),
        at: 0,
        way,
        text: "Write in English".into(),
        why: "I read nothing else".into(),
        is_yours: true,
        now: Some("The new text".into()),
        result: Some("The new text\n\nWrite in English".into()),
        over: "bb-2".into(),
        answer: None,
    }
}

/// The daemon, with these proposals.
pub fn telling(proposals: Vec<ContextProposal>) -> impl FnMut(&Request) -> Reply + Send + 'static {
    let mut usual = careful(with_tasks());
    move |request| {
        let Request::Context(ask) = request else {
            return usual(request);
        };
        Reply::Context(match ask {
            ContextAsk::Show { of } => {
                let foreign = "web@laptop".parse().unwrap();
                ContextReply::Text(info(of.clone(), *of != ContextOf::Agent(foreign)))
            }
            ContextAsk::AsRead { .. } => ContextReply::Read(ContextRead {
                intro: "How you work.\n".into(),
                parts: vec![ContextPart {
                    key: "room".into(),
                    text: "<murmur-room name=\"home\">\n| word for word\n</murmur-room>\n".into(),
                    cut: false,
                    mark: "1".into(),
                }],
                ..ContextRead::default()
            }),
            ContextAsk::Proposals => ContextReply::Proposals {
                proposals: proposals.clone(),
            },
            ContextAsk::Propose { .. }
            | ContextAsk::Set {
                from: Sender::Agent(_),
                ..
            } => ContextReply::Waits {
                proposal: proposal(ContextWay::Add),
            },
            ContextAsk::Help(ask) => ContextReply::Help(HelpText {
                text: format!("{} and {}", ask.text, ask.wish),
                note: "Is that all?".into(),
                machine: "desk".parse().unwrap(),
            }),
            _ => return Reply::Done,
        })
    }
}

pub fn asked(world: &World) -> Vec<ContextAsk> {
    let changes = world.changes().into_iter();
    let ask = |request| match request {
        Request::Context(ask) => Some(ask),
        _ => None,
    };
    changes.filter_map(ask).collect()
}

/// An editor that writes this into the file.
pub fn editor(world: &mut World, text: &str) {
    let path = world.folder.path().join("editor");
    script(
        &path,
        &format!("test \"$1\" = -w && printf '%s\\n' '{text}' > \"$2\""),
    );
    world.env.editor = format!("{} -w", path.display());
}
