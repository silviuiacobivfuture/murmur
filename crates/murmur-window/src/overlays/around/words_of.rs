//! The title of each sheet, and the word on its button.

use super::{AroundSheet, What, called};
use crate::app::App;

impl AroundSheet {
    pub(super) fn words(&self, app: &App) -> (String, String) {
        match &self.what {
            What::FindMe => (
                "Let people on your net find you?".into(),
                "Show my name".into(),
            ),
            What::ShowRoom => {
                let status = app.model.status.as_ref();
                let room = status.and_then(|status| status.room.as_ref());
                let room = room.map_or_else(String::new, |room| format!(" {room}"));
                (
                    format!("Show the room{room} on your net?"),
                    "Show this room".into(),
                )
            }
            What::Join(_, room) => (format!("Ask to join {}", room.name), "Ask".into()),
            What::Agent(one) => (format!("Ask {} for an agent", called(one)), "Ask".into()),
            What::Enter(asked) => {
                let title = format!("Enter the room {}?", asked.room);
                (title, "Enter the room".into())
            }
            What::Yes(knock) => match &knock.agent_for {
                Some(home) => {
                    let title = format!("Enter the room {home} of {}?", knock.name);
                    (title, "Enter their room".into())
                }
                None => {
                    let title = format!("Let {} into this room?", knock.name);
                    (title, format!("Let {} in", knock.name))
                }
            },
            What::No(knock) => {
                let label = if self.block {
                    "Say no and block"
                } else {
                    "Say no"
                };
                (format!("Say no to {}?", knock.name), label.into())
            }
        }
    }
}
