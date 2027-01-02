//! How agents travel between machines. These bytes have no names, so a field more would end
//! the connection to every other version. What is new goes into `Facts`.

use murmur_core::{Label, Resolved};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{AgentInfo, AgentStatus};

#[derive(Serialize, Deserialize)]
struct Sent(Label, String, AgentStatus, Resolved, String, String, u64);

pub(super) fn serialize<S: Serializer>(all: &[AgentInfo], to: S) -> Result<S::Ok, S::Error> {
    to.collect_seq(all.iter().cloned().map(|one| {
        Sent(
            one.name,
            one.title,
            one.status,
            one.policy,
            one.folder,
            one.activity,
            one.since,
        )
    }))
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<AgentInfo>, D::Error> {
    let all = Vec::<Sent>::deserialize(from)?;
    let agent = |Sent(name, title, status, policy, folder, activity, since)| AgentInfo {
        name,
        title,
        status,
        policy,
        folder,
        activity,
        since,
        hue: None,
    };
    Ok(all.into_iter().map(agent).collect())
}
