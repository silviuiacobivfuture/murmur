//! The page is no place where the Human logs in: they signed in there once. A lost phone must
//! not send machines and people away, so this needs the password each time there as well.

use murmur_proto::{LoginAsk, LoginReply, Needs, Request};

use super::{LoginError, Seat, info, password};
use crate::{DaemonError, house::House, hub::Hub};

/// Whether the password was typed for this request. Fails if it is missing.
pub(crate) fn check(
    house: &House,
    hub: &Hub,
    seat: &mut Seat,
    request: &Request,
) -> Result<bool, DaemonError> {
    if request.rule().needs != Needs::Password || !hub.is_in_room() {
        return Ok(false);
    }
    if house.own.group().is_none() {
        return Err(LoginError::NoPassword.into());
    }
    match std::mem::take(&mut seat.typed) {
        true => Ok(true),
        false => Err(LoginError::Password.into()),
    }
}

/// A password counts for the next request on this connection, and logs nobody in.
pub(crate) async fn ask(
    house: &House,
    seat: &mut Seat,
    ask: LoginAsk,
) -> Result<LoginReply, DaemonError> {
    match ask {
        LoginAsk::In { password, .. } => {
            password::typed_for_login(house, password).await?;
            seat.typed = true;
        }
        LoginAsk::Show => {}
        _ => return Err(LoginError::Needed.into()),
    }
    Ok(LoginReply::State(info(house, seat)))
}
