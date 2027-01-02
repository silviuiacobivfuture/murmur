//! What murmur's module in a Claude tells by itself.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    AccountTold, ContextUse, CostTold, FoundCommand, LiveParts, PlanWindow, Tune, TurnUsed,
    room::is_false,
};

/// What a Claude says about itself. Only what is there changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Told {
    /// What Claude Code itself would use now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<Tune>,
    /// The Human chose something else in the terminal, and that counts.
    #[serde(skip_serializing_if = "is_false")]
    pub dropped: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<Vec<FoundCommand>>,
    /// What running subagents use, by ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subagents: Option<BTreeMap<String, Tune>>,
    /// How much of the plan is used. An empty list: it has no plan, or does not know.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<Vec<PlanWindow>>,
    /// With which account it is logged in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<AccountTold>,
    /// Turns that ended since it told the last ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub turns: Vec<TurnUsed>,
    /// What its last request filled the context with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<ContextUse>,
    /// What the whole conversation cost, as Claude Code estimates it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<CostTold>,
    /// Its MCP servers and plugins, and how they stand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parts: Option<LiveParts>,
}
