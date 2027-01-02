//! The one list of nets of the Human. It is the list of their group, and each of their
//! rooms has a copy, since guests and the door of a room need it.
//!
//! `step` keeps the two the same, `told` says on which nets each machine is, `list` is
//! what screens show, `plan` says what a move would do, `moving` moves a room, and `there`
//! does so on the other machines. `kept` is how far that is.

mod change;
mod kept;
mod list;
mod moving;
mod plan;
mod step;
mod there;
mod told;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use murmur_engine::Engine;
use murmur_proto::{LoginReply, SignedIn};
use serde::{Serialize, de::DeserializeOwned};
use tokio::{
    sync::{Mutex as AsyncMutex, Notify},
    time::{sleep, timeout},
};

pub(super) use self::told::{known, note};
pub(crate) use self::{
    change::{change, is_ours},
    moving::follow,
    step::in_step,
    there::answer,
};
use crate::{DaemonError, OwnError, house::House, hub::lock, own::told as facts};

/// Each look asks Tailscale, which starts a program.
const EVERY: Duration = Duration::from_secs(60);
const WHILE_MOVING: Duration = Duration::from_secs(2);
/// What a screen gets may be this old.
const FRESH: Duration = Duration::from_secs(3);

/// In `Own`.
#[derive(Default)]
pub(crate) struct State {
    /// What Tailscale said here. `None` until it was asked.
    seen: Mutex<Option<told::Seen>>,
    looked: Mutex<Option<Instant>>,
    /// Held while a move begins.
    moving: AsyncMutex<()>,
    /// A move began. The machines that arrive wait for this one.
    began: Notify,
}

/// Settings with parts that can be left out need names, which the usual form has not.
fn load<T: DeserializeOwned + Default>(engine: &Engine, name: &str) -> Result<T, DaemonError> {
    let text: String = super::load(engine, name)?;
    // What an other version wrote is asked for again.
    Ok(serde_json::from_str(&text).unwrap_or_default())
}

fn save<T: Serialize>(engine: &Engine, name: &str, value: &T) -> Result<(), DaemonError> {
    let text = serde_json::to_string(value).map_err(|_| murmur_engine::EngineError::Internal)?;
    super::save(engine, name, &text)
}

/// Asks Tailscale, and tells the others what is new.
async fn look(house: &House) -> Result<(), DaemonError> {
    told::ask(house).await?;
    *lock(&house.own.nets.looked) = Some(Instant::now());
    note(house)?;
    facts::refresh(house)
}

async fn look_if_old(house: &House) -> Result<(), DaemonError> {
    let looked = *lock(&house.own.nets.looked);
    match looked.is_some_and(|at| at.elapsed() < FRESH) {
        true => Ok(()),
        false => look(house).await,
    }
}

/// Looks at the nets of this machine, and goes on with a move, for as long as murmur runs.
pub(super) async fn run(house: Arc<House>) {
    loop {
        // Without a password there is no list yet.
        let every = match look(&house).await {
            Ok(()) => EVERY,
            Err(_) => WHILE_MOVING,
        };
        let started = Instant::now();
        while moving::go_on(&house).await.unwrap_or(false) {
            sleep(WHILE_MOVING).await;
        }
        let rest = every.saturating_sub(started.elapsed()).max(WHILE_MOVING);
        let _ = timeout(rest, house.own.nets.began.notified()).await;
    }
}

pub(super) async fn show(house: &House) -> Result<LoginReply, DaemonError> {
    loop {
        let used = house.own.group().ok_or(OwnError::NoPassword)?;
        let list = look_if_old(house).await.and_then(|()| list::list(house));
        let now = house.own.group();
        match list {
            // Two groups became one meanwhile.
            Err(DaemonError::NoRoom) if now.is_some_and(|now| !Arc::ptr_eq(&now, &used)) => {}
            list => return Ok(LoginReply::Nets(list?)),
        }
    }
}

pub(super) async fn preview(
    house: &House,
    (room, net): (&str, &murmur_core::Label),
    stay: &[murmur_core::Label],
) -> Result<LoginReply, DaemonError> {
    // The Human decides with it, so it is no old answer.
    look(house).await?;
    Ok(LoginReply::NetPreview(
        plan::plan(house, room, net, stay)?.preview,
    ))
}

pub(super) async fn ignore(house: &House, net: SignedIn) -> Result<LoginReply, DaemonError> {
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    group.with(|active| told::ignore(&active.engine, net))?;
    note(house)?;
    facts::refresh(house)?;
    show(house).await
}
