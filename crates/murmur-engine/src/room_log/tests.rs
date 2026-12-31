#![allow(clippy::unwrap_used)]

use murmur_core::Policy;
use murmur_proto::{AgentRoles, ApprovalOf, OldApprovalOf, WorkRole};

use super::*;

fn roll(dice: &mut u64, sides: u64) -> u64 {
    *dice ^= *dice << 13;
    *dice ^= *dice >> 7;
    *dice ^= *dice << 17;
    *dice % sides
}

fn agent(dice: &mut u64) -> AgentRef {
    AgentRef {
        machine: MachineId([roll(dice, 3) as u8; 32]),
        agent: format!("a{}", roll(dice, 3)).parse().unwrap(),
    }
}

/// What was said about teams is older than what is said about the room, as a machine
/// has one version at a time. Machines that were apart can still mix the two.
fn step(dice: &mut u64, asked: &mut Vec<EntryId>, id: EntryId) -> Step {
    let team: Label = format!("t{}", roll(dice, 2)).parse().unwrap();
    let policy = [None, Some(Policy::Auto), Some(Policy::Ask)][roll(dice, 3) as usize];
    let is_old = id.sequence < 15 || (id.sequence < 25 && roll(dice, 2) == 0);
    let mut ask = |change| {
        asked.push(id);
        Step::Asked {
            by: Author::Human,
            why: String::new(),
            change,
        }
    };
    match roll(dice, 8) {
        0..=1 if is_old => Step::OldMember {
            team,
            agent: agent(dice),
            member: roll(dice, 3) > 0,
            by_owner: true,
        },
        0..=1 => ask(Wish::Now(Change::Include {
            agent: agent(dice),
            settings: Vec::new(),
        })),
        2 if is_old => Step::OldSet {
            team,
            by: Author::Human,
            patch: TeamPatch {
                name: Some(format!("t{}", roll(dice, 3)).parse().unwrap()),
                deleted: roll(dice, 6) == 0,
                ..TeamPatch::default()
            },
        },
        2 => Step::Set {
            by: Author::Human,
            patch: RoomPatch {
                purpose: Some(format!("text {}", roll(dice, 5))),
                roles: vec![AgentRoles {
                    agent: agent(dice),
                    roles: vec![WorkRole::Reviewer],
                }],
                ..RoomPatch::default()
            },
        },
        3 => Step::Renamed {
            from: agent(dice),
            to: agent(dice).agent,
        },
        4 => Step::Gone(agent(dice)),
        5..=6 if is_old => {
            let of = match roll(dice, 2) {
                0 => OldApprovalOf::Team(team),
                _ => OldApprovalOf::Member {
                    team,
                    agent: agent(dice),
                },
            };
            ask(Wish::Old(OldChange::Approval { of, policy }))
        }
        5..=6 => {
            let of = match roll(dice, 3) {
                0 => ApprovalOf::Agent(agent(dice)),
                _ => ApprovalOf::Room,
            };
            ask(Wish::Now(Change::Approval { of, policy }))
        }
        _ => Step::Answered {
            request: asked[roll(dice, asked.len() as u64) as usize],
            allow: roll(dice, 5) > 0,
            members: (0..5).map(|_| agent(dice)).collect(),
        },
    }
}

/// Whether something was read in between or not, and whatever came first.
#[test]
fn a_thousand_orders_end_the_same() {
    let mut dice = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..20 {
        let mut asked = vec![EntryId {
            author: MachineId([9; 32]),
            sequence: 1,
        }];
        let seed = dice;
        let mut all = |dice: &mut u64| -> Vec<_> {
            *dice = seed;
            asked.truncate(1);
            let all = (1..=40).map(|sequence| {
                let author = MachineId([roll(dice, 3) as u8; 32]);
                let millis = 1_000 + sequence / 3;
                let time = Timestamp { millis, counter: 0 };
                let id = EntryId { author, sequence };
                ((time, author, sequence), step(dice, &mut asked, id))
            });
            all.collect()
        };
        let mut expected = RoomLog::default();
        for (at, step) in all(&mut dice) {
            expected.learn(at, 5_000, step);
        }
        let expected = format!("{:?}", expected.folded());
        let mut order = dice;
        for _ in 0..50 {
            let mut steps = all(&mut dice);
            let mut log = RoomLog::default();
            while !steps.is_empty() {
                let next = roll(&mut order, steps.len() as u64) as usize;
                let (at, step) = steps.swap_remove(next);
                log.learn(at, 5_000, step);
                if roll(&mut order, 2) == 0 {
                    log.folded();
                }
            }
            assert_eq!(format!("{:?}", log.folded()), expected);
        }
        dice = order;
    }
}

/// Logs from before the levels have no word about them, and their projects stay as they
/// were.
#[test]
fn a_project_from_before_the_levels_is_light() {
    use murmur_proto::{Level, PlaneId, Preset, ProjectRef};
    let shop = PlaneId("p1".into());
    let mut log = RoomLog::default();
    let mut at = 0;
    let mut allow = |log: &mut RoomLog, change: Change| {
        let author = MachineId([1; 32]);
        let mut learn = |step| {
            at += 1;
            let time = Timestamp {
                millis: at,
                counter: 0,
            };
            log.learn((time, author, at), at, step);
            EntryId {
                author,
                sequence: at,
            }
        };
        let request = learn(Step::Asked {
            by: Author::Human,
            why: String::new(),
            change: Wish::Now(change),
        });
        learn(Step::Answered {
            request,
            allow: true,
            members: Vec::new(),
        });
    };
    let project = Some(ProjectRef {
        id: shop.clone(),
        key: "SHOP".into(),
        review: None,
    });
    let agent = agent(&mut 5);
    allow(&mut log, Change::Work { agent, project });
    assert_eq!(log.state().level_of(&shop), Level::of(Preset::Light));
    assert!(!log.state().is_new_project(&shop));
    let set = |preset, first| Change::Level {
        project: shop.clone(),
        key: "SHOP".into(),
        level: Level::of(preset),
        first,
    };
    // Another machine that did not know the first word of the Human yet.
    allow(&mut log, set(Preset::Off, false));
    allow(&mut log, set(Preset::Normal, true));
    assert_eq!(log.state().level_of(&shop), Level::of(Preset::Off));
}
