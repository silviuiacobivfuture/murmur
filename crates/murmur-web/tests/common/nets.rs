//! Two trusted nets, and what a machine keeps.

use murmur_proto::{Limits, Storage};

pub const PASSWORD: &str = "correct horse battery";

/// The room is on `home`, where this machine is not.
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
        room: Some("home".parse().unwrap()),
        active: Some(trusted[1].id.clone()),
        found: Vec::new(),
        trusted,
    }
}

pub fn storage() -> Storage {
    Storage {
        kept: 1_204,
        bytes: 3_400_000,
        disk_free: 212_000_000_000,
        disk_total: 512_000_000_000,
        limits: Limits {
            messages: Some(1_000),
            clips: Some(500),
            bytes: Some(1_000_000_000),
        },
        received: 2_300_000_000,
        files: murmur_proto::FileLimits::default(),
    }
}
