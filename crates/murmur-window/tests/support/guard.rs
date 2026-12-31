//! What needs the PIN, as with the real daemon.

use murmur_core::Policy;
use murmur_proto::{
    ChangeAsk, ControlAsk, Request, RoomAsk, RouteAsk, Sender, StartAsk, TaskAsk, UpdateAsk,
};

/// What a room without a PIN refuses.
pub fn frees(request: &Request) -> bool {
    matches!(
        request,
        Request::SetPolicy {
            policy: Some(Policy::Auto),
            ..
        } | Request::Change(ChangeAsk::Answer { allow: true, .. })
    )
}

pub fn protected(request: &Request) -> bool {
    // The yes has its own proof, and everybody can wish.
    if let Request::Start(ask) = request {
        return !matches!(ask, StartAsk::Allow { .. } | StartAsk::Wish { .. });
    }
    if let Request::Context(ask) = request {
        return !super::starts::texts::is_open(ask);
    }
    matches!(
        request,
        Request::Send {
            from: Sender::User,
            ..
        } | Request::Decide { allow: true, .. }
            | Request::SetPolicy { .. }
            | Request::RemoveMachine { .. }
            | Request::ChangePassword { .. }
            | Request::SetWeb { .. }
            | Request::PairPhone
            | Request::RevokePhone { .. }
            | Request::SetPin { .. }
            | Request::Messages(_)
            | Request::Subagents(_)
            | Request::Work(_)
            | Request::Block(_)
            | Request::Machine(_)
            | Request::Change(ChangeAsk::Answer { allow: true, .. })
            | Request::CreateRoom { .. }
            | Request::Leave
            | Request::Room(RoomAsk::Change { .. } | RoomAsk::UseTemplate { .. })
            | Request::Update { .. }
            | Request::Plane(_)
            | Request::Control(ControlAsk::Permit { allowed: true, .. } | ControlAsk::Do { .. },)
            | Request::Route(RouteAsk::Set { .. })
            | Request::Task(TaskAsk::Act { .. })
            | Request::Updates(UpdateAsk::Answer { .. } | UpdateAsk::Look { .. })
    ) || super::cards::protected(request)
}
