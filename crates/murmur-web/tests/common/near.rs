//! People on the net, as the daemon tells of them.

use murmur_core::MachineId;
use murmur_proto::{
    AroundAsk, AroundReply, BlockedSource, EntryId, KnockInfo, NetAsked, NetPerson, NetRoom,
    NetState, PeopleReply, Reply,
};

#[derive(Default)]
pub struct Near {
    pub name: Option<murmur_core::Label>,
    pub shown: bool,
    pub people: Vec<NetPerson>,
    pub asked: Vec<NetAsked>,
    pub knocks: Vec<KnockInfo>,
    pub blocked: Vec<BlockedSource>,
}

/// Somebody who shows their name and a room.
pub fn person() -> NetPerson {
    NetPerson {
        name: Some("cleo".parse().unwrap()),
        account: Some("cleo@shop.example".into()),
        address: "100.64.0.9:7700".parse().unwrap(),
        machine: MachineId([9; 32]),
        rooms: vec![NetRoom {
            id: "09".repeat(16),
            name: "garden".parse().unwrap(),
            about: "Plans for the garden".into(),
            owner: Some("cleo".parse().unwrap()),
        }],
    }
}

/// Somebody asks for something: to join, or for an agent in a room of theirs.
pub fn knock(near: &mut Near, name: &str, agent_for: Option<&str>) -> KnockInfo {
    let knock = KnockInfo {
        id: EntryId {
            author: MachineId([1; 32]),
            sequence: 9_000 + near.knocks.len() as u64,
        },
        name: name.parse().unwrap(),
        source: "cleo@shop.example".into(),
        why: "I do the tests".into(),
        agent_for: agent_for.map(|room| room.parse().unwrap()),
        millis: None,
        at: 1,
    };
    near.knocks.push(knock.clone());
    knock
}

pub fn answer(near: &mut Near, ask: &AroundAsk) -> Reply {
    let mut note = |room: &murmur_core::Label, person, is_agent, why: &str| {
        near.asked.push(NetAsked {
            id: format!("ask{}", near.asked.len()),
            person,
            room: room.clone(),
            is_agent,
            why: why.into(),
            millis: None,
            at: 1,
            state: NetState::Waits,
            since: 1,
            answer: String::new(),
        });
    };
    let around = |reply| Reply::People(PeopleReply::Around(reply));
    match ask {
        AroundAsk::Look => {
            return around(AroundReply::Found {
                people: near.people.clone(),
                silent: 1,
            });
        }
        AroundAsk::Mine => {
            return around(AroundReply::Mine {
                name: near.name.clone(),
                shown: Some(near.shown),
                asked: near.asked.clone(),
                knocks: near.knocks.clone(),
                blocked: near.blocked.clone(),
            });
        }
        AroundAsk::FindMe { name } => near.name.clone_from(name),
        AroundAsk::ShowRoom { shown } => near.shown = *shown,
        AroundAsk::AskJoin { room, why, .. } => note(&room.name, room.owner.clone(), false, why),
        AroundAsk::AskAgent { of, why, .. } => {
            note(&"home".parse().unwrap(), Some(of.clone()), true, why);
        }
        AroundAsk::Back { id } | AroundAsk::Enter { id, .. } => {
            near.asked.retain(|one| one.id != *id);
        }
        AroundAsk::Yes { knock } => near.knocks.retain(|one| one.id != *knock),
        AroundAsk::No { knock, block, .. } => {
            let found = near.knocks.iter().position(|one| one.id == *knock);
            let gone = found.map(|at| near.knocks.remove(at));
            near.blocked
                .extend(gone.filter(|_| *block).map(|one| BlockedSource {
                    source: one.source,
                    name: one.name,
                }));
        }
        AroundAsk::Unblock { source } => near.blocked.retain(|one| one.source != *source),
    }
    Reply::Done
}
