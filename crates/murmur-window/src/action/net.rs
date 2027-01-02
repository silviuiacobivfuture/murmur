//! What a change of a net did, and a path for display.

use murmur_proto::NetChange;

use crate::text;

pub(super) fn net(change: &NetChange) -> String {
    match change {
        NetChange::Add { name } | NetChange::AddFound { name, .. } => {
            format!("{name} is a trusted net now")
        }
        NetChange::Rename { net, name } => format!("Renamed the net {net} to {name}"),
        NetChange::Remove { net } => format!("{net} is no longer trusted"),
        NetChange::Allow {
            net,
            machine,
            allowed: true,
        } => format!("{machine} may work on {net} now"),
        NetChange::Allow { net, machine, .. } => format!("Took {machine} off {net}"),
        NetChange::Move { net } => {
            format!("The room belongs to {net} now. Switch each machine to it")
        }
        // The sheet of a move says it better, see `net_list.rs`.
        NetChange::MoveRoom { net, .. } => format!("The room moves to {net}"),
        NetChange::MoveBack => "The room goes back".into(),
        NetChange::Use { net } => format!("This machine is on {net} now"),
    }
}

pub fn show_path(path: &std::path::Path) -> String {
    text::one_line(&path.display().to_string(), 200)
}
