//! Changes that only the Human can allow: what they are in words, and a card for
//! each that waits. `overlays::change` shows what would happen. The page has the
//! same words in `changes.js`.

pub mod run;

use eframe::egui::Ui;
use murmur_core::{Address, Label, Policy, PolicySource};
use murmur_proto::{
    ApprovalOf, Author, Change, ChangeInfo, Finisher, NamedChange, Outcome, RoomSettings,
};

use super::{short_flows, waiting};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    look,
    model::{MachinePolicy, machine_policy},
    overlays::{Overlay, change::Sheet},
    text,
    theme::{self, Tone},
};

/// What a change is about. What was before is known only of the shown room.
pub struct Facts {
    pub what: String,
    pub before: Option<String>,
    pub after: String,
    /// What it means, in a sentence.
    pub means: Option<String>,
    /// What stays as it is.
    pub rest: Option<String>,
    /// Messages then pass without the Human.
    pub is_trust: bool,
    /// What runs, in full.
    pub command: Option<String>,
}

impl Facts {
    fn new(what: impl Into<String>, before: Option<String>, after: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            before,
            after: after.into(),
            means: None,
            rest: None,
            is_trust: false,
            command: None,
        }
    }

    fn means(self, means: impl Into<String>) -> Self {
        Self {
            means: Some(means.into()),
            ..self
        }
    }
}

/// The agent that asks, if one does.
pub fn wisher_of(info: &ChangeInfo) -> Option<Address> {
    match &info.by {
        Author::Agent(agent) => Some(Address {
            agent: agent.clone(),
            machine: info.machine.clone(),
        }),
        _ => None,
    }
}

/// A command after `/murmur` in a Claude. All of it is on its card, so one click allows it.
fn is_typed(info: &ChangeInfo) -> bool {
    matches!(info.change, Some(Change::Typed { .. }))
}

/// Such as "api on desk asks for a change".
pub fn wisher_in(app: &App, room: &str, info: &ChangeInfo) -> String {
    match (wisher_of(info), &info.by) {
        (Some(who), _) if is_typed(info) => format!("Typed in {}", app.words_in(room, &who)),
        _ if is_typed(info) => format!("Typed in a Claude on {}", info.machine),
        (Some(who), _) => format!("{} {}", app.words_in(room, &who), run::wish(info)),
        (_, Author::Human) => "You asked for a change".into(),
        _ => format!("Somebody on {} asks for a change", info.machine),
    }
}

pub fn finisher(finisher: Finisher) -> &'static str {
    match finisher {
        Finisher::Reviewer => "A reviewer",
        Finisher::Human => "You",
    }
}

fn word(policy: Option<Policy>, none: &str) -> String {
    policy.map_or_else(|| none.into(), |policy| look::policy(policy).word.into())
}

fn on_off(is_on: bool) -> &'static str {
    if is_on { "On" } else { "Off" }
}

/// The settings of a room, if that one is shown.
fn settings<'a>(app: &'a App, room: &str) -> Option<&'a RoomSettings> {
    app.model.settings().filter(|_| app.is_here(room))
}

pub fn facts(app: &App, room: &str, change: &NamedChange) -> Facts {
    let shown = app.model.status.as_ref().filter(|_| app.is_here(room));
    match change {
        Change::Approval { of, policy } => approval(app, room, of, *policy),
        Change::Lead { agent } => {
            let before = shown.and_then(|status| status.lead.as_ref());
            Facts::new(
                "The lead",
                before.map(Address::to_string),
                agent.to_string(),
            )
            .means(format!(
                "{agent} then splits up work and gathers the results. It can allow nothing \
                     for you."
            ))
        }
        Change::StartLead { machine, .. } => {
            Facts::new("A new lead", None, format!("starts on {machine}")).means(format!(
                "A new Claude starts on {machine}, leads from then on and uses your Claude plan."
            ))
        }
        Change::Include { agent, .. } => {
            Facts::new(format!("{agent} counts too"), Some("No".into()), "Yes")
                .means("What is set between the agents of this room then counts for it as well.")
        }
        Change::Work { agent, project } => {
            let now = app.model.work_of(agent).filter(|_| app.is_here(room));
            let none = || "None".to_owned();
            let before = now.map(|now| now.project.clone().unwrap_or_else(none));
            let what = format!("{agent} works in");
            let after = project.as_ref().map_or_else(none, |one| one.key.clone());
            Facts::new(what, before, after).means(match project {
                Some(one) => format!(
                    "It can then read and change the tasks in {}, and gets work from there.",
                    one.key
                ),
                None => "It then gets no more tasks.".into(),
            })
        }
        Change::RoomTasks { on } => {
            let before = Some(on_off(!on).into());
            Facts::new("Tasks of the room", before, on_off(*on)).means(match on {
                true => "Its agents then work on tasks from Plane, each in its own project.",
                false => "Its agents get no more tasks. What is in Plane stays there.",
            })
        }
        Change::RoomFinisher { finisher: to } => {
            let before = settings(app, room).map(|now| finisher(now.finisher).into());
            Facts::new("Who finishes tasks", before, finisher(*to)).means(match to {
                Finisher::Human => "Each finished task then waits for you.",
                Finisher::Reviewer => "A task is then done without you once a reviewer accepts it.",
            })
        }
        Change::RoomLeadBegins { allowed } => {
            let word = |begins: bool| match begins {
                true => "The lead begins",
                false => "Ask you first",
            };
            let before = Some(word(!allowed).into());
            Facts::new("Tasks that others write", before, word(*allowed)).means(match allowed {
                true => "Whoever can write in Plane can then set your agents to work.",
                false => "murmur asks you before one begins.",
            })
        }
        Change::Level {
            project,
            key,
            level,
            ..
        } => {
            let now = settings(app, room);
            let mut projects = now.into_iter().flat_map(|now| &now.projects);
            let before = projects.find(|one| one.id == *project);
            let before = before.map(|one| one.level.preset.word().to_owned());
            let what = format!("How murmur checks {}", text::clean(key));
            Facts::new(what, before, level.preset.word()).means(level.preset.about())
        }
        Change::Program {
            project,
            key,
            command,
        } => {
            let now = settings(app, room);
            let mut projects = now.into_iter().flat_map(|now| &now.projects);
            let before = projects.find(|one| one.id == *project);
            let word = |command: &Option<String>| match command {
                Some(command) => text::clean(command).to_string(),
                None => "nothing".to_owned(),
            };
            let before = before.map(|one| word(&one.program));
            let what = format!(
                "What agents run before they finish a task of {}",
                text::clean(key)
            );
            Facts::new(what, before, word(command)).means(match command {
                Some(_) => "murmur looks whether it ended well, and does not run it itself.",
                None => "Agents then finish tasks without it.",
            })
        }
        Change::Plane { address, workspace } => {
            Facts::new("Plane", None, format!("{address}, {workspace}"))
                .means("Tasks are then read from there and written to it.")
        }
        Change::You { person } => {
            let name = person.as_ref().map_or("Nobody", |person| &person.name);
            Facts::new("You in Plane", None, text::clean(name))
                .means("Tasks of this account count as yours, and may begin without asking you.")
        }
        Change::MoveAgent { agent, room: to } => {
            let known = app.rooms().iter().any(|one| one.id == *to);
            let to = match known {
                true => app.room_called(to),
                false => "another room".into(),
            };
            Facts::new(agent.to_string(), None, format!("goes to {to}"))
                .means("Its project and roles here end, and so do its open messages.")
        }
        Change::RenameRoom { name } => {
            let before = shown.and_then(|status| status.room.as_ref());
            let before = before.map_or_else(|| app.room_called(room), Label::to_string);
            Facts::new("Name of the room", Some(before), name.to_string())
                .means("Everything in it stays. Others join with the new name.")
        }
        Change::Leave { machine } => Facts::new(machine.to_string(), None, "leaves the room")
            .means(format!("What {machine} has of this room is deleted there.")),
        Change::PlaneKey { machine } => {
            Facts::new("The key of Plane", None, format!("goes to {machine} too")).means(format!(
                "{machine} can then do in Plane all that the key allows. It is to stand in for \
                 the main machine, or to be it. If you did not choose that, say no."
            ))
        }
        Change::Typed {
            machine, command, ..
        } => Facts {
            // All of it, since one click allows it.
            command: Some(text::clean(command)),
            ..Facts::new("Runs once on", None, machine.to_string())
        },
        Change::Run {
            machine,
            command,
            folder,
            user,
        } => run::facts(machine, command, folder.as_deref(), user),
    }
}

fn approval(
    app: &App,
    room: &str,
    of: &ApprovalOf<Address, Label>,
    policy: Option<Policy>,
) -> Facts {
    let is_trust = policy == Some(Policy::Auto);
    let is_here = app.is_here(room);
    let (what, before, none, rest) = match of {
        ApprovalOf::Room => {
            let before = settings(app, room).map(|now| word(now.approval, "Not set"));
            let what = "Between the agents of this room".to_owned();
            (what, before, "Not set", "agents of other Humans.".into())
        }
        ApprovalOf::Agent(agent) => {
            let found = app.model.agent(agent).filter(|_| is_here);
            let before = found.map(|(_, found)| {
                let own = found.policy.source == PolicySource::Agent;
                word(own.then_some(found.policy.policy), "As its machine")
            });
            let what = format!("Messages to {agent}");
            (what, before, "As its machine", "all others.".into())
        }
        ApprovalOf::Machine(machine) => {
            let machines = app.model.status.iter().flat_map(|status| &status.machines);
            let mut found = machines.filter(|one| is_here && one.name == *machine);
            let before = found.next().and_then(|found| match machine_policy(found) {
                MachinePolicy::Set(policy) => Some(word(Some(policy), "")),
                MachinePolicy::Inherited => Some("Default (Ask)".into()),
                MachinePolicy::Unknown => None,
            });
            let what = format!("Messages to agents on {machine}");
            (what, before, "Default (Ask)", "all others.".into())
        }
    };
    Facts {
        rest: Some(rest),
        is_trust,
        ..Facts::new(what, before, word(policy, none))
    }
}

/// Groups of lines with a title.
pub type Groups = Vec<(&'static str, Vec<String>)>;

/// Who may then write to whom, in groups by what happens: in short, or each.
pub fn flows(app: &App, room: &str, outcome: &Outcome, is_short: bool) -> Groups {
    let named = |who: &Address| match app.is_here(room) && app.model.is_lead(who) {
        true => "the lead".into(),
        false => app.words_in(room, who),
    };
    let groups = [
        (Policy::Auto, "From then on, without asking you:"),
        (Policy::Inbox, "Without asking you, on its next turn:"),
        (Policy::Ask, "You are asked first:"),
        (Policy::Block, "No longer possible:"),
    ];
    let groups = groups.into_iter().map(|(policy, title)| {
        let flows = outcome.flows.iter().filter(|flow| flow.after == policy);
        let flows: Vec<_> = flows.collect();
        if is_short {
            let is_allowed = matches!(policy, Policy::Auto | Policy::Inbox);
            return (title, short_flows::lines(&flows, is_allowed, named));
        }
        let lines = flows.iter().map(|flow| {
            let from: Vec<_> = flow.from.iter().map(named).collect();
            format!("{} → {}", from.join(", "), app.words_in(room, &flow.to))
        });
        (title, lines.collect())
    });
    groups.filter(|(_, lines)| !lines.is_empty()).collect()
}

pub fn card(app: &mut App, ui: &mut Ui, room: &str, info: &ChangeInfo) {
    let who = wisher_of(info);
    let mut is_opened = false;
    let (mut is_refused, mut is_allowed) = (false, false);
    kit::block(ui, |ui| {
        kit::line(ui, 22.0, |ui| {
            kit::icon(ui, icons::HAND_PALM, theme::ICON_CARD, Tone::Warn);
            kit::right(ui, |ui| {
                let when = text::when(info.at, text::now());
                kit::faint(ui, when).on_hover_text(text::exact(info.at));
                let across = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
                ui.with_layout(across, |ui| {
                    let font = kit::strong(ui);
                    match &who {
                        Some(who) if !is_typed(info) => {
                            let named = app.named_in(room, who);
                            kit::agent_name(ui, &named, font, run::wish(info));
                        }
                        _ => {
                            kit::text(ui, wisher_in(app, room, info), font, None);
                        }
                    }
                });
            });
        });
        let facts = info.change.as_ref().map(|change| facts(app, room, change));
        kit::well(ui, |ui| match &facts {
            Some(facts) => kit::Change {
                what: &facts.what,
                from: facts.before.as_deref().unwrap_or_default(),
                to: &facts.after,
            }
            .show(ui),
            None => {
                let words = "This machine cannot show it. Update murmur here, or say no.";
                kit::note(ui, words);
            }
        });
        if let Some(outcome) = info.outcome.as_ref().filter(|_| is_typed(info)) {
            for note in &outcome.notes {
                kit::note(ui, text::clean(note));
            }
        }
        if let Some(command) = facts.as_ref().and_then(|facts| facts.command.as_ref()) {
            kit::command(ui, command);
        }
        waiting::reason(ui, "Why", &info.why);
        let on_its_way = "Your answer is on its way";
        let is_answering = app.is_answering_change(info.id);
        let blocked = app.model.blocked().or(is_answering.then_some(on_its_way));
        kit::controls(ui, |ui| {
            if is_typed(info) {
                let closed = info.blocked.as_ref().map(|it| it.message.as_str());
                let allow = Button::new("Allow").primary().blocked(blocked.or(closed));
                is_allowed = ui.add(allow).clicked();
            } else {
                let see = match run::is_run(info) {
                    true => "Look and allow",
                    false => "See what it does",
                };
                let see = Button::new(see).primary().blocked(blocked);
                is_opened = ui.add(see).clicked();
            }
            let no = Button::new("No").danger().blocked(blocked);
            is_refused = ui.add(no).clicked();
            kit::right(ui, |ui| super::home::its_work(app, ui, room, who));
        });
    });
    // The card that was here before may have been meant.
    if app.inbox.is_settling() {
        return;
    }
    if is_opened {
        let sheet = Sheet::waiting(info.clone(), room.to_owned(), false);
        app.overlay = Some(Overlay::Change(Box::new(sheet)));
    } else if is_refused || is_allowed {
        app.answer_change(info.clone(), room.to_owned(), is_allowed);
    }
}
