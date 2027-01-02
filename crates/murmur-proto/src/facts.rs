//! What machines tell about themselves.

use std::collections::BTreeMap;

use murmur_core::{Label, Resolved};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{
    EndedSubagent, EntryId, Failure, LimitFacts, Moved, OwnFacts, PageFacts, Release, RoleFacts,
    Starts, Subagent, TaskId, Tools, Tune, TurnEnd, UsedFacts, Warning,
};

/// What a machine tells about itself. Fields may be added at any time, and kinds to
/// the enums in them. A part that cannot be read is no news about that part only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// The version of murmur that runs there.
    pub version: String,
    #[serde(deserialize_with = "readable")]
    pub update: Option<Update>,
    /// Running subagents of each agent, oldest first.
    #[serde(deserialize_with = "readable_values")]
    pub subagents: BTreeMap<Label, Vec<Subagent>>,
    /// Agents that were started with `murmur claude`, so murmur can restart
    /// them.
    pub restartable: Vec<Label>,
    /// The receive policy for agents without their own. `None` for a machine
    /// that never said, which means 0.1.6 or older.
    #[serde(deserialize_with = "readable")]
    pub policy: Option<Resolved>,
    /// `None` for a machine with 0.2.1 or older, which can have no role.
    #[serde(deserialize_with = "readable")]
    pub roles: Option<RoleFacts>,
    /// Answers that the Human read on that machine, at most `MAX_READ`.
    pub read: Vec<EntryId>,
    /// The newest version that this machine heard of.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub release: Option<Release>,
    /// How the last turn of agents ended, if there was more to say about it.
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "readable_values"
    )]
    pub turns: BTreeMap<Label, LastTurn>,
    /// Agents that somebody chose for tasks in Plane. Only the lead gives them out.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "readable_items"
    )]
    pub chosen: Vec<ChosenAgent>,
    /// What is there for agents and for the Human.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub tools: Option<Tools>,
    /// What is wrong with the machine now, such as a full disk.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "readable_items"
    )]
    pub warnings: Vec<Warning>,
    /// Subagents that ended a short time ago, newest last.
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "readable_values"
    )]
    pub ended_subagents: BTreeMap<Label, Vec<EndedSubagent>>,
    /// `None` for a machine with 0.6.0 or older.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub starts: Option<Starts>,
    /// About the Human's machines and their password. Only between those.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub own: Option<OwnFacts>,
    /// `SoundSettings` as JSON, and when they were set. Only in the group of the Human's
    /// machines.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub sounds: Option<(u64, String)>,
    /// Whether agents may not read the log, and when that was set. Only in the group too.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub log_closed: Option<(u64, bool)>,
    /// Whether new agents get a window, and when that was set. Only in the group too.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub start_windows: Option<(u64, bool)>,
    /// About the page and who signed in there. Only in the group too.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub page: Option<PageFacts>,
    /// The model and the effort of agents, as far as murmur knows them.
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "readable_values"
    )]
    pub tunes: BTreeMap<Label, Tuned>,
    /// With what new agents of the room start, and when that was set.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub start_tune: Option<(u64, Tune)>,
    /// The colour of each agent.
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "readable_values"
    )]
    pub hues: BTreeMap<Label, u8>,
    /// What agents with a limit did since the last word of the Human, and which of them
    /// stopped. Only for own machines.
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "readable_values"
    )]
    pub limits: BTreeMap<Label, LimitFacts>,
    /// What was counted here. `None` for a machine that does not count. Only for own ones.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub used: Option<UsedFacts>,
    /// It shows what people write to each other. `false` for 0.8.0 and older.
    #[serde(skip_serializing_if = "crate::room::is_false")]
    pub people: bool,
    /// What it did after the last update, and what waits. Only for own machines.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub moved: Option<Moved>,
}

/// What a list shows of an agent. `DriveAsk::Look` has the rest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuned {
    pub tune: Tune,
    /// Of its running subagents, by ID.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub subagents: BTreeMap<String, Tune>,
    /// Another number means that there is something new to look at.
    pub mark: u64,
}

/// Nothing instead of what this version cannot read.
pub(crate) fn readable<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(
    from: D,
) -> Result<T, D::Error> {
    let value = Value::deserialize(from)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Leaves out the agents for which this version cannot read it.
fn readable_values<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    from: D,
) -> Result<BTreeMap<Label, T>, D::Error> {
    let all = BTreeMap::<String, Value>::deserialize(from)?.into_iter();
    let read = |(name, value): (String, Value)| {
        Some((name.parse().ok()?, serde_json::from_value(value).ok()?))
    };
    Ok(all.filter_map(read).collect())
}

pub(crate) fn readable_items<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    from: D,
) -> Result<Vec<T>, D::Error> {
    let all = Vec::<Value>::deserialize(from)?.into_iter();
    Ok(all
        .filter_map(|one| serde_json::from_value(one).ok())
        .collect())
}

/// How a turn ended, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastTurn {
    pub end: TurnEnd,
    /// In Unix milliseconds.
    pub at: u64,
}

/// Somebody set the label of an agent on a task in Plane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChosenAgent {
    pub task: TaskId,
    pub agent: Label,
}

/// An update that was asked for from any machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Update {
    Running,
    /// The newest version is installed already.
    Current,
    Failed(Failure),
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// Kinds that no version has yet, and shapes that nobody expects.
    #[test]
    fn a_kind_from_a_later_version_costs_only_its_own_part() {
        let said = r#"{"version":"9.0.0",
            "update":"on_the_moon",
            "subagents":{"api":[],"web":"many"},
            "restartable":["api"],
            "policy":{"policy":"whenever","source":"agent"},
            "roles":{"serving":true,"phones":2,"start":{"dreaming":1}},
            "read":[],
            "release":7,
            "turns":{
                "api":{"end":{"dreaming":{"of":"sheep"}},"at":1},
                "web":{"end":"asleep","at":2},
                "eye":{"end":"later","at":3},
                "No Name":{"end":"later","at":4}},
            "chosen":[
                {"task":{"elsewhere":1},"agent":"api"},
                {"task":{"plane":{"project":"p","item":"i"}},"agent":"web"}],
            "tools":{"claude":"on_the_moon"},
            "ended_subagents":{
                "api":[{"id":"s1","kind":"Explore","since":1,"at":2,"how":"eaten"}],
                "web":[{"id":"s2","kind":"Explore","since":1,"at":2,"how":"done"}]},
            "weather":"rain"}"#;
        let facts: Facts = serde_json::from_str(said).unwrap();
        assert_eq!(facts.version, "9.0.0");
        assert_eq!(
            (&facts.update, &facts.policy, &facts.release),
            (&None, &None, &None)
        );
        assert_eq!(facts.subagents.len(), 1);
        assert_eq!(facts.restartable.len(), 1);
        let roles = facts.roles.unwrap();
        assert!(roles.serving && roles.phones == 2 && roles.start.is_none());
        let turns: Vec<_> = facts.turns.iter().collect();
        assert_eq!(turns.len(), 1, "{turns:?}");
        assert_eq!(
            (turns[0].0.as_str(), &turns[0].1.end),
            ("eye", &TurnEnd::Later)
        );
        let chosen: Vec<_> = facts.chosen.iter().map(|one| one.agent.as_str()).collect();
        assert_eq!(chosen, ["web"]);
        assert_eq!(facts.tools, None);
        let ended: Vec<_> = facts.ended_subagents.values().flatten().collect();
        assert_eq!((ended.len(), ended[0].id.as_str()), (1, "s2"));
    }
}
