//! Whether the Human is behind a request that opens a machine: by SSH, or for new
//! agents. `decides` is the only place that says so, for requests from this machine and
//! from others alike. Today the PIN of the room shows it.
//!
//! The machine that is to be opened believes nothing that another one merely says. One
//! that somebody took is still a member until the Human removes it, and it can change
//! the PIN and the password for all others. So each machine keeps for
//! itself, and never takes from others: the password that was proven on it (`password`),
//! and the PIN with which the Human said yes for it (`yes`). `far` checks both without
//! learning them.

mod borrowed;
mod far;
mod guests;
mod password;
mod people;
mod share;
mod unheard;
mod yes;

use std::sync::Mutex;

use murmur_engine::Engine;
use murmur_proto::{Area, Knows, PinMark, ProofProblem, Secret, SshProblem};

pub(crate) use self::{
    borrowed::{Borrowed, run as follow_borrowed},
    far::{Unheard, allow_there, answer, ask, forbid_there},
    guests::start_again,
    password::{keep_password, proven, proven_for},
    people::{is_outdated, people},
    share::share,
    yes::{allow, forbid, is_open, is_paused, pin_changed, require},
};
use crate::{
    ControlError, DaemonError, RoleError, clients::By, guard, house::House, hub::Hub,
    start::require_pin,
};

/// In `Fleet`.
#[derive(Default)]
pub(crate) struct State {
    agreed: Mutex<yes::Agreed>,
}

/// What shows that the Human is there.
pub(crate) enum Shown<'a> {
    /// A client of this machine, which may have shown the PIN before.
    Here(&'a By),
    /// The PIN came with the request of such a client.
    Typed(Secret),
    /// Another machine of this Human.
    Far(Proven),
}

/// What another machine proved for one request. Only `far` makes one that is not empty.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Proven(Option<Knows>);

impl Proven {
    pub(crate) fn is_password(self) -> bool {
        matches!(self, Self(Some(Knows::Password)))
    }
}

impl Shown<'_> {
    pub(crate) fn is_password(&self) -> bool {
        matches!(self, Self::Far(proven) if proven.is_password())
    }
}

/// Fails unless the Human is behind a request that uses an area of this machine.
/// Whether the area is open is another question, see `require`.
pub(crate) async fn decides(hub: &Hub, area: Area, shown: &Shown<'_>) -> Result<(), DaemonError> {
    hub.with(|active| needs_pin(&active.engine, area))?;
    match shown {
        Shown::Here(by) if by.gave_pin => Ok(()),
        Shown::Here(_) => Err(DaemonError::Locked),
        Shown::Typed(pin) => {
            let house = house(hub)?;
            guard::unlock(&house, hub, Some(pin.clone())).await?;
            Ok(())
        }
        Shown::Far(Proven(Some(Knows::Pin))) => Ok(()),
        // It says more than the PIN, and replaces a default one.
        Shown::Far(Proven(Some(Knows::Password))) if area == Area::Control => Ok(()),
        Shown::Far(_) => {
            // Without a yes there is nothing here that a proof could be checked with.
            require(hub, area)?;
            Err(ProofProblem::Missing.into())
        }
    }
}

/// In a room without a PIN, nothing shows that it is the Human and not a program.
fn needs_pin(engine: &Engine, area: Area) -> Result<(), DaemonError> {
    match area {
        Area::Starts => require_pin(engine),
        Area::Ssh if guard::stored_pin(engine)?.1.is_none() => Err(SshProblem::NoPin.into()),
        Area::Ssh => Ok(()),
        Area::Control if guard::stored_pin(engine)?.1.is_none() => Err(ControlError::NoPin.into()),
        Area::Control => Ok(()),
    }
}

/// The PIN that the client typed, to prove it to another machine.
pub(crate) fn carried(hub: &Hub, area: Area, by: &By) -> Result<Secret, DaemonError> {
    hub.with(|active| needs_pin(&active.engine, area))?;
    let pin = by.pin.clone().filter(|_| by.gave_pin);
    pin.ok_or(DaemonError::Locked)
}

/// Makes what a machine needs to check this PIN, which is the one of the room.
async fn mark(hub: &Hub, pin: Secret) -> Result<PinMark, DaemonError> {
    let (changed, hash) = hub.with(|active| guard::stored_pin(&active.engine))?;
    let hash = hash.ok_or(RoleError::StartNeedsPin)?;
    let verifier = guard::blocking(move || murmur_pair::Verifier::of_pin(&pin.0)).await?;
    Ok(PinMark {
        changed,
        hash,
        verifier: verifier.to_bytes().to_vec(),
    })
}

/// The password would show the Human, and only the PIN came.
pub(crate) fn password_missing(hub: &Hub, area: Area) -> Result<DaemonError, DaemonError> {
    Ok(match password::missing(hub, area)? {
        ProofProblem::Password(name) => ControlError::PasswordNeeded(name).into(),
        problem => problem.into(),
    })
}

fn house(hub: &Hub) -> Result<std::sync::Arc<House>, DaemonError> {
    let closing = || murmur_engine::EngineError::Internal.into();
    hub.fleet.house().ok_or_else(closing)
}

pub(crate) fn own_name(hub: &Hub) -> String {
    let name = hub.machine_name(hub.key.id());
    name.map_or_else(String::new, |name| name.to_string())
}
