//! Which requests hold a secret.

use murmur_proto::{BackupAsk, ControlAsk, DefaultsAsk, DriveAsk, LoginAsk, PlaneAsk, Request};

/// It is never kept to be sent again, and whoever typed it types it once more.
pub(crate) fn has_secret(request: &Request) -> bool {
    // What another machine is to do can hold one as well.
    if let Request::Control(ControlAsk::Do {
        change, password, ..
    }) = request
    {
        return password.is_some() || has_secret(change);
    }
    if let Request::Drive(DriveAsk::Change {
        change, password, ..
    }) = request
    {
        return password.is_some() || change.needs_password();
    }
    if let Request::Backup(ask) = request {
        return !matches!(ask, BackupAsk::Show | BackupAsk::LookLost { .. });
    }
    if let Request::Login(
        LoginAsk::Nets | LoginAsk::NetPreview { .. } | LoginAsk::IgnoreNet { .. },
    ) = request
    {
        return false;
    }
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
            | Request::Drive(DriveAsk::ReadServer { .. })
            | Request::Plane(PlaneAsk::Check { .. } | PlaneAsk::Connect { .. })
    )
}
