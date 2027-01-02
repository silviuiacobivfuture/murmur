//! How a message that was sent stands.

use murmur_proto::{Delivery, Hold, Sent, Status};

use crate::ids;

pub(super) fn sent(message: &Sent, status: &Status) -> String {
    if message.state == Delivery::Queued
        && let Some(until) = status.waits_for_version(&message.to.machine)
    {
        return format!(
            "{} to {}: kept; it waits {until}, because machines with different versions of \
             murmur do not work together. It is delivered by itself then: do not send it again, \
             and do not wait for an answer now. Only the Human can update.\n",
            ids::short(message.id),
            message.to
        );
    }
    let hold = status.hold(&message.to, message.state);
    let state = match message.state {
        _ if hold == Some(Hold::Claude) => {
            "received; that Claude is closed, and gets it when it is opened again"
        }
        _ if hold == Some(Hold::Machine) => {
            "received; its machine is away, and the agent gets it when that is back"
        }
        Delivery::Queued => {
            "sent; its machine has not confirmed it yet, and gets it as soon as it is reachable"
        }
        Delivery::Received => "received; the agent sees it on its next turn",
        Delivery::Ready => "received; it is being delivered",
        Delivery::AwaitingApproval => "awaiting approval by the Human",
        Delivery::Delivered => "delivered",
        Delivery::Rejected => "rejected; do not send it again",
        Delivery::Expired => "expired before it could be delivered",
    };
    format!("{} to {}: {state}\n", ids::short(message.id), message.to)
}
