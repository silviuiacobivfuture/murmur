//! What the Human should know about a change besides who can then write to whom.

use std::collections::BTreeSet;

use murmur_core::{MachineId, Policy, command_notes, show_command};
use murmur_proto::{ApprovalOf, Change, Preset, ProjectRef};

use crate::Engine;

impl Engine {
    /// In words, what the flows do not show.
    pub(super) fn notes(&self, change: &Change, unknown: &BTreeSet<MachineId>) -> Vec<String> {
        let name = |id: &MachineId| self.members.name(*id);
        let mut notes: Vec<_> = unknown
            .iter()
            .filter_map(name)
            .map(|name| format!("{name} is away, so what is set there now is not known."))
            .collect();
        if let Change::Timed { .. } = change {
            notes.push("After its end, what was set before counts again.".into());
        }
        match &change.plain() {
            Change::Approval {
                policy: Some(Policy::Auto),
                of: ApprovalOf::Room,
            } => notes.push(
                "Every program on the machines of these agents can then write to them without you."
                    .into(),
            ),
            // The flows name only the agents of now, and seldom those of a guest.
            Change::Approval {
                policy: Some(Policy::Auto | Policy::Inbox),
                of: ApprovalOf::Agent(_) | ApprovalOf::Machine(_),
            } => notes.push(
                "It counts for all who write, also agents that join later and agents of other \
                 people in this room."
                    .into(),
            ),
            Change::StartLead {
                folder: Some(folder),
                ..
            } => notes.push(format!("It starts in the folder {folder}.")),
            // The key is only what whoever asks calls it.
            Change::Work {
                project: Some(project),
                ..
            } => {
                let is_other = |one: &ProjectRef| one.key == project.key && one.id != project.id;
                if self.projects().iter().any(is_other) {
                    notes.push(format!(
                        "Another project here is called {} too.",
                        project.key
                    ));
                }
                notes.push(format!(
                    "The ID of this project in Plane is {}.",
                    project.id.0
                ));
            }
            Change::Level { level, .. } if level.preset == Preset::Off => notes.push(
                "Agents then work without tasks there, and nobody reviews their work. Open                  tasks stay in Plane as they are."
                    .into(),
            ),
            Change::Program {
                command: Some(command),
                ..
            } => notes.push(format!(
                "Each agent runs `{command}` with its own permissions before it finishes a task. \
                 murmur runs nothing itself."
            )),
            Change::ForGuest { name, wish, .. } => {
                notes.push(format!("{name} has full access here and asks for it."));
                notes.push(wish.words().1.into());
            }
            Change::MoveAgent { .. } => notes.push(
                "Its roles, project and settings here end. In the other room, what is set \
                 for its machine there counts."
                    .into(),
            ),
            // With the old address, so that a yes is outdated once that is another.
            Change::Plane { .. } => notes
                .extend(self.allowed_plane().map(|(address, workspace)| {
                format!(
                    "The key for {address}, workspace {workspace}, is not used for another Plane. \
                     Tasks wait until you connect the room again, with a key for the new one."
                )
            })),
            Change::Leave { machine } => notes.extend(
                name(machine).map(|name| format!("{name} deletes what it has of this room.")),
            ),
            // The screens show these as they are, so that the command is the same on all.
            Change::Run {
                command,
                folder,
                user,
                ..
            } => {
                notes.push(format!("The command: {}", show_command(command)));
                notes.extend(command_notes(command));
                let folder = folder
                    .as_deref()
                    .map_or("the home folder".into(), show_command);
                notes.push(format!(
                    "It runs once, as {user}, in {folder}. It can do all that {user} can do there."
                ));
                notes.push(
                    "The agent gets what the command says. It stays in the history, so it must \
                     hold no password."
                        .into(),
                );
            }
            Change::Typed { command, .. } => {
                notes.push(
                    "It runs once, as if you typed it in a terminal. Your yes is possible for \
                     one hour."
                        .into(),
                );
                if command.contains(" --file ") {
                    notes.push("The files go as they are at the moment of your yes.".into());
                }
                notes.push(
                    "An agent can make this look typed. If you did not type it, say no.".into(),
                );
            }
            _ => {}
        }
        notes
    }
}
