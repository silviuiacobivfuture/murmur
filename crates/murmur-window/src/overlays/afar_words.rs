//! The words of each sheet that sets a machine, and the names of its fields.

use super::{
    afar::{AfarEdit, What},
    afar_keys,
};
use crate::manage::Kept;

impl AfarEdit {
    pub(super) fn title(&self) -> (String, String) {
        let name = &self.machine;
        match &self.what {
            What::NewRoom(_) => (
                format!("New room on {name}"),
                "Your other machines and agents can join it with your murmur password.".into(),
            ),
            What::RenameRoom(_, old) => (
                format!("Rename the room {old}"),
                "It has the new name on all of its machines.".into(),
            ),
            What::Bring(_, room) => (
                format!("Add {name} to {room}"),
                format!("{name} is then in {room} as well. Its other rooms stay."),
            ),
            What::Default(kept, _) => (
                format!("Default {} on {name}", kept.word()),
                format!("{} Rooms that are there keep theirs.", kept.about()),
            ),
            What::RemoveDefault(kept) => (
                format!("Remove the default {} on {name}", kept.word()),
                "Rooms that are there keep theirs.".into(),
            ),
            What::History(_) => (
                format!("What {name} keeps"),
                "It deletes older history beyond these numbers, and that cannot be undone. An \
                 empty field keeps all of it."
                    .into(),
            ),
            What::Files(_) => (
                format!("Files on {name}"),
                "If the space is full, it deletes the oldest files from other machines. Larger \
                 files than the second number come when you ask for them. 0 means all of them."
                    .into(),
            ),
            What::Terminal => (
                format!("Program for new agents on {name}"),
                "New agents start in a window of this program. Empty: murmur finds one.".into(),
            ),
            What::Keys(_) => (
                format!("Hotkeys on {name}"),
                "Write keys such as Super+Shift+C or F9. If the desktop uses them already, murmur \
                 says so and changes nothing. An empty field keeps its key. If all are empty, \
                 murmur chooses."
                    .into(),
            ),
            What::Port(_) => (
                format!("Port of the SSH server on {name}"),
                "murmur looks for the SSH server at this port. It changes nothing in the server \
                 itself."
                    .into(),
            ),
            What::Net(net) => (
                format!("Move {name} to {net}?"),
                format!(
                    "All connections of {name} end for a moment. If it cannot be reached there in \
                     2 minutes, it goes back by itself."
                ),
            ),
        }
    }

    /// The name of each field, and whether it hides what is typed.
    pub(super) fn fields(&self) -> Vec<(String, bool)> {
        let plain = |name: &str| (name.to_owned(), false);
        let secret = |name: &str| (name.to_owned(), true);
        let shown = |kept: &Kept| match self.is_this {
            true => format!("Default {} until now", kept.word()),
            false => "Murmur password".into(),
        };
        match &self.what {
            What::NewRoom(_) => vec![
                plain("Name of the room"),
                secret("Murmur password"),
                secret("PIN. Empty: none"),
            ],
            What::RenameRoom(..) => vec![plain("Name of the room")],
            What::Bring(..) => vec![plain("Its name in that room"), secret("Murmur password")],
            What::Default(kept, is_set) => {
                let word = kept.word();
                let mut all = vec![
                    (format!("New default {word}"), true),
                    (format!("New default {word} again"), true),
                ];
                if *is_set {
                    all.push((shown(kept), true));
                }
                all
            }
            What::RemoveDefault(kept) => vec![(shown(kept), true)],
            What::History(_) => vec![plain("Newest messages per agent"), plain("Newest clips")],
            What::Files(_) => vec![
                plain("Space for files, in GB"),
                plain("Largest file that comes by itself, in MB"),
            ],
            What::Terminal => vec![plain("Program, such as kitty")],
            What::Port(_) => vec![plain("Port")],
            What::Keys(_) => afar_keys::NAMES.map(|(_, name)| plain(name)).into(),
            What::Net(_) if self.is_this => vec![secret("Murmur password")],
            What::Net(_) => Vec::new(),
        }
    }
}
