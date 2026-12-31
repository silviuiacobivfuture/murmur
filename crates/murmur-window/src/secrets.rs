//! Which requests hold a secret.

use murmur_proto::{ControlAsk, DefaultsAsk, PlaneAsk, Request};

/// It is never kept to be sent again, and whoever typed it types it once more.
pub(crate) fn has_secret(request: &Request) -> bool {
    matches!(
        request,
        Request::Unlock { .. }
            | Request::Login(_)
            | Request::SetPin { .. }
            | Request::ResetPin { .. }
            | Request::ChangeNets { .. }
            | Request::Invite { .. }
            | Request::AcceptInvitation { .. }
            | Request::CreateRoom {
                password: Some(_),
                ..
            }
            | Request::Join { .. }
            | Request::ChangePassword { .. }
            | Request::Defaults(DefaultsAsk::Password { .. } | DefaultsAsk::Pin { .. })
            | Request::Control(ControlAsk::Permit {
                password: Some(_),
                ..
            })
            | Request::Control(ControlAsk::Do {
                password: Some(_),
                ..
            })
            | Request::Plane(PlaneAsk::Check { .. } | PlaneAsk::Connect { .. })
    )
}
