//! Reads `tailscale status --json`.

use std::{collections::HashMap, net::IpAddr};

use serde::Deserialize;

use crate::TailnetError;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Node {
    #[serde(rename = "HostName")]
    pub hostname: String,
    /// Its full name in the tailnet's DNS, if that is on.
    #[serde(rename = "DNSName", default, deserialize_with = "dns_name")]
    pub dns_name: Option<String>,
    #[serde(rename = "OS", default)]
    pub os: String,
    #[serde(rename = "UserID")]
    pub owner: u64,
    #[serde(rename = "TailscaleIPs", default, deserialize_with = "null_as_empty")]
    pub addresses: Vec<IpAddr>,
    #[serde(rename = "Online", default)]
    pub online: bool,
    #[serde(rename = "Tags", default, deserialize_with = "null_as_empty")]
    pub tags: Vec<String>,
    /// When the tailnet last heard of it, in Unix milliseconds. An online node or
    /// one that never connected has none.
    #[serde(
        rename = "LastSeen",
        default,
        deserialize_with = "crate::when::optional"
    )]
    pub last_seen: Option<u64>,
    /// Where its packets come from if they come directly. Empty if nothing was sent to it
    /// for a while, or if they go through `relay`.
    #[serde(rename = "CurAddr", default)]
    pub direct: String,
    /// The region of the relay that it uses if nothing better works.
    #[serde(rename = "Relay", default)]
    pub relay: String,
}

impl Node {
    /// Whether packets go to it directly now. `None` if nobody knows.
    pub fn is_direct(&self) -> Option<bool> {
        match (self.direct.is_empty(), self.relay.is_empty()) {
            (false, _) => Some(true),
            (true, false) if self.online => Some(false),
            _ => None,
        }
    }
}

/// The client writes empty Go slices as `null`.
fn null_as_empty<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

/// Written with a final dot, or empty if there is none.
fn dns_name<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let name = String::deserialize(deserializer)?;
    let name = name.trim_end_matches('.');
    Ok((!name.is_empty()).then(|| name.to_owned()))
}

#[derive(Deserialize)]
struct Raw {
    #[serde(rename = "Self")]
    this: Option<Node>,
    #[serde(rename = "Peer")]
    peers: Option<HashMap<String, Node>>,
    #[serde(rename = "CurrentTailnet")]
    tailnet: Option<Tailnet>,
    #[serde(rename = "User", default)]
    users: Option<HashMap<String, User>>,
}

#[derive(Deserialize)]
struct User {
    #[serde(rename = "LoginName", default)]
    login: String,
}

#[derive(Deserialize)]
struct Tailnet {
    #[serde(rename = "Name", default)]
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub this: Node,
    pub peers: Vec<Node>,
    /// The network's name, as in `Profile`. Empty if the client gives none.
    pub tailnet: String,
    /// The accounts of the network, by the number in `Node::owner`.
    pub users: HashMap<u64, String>,
}

impl Status {
    pub fn parse(json: &[u8]) -> Result<Self, TailnetError> {
        // Check the state first: other fields can be absent when logged out.
        let value: serde_json::Value = serde_json::from_slice(json).map_err(unreadable)?;
        let state = value["BackendState"].as_str().unwrap_or("unknown");
        if state != "Running" {
            return Err(TailnetError::NotConnected(state.to_owned()));
        }
        let raw: Raw = serde_json::from_value(value).map_err(unreadable)?;
        let this = raw
            .this
            .ok_or_else(|| TailnetError::Unreadable("this machine is missing".into()))?;
        let mut peers: Vec<_> = raw.peers.unwrap_or_default().into_values().collect();
        peers.sort_by(|a, b| (&a.hostname, &a.addresses).cmp(&(&b.hostname, &b.addresses)));
        let tailnet = raw.tailnet.map(|it| it.name).unwrap_or_default();
        let users = raw.users.unwrap_or_default().into_iter();
        let users = users.filter_map(|(id, user)| Some((id.parse().ok()?, user.login)));
        Ok(Self {
            this,
            peers,
            tailnet,
            users: users.filter(|(_, login)| !login.is_empty()).collect(),
        })
    }

    /// Online desktops and servers owned by the same user. Tagged nodes have no
    /// personal owner, so they are never included.
    pub fn candidates(&self) -> impl Iterator<Item = &Node> {
        let personal = self.this.tags.is_empty();
        self.peers.iter().filter(move |peer| {
            personal
                && peer.online
                && peer.owner == self.this.owner
                && peer.tags.is_empty()
                && !peer.addresses.is_empty()
                && matches!(peer.os.as_str(), "linux" | "macOS" | "windows")
        })
    }
}

impl Status {
    /// Online computers of other people.
    pub fn neighbours(&self) -> impl Iterator<Item = &Node> {
        let own: Vec<_> = self.candidates().collect();
        self.peers.iter().filter(move |peer| {
            peer.online
                && !own.contains(peer)
                && (peer.owner != self.this.owner || !peer.tags.is_empty())
                && matches!(peer.os.as_str(), "linux" | "macOS" | "windows")
        })
    }

    /// Whose it is. A tagged one belongs to nobody.
    pub fn account(&self, node: &Node) -> Option<&str> {
        let login = self.users.get(&node.owner).filter(|_| node.tags.is_empty());
        login.map(String::as_str)
    }
}

fn unreadable(error: serde_json::Error) -> TailnetError {
    TailnetError::Unreadable(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, os: &str, owner: u64, online: bool, tags: &str) -> String {
        format!(
            r#"{{"HostName":"{name}","OS":"{os}","UserID":{owner},"Online":{online},
            "TailscaleIPs":["100.64.0.1","fd7a::1"],"Tags":{tags},"Future":1}}"#
        )
    }

    fn status(self_tags: &str) -> Status {
        let peers = [
            node("mine", "linux", 11, true, "null"),
            node("mac", "macOS", 11, true, "[]"),
            node("asleep", "linux", 11, false, "null"),
            node("phone", "iOS", 11, true, "null"),
            node("tagged", "linux", 11, true, r#"["tag:prod"]"#),
            node("stranger", "linux", 12, true, "null"),
        ];
        let peers: Vec<_> = peers
            .iter()
            .enumerate()
            .map(|(i, p)| format!(r#""key{i}":{p}"#))
            .collect();
        let json = format!(
            r#"{{"BackendState":"Running","Self":{},"Peer":{{{}}}}}"#,
            node("this", "linux", 11, true, self_tags),
            peers.join(",")
        );
        Status::parse(json.as_bytes()).unwrap()
    }

    #[test]
    fn only_own_online_computers_are_candidates() {
        let status = status("null");
        let names: Vec<_> = status.candidates().map(|n| n.hostname.as_str()).collect();
        assert_eq!(names, ["mac", "mine"]);
    }

    #[test]
    fn computers_of_others_are_neighbours_with_their_account() {
        let mut status = status("null");
        status.users.insert(12, "ann@example.com".into());
        status.users.insert(11, "bo@example.com".into());
        let found: Vec<_> = status
            .neighbours()
            .map(|node| (node.hostname.as_str(), status.account(node)))
            .collect();
        let expected = [("stranger", Some("ann@example.com")), ("tagged", None)];
        assert_eq!(found, expected);
    }

    #[test]
    fn a_tagged_machine_discovers_nobody() {
        assert_eq!(status(r#"["tag:ci"]"#).candidates().count(), 0);
    }

    #[test]
    fn logged_out_is_not_confused_with_bad_data() {
        let result = Status::parse(br#"{"BackendState":"NeedsLogin","Self":null}"#);
        assert_eq!(
            result.unwrap_err(),
            TailnetError::NotConnected("NeedsLogin".into())
        );
    }

    #[test]
    fn no_peers_and_garbage_are_handled() {
        let this = node("this", "linux", 1, true, "null");
        let json = format!(r#"{{"BackendState":"Running","Self":{this},"Peer":null}}"#);
        assert!(Status::parse(json.as_bytes()).unwrap().peers.is_empty());
        for bad in ["", "[]", "not json", r#"{"BackendState":"Running"}"#] {
            assert!(Status::parse(bad.as_bytes()).is_err(), "{bad:?}");
        }
    }
}
