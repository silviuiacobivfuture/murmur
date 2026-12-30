//! The password and the PIN that new rooms on this machine can take, if the Human
//! wants the same ones again. Like those of a room, they are only kept in a form that
//! can check them. They belong to the machine and stay when it leaves a room.

use murmur_pair::{Attempts, PairError, Verifier, check_pin, hash_pin};
use murmur_proto::{DefaultsAsk, FirstPin, Reply, Secret};
use serde::{Deserialize, Serialize};

use crate::{
    DaemonError,
    clients::By,
    guard::{self, blocking},
    house::House,
    hub::{Hub, now},
    profile::{DEFAULTS, Profile},
};

/// One of the two, and how often a wrong one was given for it.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    value: Option<Vec<u8>>,
    attempts: (u32, u64),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Defaults {
    password: Kept,
    pin: Kept,
}

impl Defaults {
    fn of(&mut self, kind: Kind) -> &mut Kept {
        match kind {
            Kind::Password => &mut self.password,
            Kind::Pin => &mut self.pin,
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Password,
    Pin,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Pin => "PIN",
        }
    }

    /// The form in which a room keeps it too.
    fn store(self, secret: &Secret) -> Result<Vec<u8>, PairError> {
        match self {
            Self::Password => Ok(Verifier::create(&secret.0)?.to_bytes().to_vec()),
            Self::Pin => hash_pin(&secret.0),
        }
    }

    fn check(self, secret: &Secret, kept: &[u8]) -> Result<(), PairError> {
        match self {
            Self::Password => Verifier::from_bytes(kept)?.check(&secret.0),
            Self::Pin => check_pin(&secret.0, kept),
        }
    }
}

fn load(profile: &Profile) -> Result<Defaults, DaemonError> {
    Ok(profile.load(DEFAULTS)?.unwrap_or_default())
}

pub(crate) async fn handle(
    house: &House,
    hub: &Hub,
    ask: DefaultsAsk,
    by: &By,
) -> Result<Reply, DaemonError> {
    let (kind, new, current) = match ask {
        DefaultsAsk::Show => {
            let kept = load(&house.profile()?)?;
            return Ok(Reply::Defaults {
                password: kept.password.value.is_some(),
                pin: kept.pin.value.is_some(),
            });
        }
        DefaultsAsk::Password { new, current } => (Kind::Password, new, current),
        DefaultsAsk::Pin { new, current } => (Kind::Pin, new, current),
    };
    let _alone = house.defaults.lock().await;
    let profile = house.profile()?;
    let mut all = load(&profile)?;
    match all.of(kind).value.clone() {
        Some(kept) => {
            let current = current.ok_or(DaemonError::DefaultNeeded(kind.name()))?;
            // Counted before it is checked, so that a crash cannot hide it.
            let mut attempts = Attempts::restore(all.of(kind).attempts);
            attempts.begin(now() / 1000)?;
            all.of(kind).attempts = attempts.state();
            profile.save(DEFAULTS, &all)?;
            blocking(move || kind.check(&current, &kept)).await?;
        }
        // Whoever sets the first one knows what protects the next room.
        None if !by.is_proven && has_pin(hub)? => return Err(DaemonError::Locked),
        None => {}
    }
    let value = match new {
        Some(new) => Some(blocking(move || kind.store(&new)).await?),
        None => None,
    };
    *all.of(kind) = Kept {
        value,
        attempts: Default::default(),
    };
    profile.save(DEFAULTS, &all)?;
    Ok(Reply::Done)
}

fn has_pin(hub: &Hub) -> Result<bool, DaemonError> {
    if !hub.is_in_room() {
        return Ok(false);
    }
    hub.with(|active| Ok::<_, DaemonError>(guard::stored_pin(&active.engine)?.1.is_some()))
}

/// What a new room is protected with, as rooms keep it.
pub(crate) struct Protection {
    pub(crate) password: Vec<u8>,
    pub(crate) pin: Option<Vec<u8>>,
}

pub(crate) async fn protection(
    house: &House,
    password: Option<Secret>,
    pin: FirstPin,
) -> Result<Protection, DaemonError> {
    let _alone = house.defaults.lock().await;
    let kept = load(&house.profile()?)?;
    let password = match password {
        Some(new) => blocking(move || Kind::Password.store(&new)).await?,
        None => kept
            .password
            .value
            .ok_or(DaemonError::NoDefault(Kind::Password.name()))?,
    };
    let pin = match pin {
        FirstPin::None => None,
        FirstPin::Default => Some(
            kept.pin
                .value
                .ok_or(DaemonError::NoDefault(Kind::Pin.name()))?,
        ),
        FirstPin::New(new) => Some(blocking(move || Kind::Pin.store(&new)).await?),
    };
    Ok(Protection { password, pin })
}
