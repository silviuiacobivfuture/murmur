//! A room that had teams until 0.4 gets settings of its own. No message passes then
//! that waited for the Human before.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{
    changes::{agent, at, on, room, why, yes},
    forged::{Dice, claim},
    office::enable,
    *,
};
use murmur_core::{Label, Policy, Policy::*};
use murmur_engine::Engine;
use murmur_proto::{
    AgentRef, ApprovalOf, Author, Change, Event, Finisher, OldApprovalOf, OldChange, Packed,
    PlaneId, TeamPatch, WorkRole,
};

fn name(text: &str) -> Label {
    text.parse().unwrap()
}

const AGENTS: [(u8, &str); 5] = [(1, "one"), (1, "api"), (1, "web"), (2, "two"), (2, "eye")];

fn address((seed, name): (u8, &str)) -> String {
    format!("{name}@{}", ["alpha", "beta"][usize::from(seed) - 1])
}

/// `one` leads.
fn machines() -> Machine {
    let (mut a, mut b) = pair();
    enable(&mut a.engine, "api", "api");
    enable(&mut a.engine, "web", "web");
    enable(&mut b.engine, "eye", "eye");
    sync(&mut a.engine, &mut b.engine);
    a.engine.set_remote_agents(b.engine.id(), b.engine.agents());
    a
}

/// Writes entries as 0.4 did, one after the other.
struct Before<'a> {
    engine: &'a mut Engine,
    now: u64,
}

impl Before<'_> {
    fn says(&mut self, event: &Event) -> murmur_proto::EntryId {
        self.now += 1;
        claim(self.engine, 1, self.now, event)
    }

    fn joins(&mut self, team: &str, agent: &AgentRef) {
        self.says(&Event::TeamChanged {
            team: name(team),
            machine: agent.machine,
            agent: agent.agent.clone(),
            member: true,
        });
    }

    /// A change that the Human said yes to, for these agents.
    fn yes(&mut self, change: OldChange, members: Vec<AgentRef>) {
        let text = serde_json::to_string(&change).unwrap();
        let request = self.says(&Event::ChangeAsked {
            by: Author::Human,
            why: String::new(),
            change: Packed::raw(text),
        });
        self.says(&Event::ChangeAnswered {
            request,
            allow: true,
            members,
        });
    }

    fn project(&mut self, team: &str, key: &str) {
        let change = OldChange::Project {
            team: name(team),
            project: PlaneId(format!("id-{key}")),
            key: key.into(),
            on: true,
            review: None,
        };
        self.yes(change, vec![]);
    }

    fn write(&mut self, team: &str, patch: &TeamPatch) {
        self.says(&Event::TeamSet {
            team: name(team),
            by: Author::Human,
            patch: Packed::new(patch).unwrap(),
        });
    }
}

#[derive(Default)]
struct Team {
    members: BTreeSet<usize>,
    says: Option<Policy>,
    own: BTreeMap<usize, Policy>,
}

/// The rule of 0.4: what teams said of the receiver, then its own setting, then what
/// they said of all, then its machine. Of several teams the strictest counted.
fn before(
    teams: &[Team],
    (from, to): (usize, usize),
    own: Option<Policy>,
    machine: Option<Policy>,
) -> Policy {
    let is_in = |team: &Team, agent: usize| agent == 0 || team.members.contains(&agent);
    let shared = || {
        teams
            .iter()
            .filter(|team| is_in(team, from) && is_in(team, to))
    };
    let strictest = |says: Vec<Policy>| says.into_iter().reduce(Policy::stricter);
    strictest(
        shared()
            .filter_map(|team| team.own.get(&to).copied())
            .collect(),
    )
    .or(own)
    .or_else(|| strictest(shared().filter_map(|team| team.says).collect()))
    .or(machine)
    .unwrap_or(Ask)
}

#[test]
fn no_pair_of_agents_gets_more_through_than_before() {
    let all = [None, Some(Block), Some(Ask), Some(Inbox), Some(Auto)];
    let (mut same, mut auto) = (0, 0);
    for seed in 1..=60 {
        let mut dice = Dice::new(seed);
        let mut a = machines();
        let refs: Vec<_> = AGENTS.iter().map(|one| at(one.0, one.1)).collect();
        let mut old = Before {
            engine: &mut a.engine,
            now: 2_000,
        };
        let mut teams = Vec::new();
        for index in 0..=dice.roll(3) {
            let title = format!("team-{index}");
            let mut team = Team::default();
            for (agent, known) in refs.iter().enumerate() {
                if dice.roll(3) > 0 {
                    old.joins(&title, known);
                    team.members.insert(agent);
                }
            }
            let members: Vec<_> = team.members.iter().map(|one| refs[*one].clone()).collect();
            team.says = all[dice.roll(5) as usize].filter(|_| !team.members.is_empty());
            if let Some(policy) = team.says {
                let of = OldApprovalOf::Team(name(&title));
                let policy = Some(policy);
                old.yes(OldChange::Approval { of, policy }, members.clone());
            }
            for agent in team.members.clone() {
                if let (0, Some(policy)) = (dice.roll(3), all[dice.roll(5) as usize]) {
                    let of = OldApprovalOf::Member {
                        team: name(&title),
                        agent: refs[agent].clone(),
                    };
                    let policy_set = Some(policy);
                    let change = OldChange::Approval {
                        of,
                        policy: policy_set,
                    };
                    old.yes(change, members.clone());
                    team.own.insert(agent, policy);
                }
            }
            teams.push(team);
        }
        // Of the agents on alpha, whose settings are known here.
        let machine = all[dice.roll(5) as usize];
        a.engine
            .set_policy(&murmur_proto::Scope::Machine(name("alpha")), machine, 9_000)
            .unwrap();
        let mut own = [None; 3];
        for (index, own) in own.iter_mut().enumerate() {
            *own = all[dice.roll(5) as usize];
            // As 0.4 wrote it: with a yes that comes after what the teams said.
            let mut old = Before {
                engine: &mut a.engine,
                now: 5_000 + 10 * index as u64,
            };
            let change = Change::Approval {
                of: ApprovalOf::Agent(refs[index].clone()),
                policy: *own,
            };
            let request = old.says(&Event::ChangeAsked {
                by: Author::Human,
                why: String::new(),
                change: Packed::new(&change).unwrap(),
            });
            old.says(&Event::ChangeAnswered {
                request,
                allow: true,
                members: vec![],
            });
            let scope = murmur_proto::Scope::Agent(address(AGENTS[index]).parse().unwrap());
            a.engine.set_policy(&scope, *own, 9_000).unwrap();
        }
        for (from, sender) in AGENTS.into_iter().map(address).enumerate() {
            for (to, own) in own.into_iter().enumerate().filter(|one| one.0 != from) {
                let was = before(&teams, (from, to), own, machine);
                let receiver = address(AGENTS[to]);
                let (one, other) = (sender.parse().unwrap(), receiver.parse().unwrap());
                let is = a.engine.why(&one, &other).unwrap().policy;
                assert!(
                    !is.is_looser_than(was),
                    "seed {seed}, {sender} to {receiver}: {was:?} became {is:?}"
                );
                same += usize::from(is == was);
                auto += usize::from(is == Auto);
            }
        }
    }
    // Otherwise it would be enough to let nothing pass.
    assert!(same > 500 && auto > 60, "{same} {auto}");
}

/// The usual case: what the Human set up goes on working.
#[test]
fn a_room_with_one_team_goes_on_as_it_was() {
    let mut a = machines();
    let (api, two) = (at(1, "api"), at(2, "two"));
    let mut old = Before {
        engine: &mut a.engine,
        now: 2_000,
    };
    old.joins("shop", &api);
    old.joins("shop", &two);
    let patch = TeamPatch {
        purpose: Some("Sell books".into()),
        roles: vec![murmur_proto::MemberRoles {
            agent: two.clone(),
            roles: vec![WorkRole::Reviewer],
        }],
        ..TeamPatch::default()
    };
    old.write("shop", &patch);
    let of = OldApprovalOf::Team(name("shop"));
    let policy = Some(Auto);
    old.yes(OldChange::Approval { of, policy }, vec![api, two]);
    let team = || name("shop");
    old.yes(
        OldChange::Tasks {
            team: team(),
            on: true,
        },
        vec![],
    );
    let finisher = Finisher::Human;
    old.yes(
        OldChange::Finisher {
            team: team(),
            finisher,
        },
        vec![],
    );
    old.project("shop", "SHOP");
    let a = a.restart();
    let settings = a.engine.room_settings();
    assert_eq!(settings.purpose.text, "Sell books");
    assert_eq!(settings.approval, Some(Auto));
    assert!(settings.tasks && settings.finisher == Finisher::Human);
    let work = |agent: &str| {
        let mut all = settings.agents.iter();
        all.find(|one| one.agent.to_string() == agent).unwrap()
    };
    assert_eq!(work("two@beta").roles, [WorkRole::Reviewer]);
    assert_eq!(work("two@beta").project.as_deref(), Some("SHOP"));
    // It was in no team, so it gets nothing.
    assert_eq!(
        (work("web@alpha").project.clone(), work("web@alpha").counts),
        (None, false)
    );
    assert_eq!(why(&a.engine, "two@beta", "api@alpha"), "auto room");
    assert_eq!(why(&a.engine, "web@alpha", "api@alpha"), "ask default");
}

/// Of several teams there is no single right answer, so the Human decides.
#[test]
fn between_several_projects_the_human_chooses() {
    let mut a = machines();
    let mut old = Before {
        engine: &mut a.engine,
        now: 2_000,
    };
    for (team, key, agents) in [
        ("shop", "SHOP", &[(1, "api"), (2, "two")][..]),
        ("docs", "DOCS", &[(2, "two"), (2, "eye")]),
    ] {
        for (seed, agent) in agents {
            old.joins(team, &at(*seed, agent));
        }
        let (team, rules) = (team.to_owned(), format!("Rules of {team}"));
        let patch = TeamPatch {
            rules: Some(rules),
            ..TeamPatch::default()
        };
        old.write(&team, &patch);
        old.project(&team, key);
        old.yes(
            OldChange::Tasks {
                team: name(&team),
                on: true,
            },
            vec![],
        );
    }
    let settings = a.engine.room_settings();
    let projects: Vec<_> = settings
        .agents
        .iter()
        .map(|one| (one.agent.agent.as_str(), one.project.as_deref()))
        .collect();
    let expected = [
        ("api", Some("SHOP")),
        ("eye", Some("DOCS")),
        ("one", None),
        ("two", None),
        ("web", None),
    ];
    assert_eq!(projects, expected);
    for text in ["shop", "Rules of shop", "docs", "Rules of docs"] {
        assert!(settings.rules.text.contains(text), "{:?}", settings.rules);
    }
}

#[test]
fn what_is_kept_ends_when_the_human_sets_something_new() {
    let mut a = machines();
    let (api, two) = (at(1, "api"), at(2, "two"));
    let mut old = Before {
        engine: &mut a.engine,
        now: 2_000,
    };
    old.joins("shop", &api);
    old.joins("shop", &two);
    let of = OldApprovalOf::Member {
        team: name("shop"),
        agent: api.clone(),
    };
    let policy = Some(Block);
    old.yes(OldChange::Approval { of, policy }, vec![api, two]);
    let engine = &mut a.engine;
    yes(engine, on("alpha", Some(Auto)));
    assert_eq!(why(engine, "two@beta", "api@alpha"), "block kept");
    yes(engine, agent("api@alpha", Some(Inbox)));
    assert_eq!(why(engine, "two@beta", "api@alpha"), "inbox agent");
    yes(engine, room(Some(Ask)));
    assert_eq!(why(engine, "two@beta", "web@alpha"), "ask room");
}

/// A machine that still had 0.4 for a while cannot bring its teams back.
#[test]
fn what_is_said_about_teams_later_has_no_effect() {
    let mut a = machines();
    yes(&mut a.engine, room(Some(Ask)));
    let before = changes::view(&a.engine);
    let mut old = Before {
        engine: &mut a.engine,
        now: 5_000,
    };
    old.joins("shop", &at(1, "api"));
    let of = OldApprovalOf::Team(name("shop"));
    let policy = Some(Auto);
    old.yes(OldChange::Approval { of, policy }, vec![at(1, "api")]);
    assert_eq!(changes::view(&a.engine), before);
    // Nor can anybody ask for it now.
    let text = r#"{"change":"tasks","team":"shop","on":true}"#;
    assert!(serde_json::from_str::<Change>(text).is_err());
}
