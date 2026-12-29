//! What the Human should know about a change besides who can then write to whom.

use std::collections::BTreeSet;

use murmur_core::{MachineId, Policy};
use murmur_proto::{ApprovalOf, Change};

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
        match change {
            Change::Approval {
                policy: Some(Policy::Auto),
                of: ApprovalOf::Team(_),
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
            Change::Project {
                project,
                key,
                on: true,
                ..
            } => {
                let teams = self.team_state().teams.values();
                let mut all = teams.flat_map(|team| &team.projects);
                if all.any(|one| one.key == *key && one.id != *project) {
                    notes.push(format!("Another project here is called {key} too."));
                }
                notes.push(format!("The ID of this project in Plane is {}.", project.0));
            }
            Change::MoveAgent { .. } => notes.push(
                "It leaves its teams here, and its settings end. In the other room, what is set \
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
            _ => {}
        }
        notes
    }
}
