//! What a machine says about its gauges.

use murmur_proto::{MachineReply, Reply, WarningLimits};

pub fn no_warnings() -> Reply {
    Reply::Machine(MachineReply::Warnings {
        limits: WarningLimits::default(),
        now: Vec::new(),
    })
}
