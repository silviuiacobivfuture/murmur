//! Which policy counts for messages between the agents of a room.

use murmur_core::{Address, Line, Policy, PolicySource, Resolved};
use murmur_proto::{RoomSettings, Work};

#[test]
fn an_agents_own_policy_counts_before_the_rooms_and_that_before_its_machines() {
    let work = |agent: &str, counts| Work {
        agent: agent.parse().unwrap(),
        roles: vec![],
        project: None,
        counts,
    };
    let mut room = RoomSettings {
        approval: Some(Policy::Auto),
        agents: vec![work("api@desk", true), work("new@desk", false)],
        ..RoomSettings::default()
    };
    let api = "api@desk".parse().unwrap();
    let own = |policy, source| Resolved { policy, source };
    let said = |room: &RoomSettings, agent: &Address, own| {
        let verdict = room.reach(agent, own);
        (verdict.policy, verdict.because)
    };
    let machine = own(Policy::Inbox, PolicySource::Machine);
    let unset = own(Policy::Ask, PolicySource::Default);
    let of_agent = own(Policy::Block, PolicySource::Agent);
    assert_eq!(said(&room, &api, machine), (Policy::Auto, Line::Room));
    assert_eq!(said(&room, &api, unset), (Policy::Auto, Line::Room));
    assert_eq!(said(&room, &api, of_agent), (Policy::Block, Line::Agent));
    // The Human did not say yes for this one, or does not know it.
    for name in ["new@desk", "other@desk"] {
        let agent = name.parse().unwrap();
        assert_eq!(said(&room, &agent, unset), (Policy::Ask, Line::Default));
    }
    room.approval = None;
    assert_eq!(said(&room, &api, machine), (Policy::Inbox, Line::Machine));
}
