//! What a lead knows and the next one needs. It lives in the room and not in a conversation,
//! since the lead can be gone at any moment.

use murmur_proto::{Reply, Request, RoomAsk, Sender};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;

use crate::{AgentError, text, tools::Caller};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LeadNotesArguments {
    /// All of your notes, in place of the ones before, at most 4,000 characters: the plan, what the Human decided, who does what, and what waits. No passwords and no keys. Leave it out to read
    #[serde(default)]
    text: Option<String>,
}

impl Caller<'_> {
    pub(crate) async fn lead_notes(
        &mut self,
        asked: LeadNotesArguments,
    ) -> Result<String, AgentError> {
        let from = Sender::Agent(self.identify().await?.address.agent);
        let is_reading = asked.text.is_none();
        let ask = RoomAsk::LeadNotes {
            from,
            text: asked.text,
        };
        match self.client.request(&Request::Room(ask)).await? {
            Reply::LeadNotes { notes } if is_reading => {
                if notes.is_empty() {
                    return Ok("No lead wrote notes yet.\n".into());
                }
                let shown = notes.iter().map(|one| {
                    let said = text::block(&one.text, 8_000);
                    format!(
                        "{} wrote at {}:\n{}\n",
                        one.by,
                        text::utc(one.at),
                        said.text
                    )
                });
                Ok(shown.collect::<Vec<_>>().join("\n"))
            }
            Reply::LeadNotes { .. } => {
                Ok("Written. The next lead gets them, and the Human can read them.\n".into())
            }
            _ => Err(AgentError::UnexpectedReply),
        }
    }
}
