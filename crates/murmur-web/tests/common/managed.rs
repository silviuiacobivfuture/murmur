//! A room with a purpose, changes that wait for the Human, and what a daemon
//! answers about them. Also used by the tests of the window, so that both show
//! the same.

use std::time::{SystemTime, UNIX_EPOCH};

use murmur_core::{Address, Label, Line, MachineId, Policy, Timestamp, Verdict};
use murmur_proto::{
    ApprovalOf, ArrangeAsk, Author, Change, ChangeAsk, ChangeInfo, EntryId, Failure, Flow,
    FoundRoom, Lack, NamedChange, Outcome, Place, ProjectInfo, RemovedTalk, Reply, Request,
    RoomAsk, RoomPatch, RoomSettings, Status, Template, TemplateFrom, TemplateInfo, Wishes, Work,
    WorkRole, Written,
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

/// Those of this Human, since nobody else gives the others roles.
fn agents(status: &Status) -> Vec<Address> {
    let machines = status.machines.iter();
    let machines = machines.filter(|machine| !machine.is_foreign);
    let agents = machines.flat_map(|machine| {
        machine.agents.iter().map(|agent| Address {
            agent: agent.name.clone(),
            machine: machine.name.clone(),
        })
    });
    agents.collect()
}

/// Gives the room texts, and its agents roles. One of them asks for more freedom.
pub fn managed(status: &mut Status) {
    let all = agents(status);
    let first = all[0].clone();
    let machine = &first.machine;
    let by_agent = Author::Agent(first.agent.clone());
    let known = std::mem::take(&mut status.settings);
    let work = |(index, agent): (usize, &Address)| Work {
        agent: agent.clone(),
        roles: match index {
            1 => vec![WorkRole::Reviewer],
            _ => vec![WorkRole::Worker],
        },
        project: known
            .agents
            .iter()
            .find(|one| one.agent == *agent)
            .and_then(|one| one.project.clone()),
        counts: true,
    };
    status.settings = RoomSettings {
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
        agents: all.iter().enumerate().map(work).collect(),
        approval: Some(Policy::Ask),
        ..known
    };
    let change = Change::Approval {
        of: ApprovalOf::Room,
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
        outcome: Some(outcome(&change, &all)),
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
    Outcome {
        flows: match change {
            Change::Approval { .. } => members.iter().map(flow).collect(),
            _ => Vec::new(),
        },
        members: members.to_vec(),
        loosens: policy == Policy::Auto,
        notes: Vec::new(),
        guarded: true,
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
                place(WorkRole::Worker, workers),
                place(WorkRole::Reviewer, 1),
            ],
            wishes: Wishes::default(),
            by_human: false,
        },
        built_in: name != "coffee",
    }
}

fn change_room(settings: &mut RoomSettings, patch: RoomPatch<Address>) {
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
        work_of(settings, &one.agent).roles = one.roles;
    }
}

fn work_of<'a>(settings: &'a mut RoomSettings, agent: &Address) -> &'a mut Work {
    let known = settings.agents.iter().position(|one| one.agent == *agent);
    let place = known.unwrap_or_else(|| {
        settings.agents.push(Work {
            agent: agent.clone(),
            roles: Vec::new(),
            project: None,
            counts: true,
        });
        settings.agents.len() - 1
    });
    &mut settings.agents[place]
}

/// What a yes does, as far as the screens show it.
fn apply(status: &mut Status, change: NamedChange) {
    let settings = &mut status.settings;
    match change {
        Change::Approval {
            of: ApprovalOf::Room,
            policy,
        } => settings.approval = policy,
        Change::Work { agent, project } => {
            work_of(settings, &agent).project = project.as_ref().map(|one| one.key.clone());
            if let Some(project) = project
                && settings.projects.iter().all(|one| one.id != project.id)
            {
                settings.projects.push(ProjectInfo {
                    missing: Vec::new(),
                    off: Vec::new(),
                    program: None,
                    level: murmur_proto::Level::default(),
                    id: project.id,
                    name: project.key.clone(),
                    key: project.key,
                    review: None,
                    open: 0,
                });
            }
            let agents = &settings.agents;
            settings
                .projects
                .retain(|one| agents.iter().any(|a| a.project.as_ref() == Some(&one.key)));
        }
        Change::RoomTasks { on } => settings.tasks = on,
        Change::RoomFinisher { finisher } => settings.finisher = finisher,
        Change::RoomLeadBegins { allowed } => settings.lead_begins = allowed,
        Change::Lead { agent } => {
            settings.lacks.retain(|one| *one != Lack::Lead);
            status.lead = Some(agent);
        }
        _ => {}
    }
}

/// Answers the requests about the room, changes and names.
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
        Request::Room(RoomAsk::Templates) => {
            return Some(Reply::Templates {
                templates: vec![
                    template("build", "Makes something new and tries it.", 2),
                    template("coffee", "Like the room shop", 1),
                ],
            });
        }
        Request::Room(RoomAsk::Why { .. }) => {
            return Some(Reply::Why(Verdict {
                policy: Policy::Ask,
                because: Line::Default,
            }));
        }
        Request::Room(RoomAsk::Change { patch, .. }) => {
            change_room(&mut status.settings, patch.clone());
        }
        Request::Room(RoomAsk::UseTemplate { template: name, .. }) => {
            let used = template(name.as_str(), "Makes something new and tries it.", 2);
            change_room(&mut status.settings, used.template.patch());
        }
        Request::Room(RoomAsk::BeginWith { template }) => {
            assert!(template.check().is_ok());
            change_room(&mut status.settings, template.patch());
        }
        Request::Room(RoomAsk::SaveTemplate { from, .. }) => {
            if let TemplateFrom::File(template) = from {
                assert!(!template.by_human && template.check().is_ok());
            }
        }
        Request::Room(RoomAsk::DeleteTemplate { .. }) => {}
        Request::Change(ChangeAsk::Preview { change }) => {
            return Some(Reply::Outcome(outcome(change, &agents(status))));
        }
        // It waits, as it does for an agent. The screen gives the yes at once.
        Request::Change(ChangeAsk::Ask { change, why, .. }) => {
            let change = ChangeInfo {
                id: EntryId {
                    author: MachineId([1; 32]),
                    sequence: 7_001,
                },
                by: Author::Human,
                machine: label("desk"),
                at: now(),
                why: why.clone(),
                outcome: Some(outcome(change, &agents(status))),
                change: Some(change.clone()),
                blocked: None,
            };
            status.changes.push(change.clone());
            return Some(Reply::ChangeWaits { change });
        }
        Request::Change(ChangeAsk::Answer {
            id, allow, seen, ..
        }) => {
            let place = status.changes.iter().position(|one| one.id == *id);
            let Some(change) = place.map(|place| &mut status.changes[place]) else {
                return Some(failed("change.unknown", "this change does not wait"));
            };
            let now = change.outcome.as_ref().map(|outcome| outcome.seen.clone());
            if *allow && now.as_ref() != Some(seen) {
                return Some(failed("change.outdated", "it would do something else now"));
            }
            let answered = status.changes.remove(place.unwrap_or_default());
            if let Some(change) = answered.change.filter(|_| *allow) {
                apply(status, change);
            }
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
