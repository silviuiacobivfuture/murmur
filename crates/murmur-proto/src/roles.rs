//! Who leads, and what a machine tells about that and about the page. Also what is left
//! of roles that moved only with a yes, which versions before 0.9 had: it is read, since
//! logs and older machines have it, and nobody writes it any more.

use murmur_core::{Address, Label, MachineId};
use serde::{Deserialize, Serialize};

use crate::{
    EntryId, Failure, LeadAsk, LeadChange, LeadGone, PageInfo, PageRank, Record, Secret, TrustFacts,
};

/// The longest handover to a new lead.
pub const MAX_HANDOVER: usize = 16 * 1024;
/// The environment variable by which the hooks of a Claude know that murmur just
/// started it to lead. It holds a random key that works once.
pub const START_KEY: &str = "MURMUR_START";
/// Environment variable with the marks of the texts that are in the system prompt of a
/// Claude, see `ContextPart::named_mark`.
pub const CONTEXT_MARKS: &str = "MURMUR_CONTEXT";
/// How prompts begin that murmur itself gives to a Claude. They are not the
/// Human's.
pub const OWN_PROMPT: &str = "[murmur]";

/// A device that is signed in on the page, whatever it is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PhoneId(pub [u8; 16]);

/// What moved from one machine to another only if the Human accepted it, before 0.9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Served the page for all of the Human's rooms.
    Main,
    /// The usual place for the lead of one room.
    #[serde(rename = "home")]
    Lead,
}

/// How a request to move a role ended, before 0.9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleEnd {
    /// The new holder has it and says so.
    Done,
    /// Both sides accepted, but the new holder did not report in.
    Failed,
    Expired,
    /// Cancelled, or one of the two machines went away.
    Withdrawn,
    /// The role moved in another way.
    Overtaken,
}

/// A request to move a role, before 0.9.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleRequest {
    pub id: EntryId,
    pub role: Role,
    /// The machine where it was asked for.
    pub from: Label,
    pub holder: Label,
    pub to: Label,
    /// In Unix milliseconds.
    pub at: u64,
    pub holder_accepted: bool,
    pub receiver_accepted: bool,
    /// This machine is one of the two and has not accepted yet. What the Human
    /// accepts in its window or terminal counts for this side only.
    pub is_side: bool,
    /// This machine serves the page, so accepting there counts for both sides.
    pub is_page: bool,
    /// The holder is away for so long that it was replaced, and the one who
    /// stands in is to have the role for good. Only its page can accept that.
    #[serde(default)]
    pub holder_away: bool,
}

/// A request to move a role that is over, before 0.9.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndedRequest {
    pub id: EntryId,
    pub role: Role,
    pub to: Label,
    pub how: RoleEnd,
    /// When that was known here, in Unix milliseconds.
    pub at: u64,
}

/// How the holder of a role was doing, before 0.9.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Holding {
    /// This machine cannot tell, for example because its own network is down.
    #[default]
    Unknown,
    Here,
    /// Not reachable, but not for long enough to be replaced.
    Missing,
    /// `Holder::standing_in` does its work.
    Replaced,
    /// It is back and waits before it asks for the role.
    Returning,
    /// The Human accepted that the role moves, and it is on its way.
    Moving,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    pub machine: Label,
    /// Whether the Human chose it, rather than murmur by its rule.
    pub is_chosen: bool,
    #[serde(default)]
    pub state: Holding,
    #[serde(default)]
    pub standing_in: Option<Label>,
}

/// How the lead is doing. `Status::lead` names the agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Leading {
    /// Nobody led this room yet, or this version does not say.
    #[default]
    None,
    Here,
    /// The Human has to decide.
    Away {
        /// Who led, under the last known name.
        agent: Address,
        /// In Unix milliseconds.
        since: u64,
        /// Whether murmur can start it again.
        restartable: bool,
        /// Why the last attempt to start a new one failed.
        #[serde(default)]
        failure: Option<Failure>,
        /// murmur could give the lead to nobody: what is missing, and what to do.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        missing: Option<String>,
        /// Nobody is to come back: an older version removed it, or nobody ever led.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        removed: bool,
    },
    /// The Human wanted to wait, or nobody to lead. Only from a daemon before 0.9.
    Waiting {
        agent: Address,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        removed: bool,
    },
    Starting {
        machine: Label,
    },
}

/// Who leads, and who serves the page, as this machine sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Roles {
    /// Before 0.9, as `order`, `lead_on` and `ended`. Always empty now.
    pub main: Option<Holder>,
    /// Where the page is now, also if another machine serves it.
    pub page_url: Option<String>,
    pub order: Vec<Label>,
    #[serde(rename = "home")]
    pub lead_on: Option<Holder>,
    pub leading: Leading,
    /// The Human allowed starts on this machine before murmur also started leads there by
    /// itself, and was not told yet. `StartAsk::Keep` or a new yes or no answers.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tells_starts: bool,
    /// Why the present one leads, if murmur chose it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead_change: Option<LeadChange>,
    /// Why murmur started it on its machine, in one sentence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead_place: Option<String>,
    /// The room has no lead, and murmur needs the Human for one.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::facts::readable"
    )]
    pub lead_asks: Option<LeadAsk>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ended: Vec<EndedRequest>,
    /// `None` from a daemon before 0.9.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<PageInfo>,
}

/// What a machine tells the Human's other ones about its part in the roles.
/// Fields may be added at any time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleFacts {
    /// Where its page is, or would be if it served one.
    pub page_url: Option<String>,
    /// The same over https, if it has a certificate for that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secure_url: Option<String>,
    /// Its page is on, with the rooms and not only a signpost.
    pub serving: bool,
    /// Its page can start.
    pub able: bool,
    /// For which choice it serves, before 0.9. Always `None` now.
    pub under: Option<EntryId>,
    /// The page was on there before one machine served it for all. Always `false` now.
    pub wanted: bool,
    /// Where it would start new leads of the room, before 0.9. Always `None` now.
    #[serde(rename = "home")]
    pub lead_on: Option<MachineId>,
    /// It puts another lead in place of one that is gone, as murmur does since 0.9.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub follows: bool,
    /// What it thinks of a lead that seems to be gone. Only together do machines know
    /// whether it is the lead or the network.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::facts::readable"
    )]
    pub lead_gone: Option<SeenGone>,
    /// What it counted about itself, to choose where a lead starts. `None` for a machine
    /// with murmur from before 0.9.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::facts::readable"
    )]
    pub record: Option<Record>,
    /// How many devices are signed in there.
    pub phones: usize,
    /// How many rooms its page shows.
    #[serde(rename = "sessions")]
    pub rooms: usize,
    /// The Human allowed on this machine that others make it start a Claude.
    pub start_allowed: bool,
    #[serde(deserialize_with = "crate::facts::readable")]
    pub start: Option<Start>,
    /// Where a new lead of this room can start there: folders that
    /// Claude Code trusts, murmur's own among them.
    pub folders: Vec<String>,
    /// A lead started here asks for permissions in murmur.
    pub asks_permission: bool,
    /// Its part in the phone app. `None` as long as nobody ever turned that on.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::facts::readable"
    )]
    pub trust: Option<TrustFacts>,
    /// `None` for a machine with murmur from before 0.9.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::facts::readable"
    )]
    pub page: Option<PageRank>,
}

/// That a lead is gone, as one machine sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenGone {
    /// The choice of lead that this is about.
    pub chosen: EntryId,
    pub why: LeadGone,
}

/// The last attempt to start a lead on a machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Start {
    /// Since when, in Unix milliseconds.
    Running(u64),
    Failed(Failure),
}

/// Lets a device in once, on another machine than the one where it signed in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pass {
    pub machine: Label,
    /// The address of the page there.
    pub url: String,
    /// The same over https, if it has that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secure_url: Option<String>,
    /// Empty if the phone has it already.
    pub code: Secret,
    /// The hash of the code, which is no secret among the Human's machines and
    /// unknown to all others.
    #[serde(default)]
    pub mark: String,
    /// What a machine of the Human answers at this address to whoever shows the
    /// first half of `mark`. It is another one for any other address, so nobody can
    /// pass the question on.
    #[serde(default)]
    pub seal: String,
}
