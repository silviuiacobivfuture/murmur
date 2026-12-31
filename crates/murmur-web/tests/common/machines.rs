//! What a machine says about its gauges.

use murmur_proto::{MachineReply, Reply, WarningLimits};

pub fn no_warnings() -> Reply {
    Reply::Machine(MachineReply::Warnings {
        limits: WarningLimits::default(),
        now: Vec::new(),
    })
}

/// What a machine with the present version says about itself.
pub fn present() -> murmur_proto::Facts {
    murmur_proto::Facts {
        version: env!("CARGO_PKG_VERSION").into(),
        ..Default::default()
    }
}
