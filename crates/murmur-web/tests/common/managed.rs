//! Teams with a purpose, changes that wait for the Human, and what a daemon
//! answers about them. Also used by the tests of the window, so that both show
//! the same.

use std::time::{SystemTime, UNIX_EPOCH};

use murmur_core::{Address, Label, Line, MachineId, Policy, Timestamp, Verdict};
use murmur_proto::{
    ApprovalOf, ArrangeAsk, Author, Change, ChangeAsk, ChangeInfo, EntryId, Failure, Flow,
    FoundRoom, MemberInfo, NamedChange, Outcome, Place, RemovedTalk, Reply, Request, Status,
    TeamAsk, TeamInfo, TeamPatch, TeamRole, TeamSettings, Template, TemplateFrom, TemplateInfo,
    Wishes, Written,
};

const MINUTE: u64 = 60_000;
pub const SEEN: &str = "ab12";

fn now() -> u64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    elapsed.as_millis().try_into().unwrap()
}

fn label(text: &str) -> Label {
    text.parse().unwrap()
}

fn written(text: &str, by: Author, machine: &Label, minutes: u64, before: Option<&str>) -> Written {
    Written {
        text: text.into(),
        by: Some(by),
        machine: Some(machine.clone()),
        at: now() - minutes * MINUTE,
        before: before.map(Into::into),
    }
}

/// Gives the first team texts and roles, and lets one of it ask for more freedom.
pub fn managed(status: &mut Status) {
    let team = &mut status.teams[0];
    let (first, second) = (team.members[0].clone(), team.members[1].clone());
    let machine = &first.machine;
    let by_agent = Author::Agent(first.agent.clone());
    let member = |(index, agent): (usize, &Address)| MemberInfo {
        agent: agent.clone(),
        roles: match index {
            1 => vec![TeamRole::Reviewer],
            _ => vec![TeamRole::Worker],
        },
        approval: (index == 1).then_some(Policy::Ask),
        counts: true,
    };
    team.settings = Some(TeamSettings {
        purpose: written(
            "Sell our coffee online, in three countries.",
            Author::Human,
            machine,
            3_000,
            None,
        ),
        done: written(
            "A customer can do it. The reviewer tried it.",
            by_agent.clone(),
            machine,
            10,
            Some("It works."),
        ),
        rules: written(
            "No price changes without me.\nAsk before you add a dependency.",
            Author::Human,
            machine,
            2_000,
            None,
        ),
        members: team.members.iter().enumerate().map(member).collect(),
        approval: Some(Policy::Ask),
        ..TeamSettings::default()
    });
    let change = Change::Approval {
        of: ApprovalOf::Team(team.name.clone()),
        policy: Some(Policy::Auto),
    };
    status.changes = vec![ChangeInfo {
        id: EntryId {
            author: MachineId([1; 32]),
            sequence: 7_000,
        },
        by: by_agent,
        machine: first.machine.clone(),
        at: now() - 4 * MINUTE,
        why: "We ask you about 40 messages a day.".into(),
        outcome: Some(outcome(&change, &[first, second])),
        change: Some(change),
        blocked: None,
    }];
}

fn outcome(change: &NamedChange, members: &[Address]) -> Outcome {
    let policy = match change {
        Change::Approval { policy, .. } => policy.unwrap_or_default(),
        _ => Policy::Ask,
    };
    let flow = |to: &Address| Flow {
        from: members.iter().filter(|from| *from != to).cloned().collect(),
        to: to.clone(),
        before: Policy::Ask,
        after: policy,
    };
    let is_text = matches!(change, Change::Team { patch, .. } if !patch.deleted);
    Outcome {
        flows: match change {
            Change::Approval { .. } => members.iter().map(flow).collect(),
            _ => Vec::new(),
        },
        members: members.to_vec(),
        loosens: policy == Policy::Auto,
        notes: Vec::new(),
        guarded: !is_text,
        seen: SEEN.into(),
    }
}

fn template(name: &str, about: &str, workers: u8) -> TemplateInfo {
    let place = |role, count| Place {
        role,
        count,
        hint: String::new(),
    };
    TemplateInfo {
        template: Template {
            murmur_template: 1,
            name: label(name),
            about: about.into(),
            purpose: about.into(),
            done: "Somebody else tried it.".into(),
            rules: "Say what you change before you begin.".into(),
            roles: vec![
                place(TeamRole::Worker, workers),
                place(TeamRole::Reviewer, 1),
            ],
            wishes: Wishes::default(),
            by_human: false,
        },
        built_in: name != "coffee",
    }
}

fn change_team(status: &mut Status, team: &Label, patch: TeamPatch<Address>) {
    if patch.deleted {
        status.teams.retain(|one| one.name != *team);
        return;
    }
    let found = status.teams.iter_mut().find(|one| one.name == *team);
    let found = found.unwrap();
    let mut settings = found.settings.take().unwrap_or_default();
    let texts = [
        (&mut settings.purpose, patch.purpose),
        (&mut settings.done, patch.done),
        (&mut settings.rules, patch.rules),
    ];
    for (old, new) in texts {
        if let Some(text) = new {
            let before = std::mem::take(&mut old.text);
            *old = written(&text, Author::Human, &label("desk"), 0, Some(&before));
        }
    }
    settings.language = patch.language.unwrap_or(settings.language);
    for one in patch.roles {
        settings.members.retain(|known| known.agent != one.agent);
        settings.members.push(MemberInfo {
            agent: one.agent,
            roles: one.roles,
            approval: None,
            counts: true,
        });
    }
    found.settings = Some(settings);
    if let Some(name) = patch.name {
        found.name = name;
    }
}

/// Answers the requests about teams, changes and names.
pub fn answer(request: &Request, status: &mut Status) -> Option<Reply> {
    match request {
        Request::FindRooms => {
            return Some(Reply::Rooms {
                rooms: vec![FoundRoom {
                    id: [9; 16],
                    name: label("workshop"),
                    machine: label("attic"),
                    address: "100.64.0.9:47800".parse().unwrap(),
                }],
                silent: Vec::new(),
            });
        }
        Request::Team(TeamAsk::Templates) => {
            return Some(Reply::Templates {
                templates: vec![
                    template("build", "Makes something new and tries it.", 2),
                    template("coffee", "Like @shop", 1),
                ],
            });
        }
        Request::Team(TeamAsk::Why { .. }) => {
            return Some(Reply::Why(Verdict {
                policy: Policy::Ask,
                because: Line::Default,
            }));
        }
        Request::Team(TeamAsk::Change { team, patch, .. }) => {
            change_team(status, team, patch.clone());
        }
        Request::Team(TeamAsk::FromTemplate { team, .. }) => status.teams.push(TeamInfo {
            name: team.clone(),
            members: Vec::new(),
            settings: Some(TeamSettings::default()),
        }),
        Request::Team(TeamAsk::SaveTemplate { from, .. }) => {
            assert!(matches!(from, TemplateFrom::Team { .. }));
        }
        Request::Team(TeamAsk::DeleteTemplate { .. }) => {}
        Request::Change(ChangeAsk::Preview { change }) => {
            let members = status.teams.first().map(|team| team.members.clone());
            return Some(Reply::Outcome(outcome(
                change,
                &members.unwrap_or_default(),
            )));
        }
        // It waits, as it does for an agent. The screen gives the yes at once.
        Request::Change(ChangeAsk::Ask { change, why, .. }) => {
            let members = status.teams.first().map(|team| team.members.clone());
            let change = ChangeInfo {
                id: EntryId {
                    author: MachineId([1; 32]),
                    sequence: 7_001,
                },
                by: Author::Human,
                machine: label("desk"),
                at: now(),
                why: why.clone(),
                outcome: Some(outcome(change, &members.unwrap_or_default())),
                change: Some(change.clone()),
                blocked: None,
            };
            status.changes.push(change.clone());
            return Some(Reply::ChangeWaits { change });
        }
        Request::Change(ChangeAsk::Answer { id, allow, seen }) => {
            let place = status.changes.iter().position(|one| one.id == *id);
            let Some(change) = place.map(|place| &mut status.changes[place]) else {
                return Some(failed("change.unknown", "this change does not wait"));
            };
            let now = change.outcome.as_ref().map(|outcome| outcome.seen.clone());
            if *allow && now.as_ref() != Some(seen) {
                return Some(failed("change.outdated", "it would do something else now"));
            }
            status.changes.retain(|one| one.id != *id);
        }
        Request::Arrange(ArrangeAsk::FindClaudes) => {
            let claude = |session: &str, title: &str, agent| murmur_proto::FoundClaude {
                claude_session: session.into(),
                title: title.into(),
                folder: format!("/work/{session}"),
                is_open: true,
                agent,
            };
            let old = murmur_proto::ElsewhereAgent {
                name: label("scout"),
                room: label("attic"),
                leads: true,
            };
            return Some(Reply::Claudes {
                claudes: vec![claude("s1", "Till", None), claude("s2", "x", Some(old))],
                failure: None,
            });
        }
        Request::EnableAgent { .. } => {
            return Some(Reply::Enabled {
                address: "till@desk".parse().unwrap(),
            });
        }
        Request::Arrange(ArrangeAsk::RenameRoom { name }) => {
            for room in status.rooms.iter_mut().filter(|room| room.is_shown) {
                room.name = name.clone();
            }
            status.room = Some(name.clone());
        }
        Request::Arrange(ArrangeAsk::RenameAgent { agent, name }) => {
            let machine = status.machines.iter_mut().find(|m| m.name == agent.machine);
            for one in &mut machine.unwrap().agents {
                if one.name == agent.agent {
                    one.name = name.clone().unwrap_or_else(|| label("own-name"));
                }
            }
        }
        Request::Arrange(ArrangeAsk::RemoveConversation { with, undo }) => {
            status.removed_talks.retain(|one| one.with != *with);
            if !undo {
                status.removed_talks.push(RemovedTalk {
                    with: with.clone(),
                    at: Timestamp {
                        millis: now(),
                        counter: 0,
                    },
                });
            }
        }
        _ => return None,
    }
    Some(Reply::Done)
}

fn failed(code: &str, message: &str) -> Reply {
    Reply::Failed(Failure {
        code: code.into(),
        message: message.into(),
        why: "something else changed meanwhile".into(),
        fix: "look at it again".into(),
    })
}
