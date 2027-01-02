//! What a local client can read. After an update, a window, `murmur desktop` or
//! the tools of a running Claude can be older than the daemon.

use serde::{Deserialize, Serialize};

use crate::{Event, Order, Request};

/// Raised with every kind of event or order that is added, since a client that
/// gets one it does not know can read nothing of the whole reply. 2 also knows
/// the error codes of 0.4.0, see `Codes`, and what is new in its inbox. 3 also knows
/// messages to subagents and texts for agents. 4 also knows `Activity::Sound`. 5 also
/// knows rooms shared with another person. 6 also knows the router, and what people ask each other.
/// 7 also knows answers of the router in its inbox.
pub const READS: u16 = 7;

/// A request as it is sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked<R = Request> {
    /// The `READS` of the client. 0 for 0.2.1 and older, which do not say.
    #[serde(default)]
    pub reads: u16,
    #[serde(flatten)]
    pub request: R,
}

impl<R> Asked<R> {
    pub fn new(request: R) -> Self {
        Self {
            reads: READS,
            request,
        }
    }
}

impl Event {
    /// Whether a client with this `READS` knows this kind.
    pub fn is_known_to(&self, reads: u16) -> bool {
        let since = match self {
            Self::Message(_)
            | Self::Progress { .. }
            | Self::ClipText(_)
            | Self::ClipFiles(_)
            | Self::MachineJoined { .. }
            | Self::MachineRemoved { .. }
            | Self::TeamChanged { .. }
            | Self::MachineRenamed { .. }
            | Self::Decision { .. }
            | Self::PolicySet { .. }
            | Self::AgentDismissed { .. }
            | Self::Answer(_)
            | Self::Reason { .. }
            | Self::Question(_)
            | Self::Lead { .. }
            | Self::NetNamed { .. }
            | Self::NetAllowed { .. }
            | Self::RoomMoved { .. }
            | Self::MachineOf { .. }
            | Self::HumanNamed { .. } => 0,
            Self::Order { order, .. } => match order {
                Order::Update | Order::Restart(_) => 0,
                Order::Start { .. } => 1,
            },
            Self::Main { .. }
            | Self::LeadPlace { .. }
            | Self::RoleAsked { .. }
            | Self::RoleAnswered { .. }
            | Self::RoleClosed { .. }
            | Self::LeadWait { .. }
            | Self::LeadStep(_)
            | Self::LeadNotes(_)
            | Self::Phone { .. }
            | Self::PhonePass { .. }
            | Self::Dialog(_)
            | Self::DialogAnswer { .. }
            | Self::DialogClosed { .. } => 1,
            Self::RoomSet { .. }
            | Self::TeamSet { .. }
            | Self::AgentRenamed { .. }
            | Self::ChangeAsked { .. }
            | Self::ChangeAnswered { .. }
            | Self::Template { .. }
            | Self::Task(_)
            | Self::RoomRenamed { .. }
            | Self::ConversationRemoved { .. }
            | Self::UpdateAnswered { .. }
            | Self::AgentNamed { .. }
            | Self::Later { .. } => 2,
            // A client gets the answer itself, and nothing of the other.
            Self::Settled(settled) => return settled.plain().is_known_to(reads),
            Self::Context(_) | Self::Altered(_) => 3,
            Self::ToSubagent { .. } | Self::TakenBack { .. } => 3,
            Self::Shared { .. } | Self::GuestDid { .. } => 5,
            Self::RouterSet(_) | Self::Routed(_) => 6,
            Self::Personal { .. } | Self::Bond { .. } => 6,
        };
        since <= reads
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{At, Secret, WorkAsk};

    /// Every shape that a request can have.
    #[test]
    fn a_request_says_what_its_client_reads_and_stays_the_same() {
        let work = WorkAsk {
            agent: "one@alpha".parse().unwrap(),
            subagent: None,
            at: At::Newest,
            wait_ms: 0,
        };
        for request in [
            Request::Status,
            Request::Unlock {
                pin: Secret("4711".into()),
            },
            Request::Work(work),
            Request::History {
                before: None,
                limit: 9,
                with: None,
            },
        ] {
            let json = serde_json::to_string(&Asked::new(&request)).unwrap();
            let asked: Asked = serde_json::from_str(&json).unwrap();
            assert_eq!((asked.reads, &asked.request), (READS, &request));
            // An older daemon reads it as before.
            assert_eq!(serde_json::from_str::<Request>(&json).unwrap(), request);
            // An older client says nothing.
            let json = serde_json::to_string(&request).unwrap();
            let asked: Asked = serde_json::from_str(&json).unwrap();
            assert_eq!((asked.reads, asked.request), (0, request));
        }
    }
}
