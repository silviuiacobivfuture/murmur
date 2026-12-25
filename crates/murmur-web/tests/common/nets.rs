//! Two trusted nets.

pub const PASSWORD: &str = "correct horse battery";

/// The session is on `home`, where this machine is not.
pub fn nets() -> murmur_proto::Nets {
    let net = |name: &str, machines: &[&str]| murmur_proto::NetInfo {
        name: name.parse().unwrap(),
        id: murmur_proto::NetId {
            server: format!("https://{name}.example"),
            tailnet: format!("{name}.net"),
        },
        machines: machines.iter().map(|name| name.parse().unwrap()).collect(),
    };
    let trusted = vec![net("home", &["desk"]), net("work", &["desk"])];
    murmur_proto::Nets {
        session: Some("home".parse().unwrap()),
        active: Some(trusted[1].id.clone()),
        found: Vec::new(),
        trusted,
    }
}
