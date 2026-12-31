//! The optional PIN that keeps other programs from acting as the Human. It is
//! the same for the whole room, so no machine is a way around it.
//!
//! Its limit: hooks and agents cannot know the PIN, so what they need stays
//! open. That is sending as an agent of this machine, and `Turn`, which can
//! claim that a Human started the turn and so resets the agent's hop limit. An
//! agent that runs commands can therefore pose as another local agent, but not
//! as the Human.

use std::sync::Arc;

use murmur_engine::{Engine, EngineError};
use murmur_pair::{Attempts, MIN_PASSWORD_CHARS, PairError, Verifier, check_pin, hash_pin};
use murmur_proto::{Needs, ProofProblem, Request, Secret, decode, encode};

use crate::{
    DaemonError, defaults,
    house::House,
    hub::{Hub, now},
    human, join,
    shared::{self, PASSWORD, PIN, Stamped},
};

/// Limiters are stored, so that restarting the daemon does not reset them.
const PIN_ATTEMPTS: &str = "pin_attempts";
const RESET_ATTEMPTS: &str = "reset_attempts";
/// When the password was changed here by somebody who did not show the old one.
const UNPROVEN: &str = "password_unproven";

/// When the PIN last changed, and its hash if there is one.
pub(crate) type StoredPin = Stamped<Option<Vec<u8>>>;

pub(crate) fn stored_pin(engine: &Engine) -> Result<StoredPin, DaemonError> {
    Ok(shared::load(engine, PIN)?.unwrap_or_default())
}

/// What a connection has shown so far.
#[derive(Default)]
pub(crate) enum Unlocked {
    #[default]
    No,
    /// It gave this PIN, or there was none. Ends when the PIN changes.
    With(StoredPin),
    /// It gave the password that was proven here, in place of the PIN. Somebody who took
    /// a machine can change the PIN, and must not keep the Human from what ends that.
    Password(Vec<u8>),
    /// It is the web page. Pairing a phone needed the PIN.
    Page,
}

/// Whether only the Human may ask for this, by the table in `murmur_proto`.
fn is_protected(request: &Request) -> bool {
    match request.rule().needs {
        Needs::Nothing | Needs::Proof => false,
        Needs::Human => !can_wait(request),
        Needs::Pin => true,
    }
}

/// Those that say who asks, or can only come from a hook. If they need a yes,
/// `changes` leaves a request to the Human. All others are what the Human does
/// themselves, so their clients ask for the PIN, and whoever has none uses
/// `ChangeAsk::Ask`.
fn can_wait(request: &Request) -> bool {
    matches!(request, Request::EnableAgent { switch: true, .. })
}

/// Whether a client showed that the Human sits there. See `By::is_proven`.
pub(crate) fn is_proven(hub: &Hub, unlocked: &Unlocked) -> bool {
    matches!(unlocked, Unlocked::Page) || gave_pin(hub, unlocked)
}

/// See `By::gave_pin`.
pub(crate) fn gave_pin(hub: &Hub, unlocked: &Unlocked) -> bool {
    let Unlocked::With(shown) = unlocked else {
        return false;
    };
    let current = hub.with(|active| stored_pin(&active.engine));
    shown.1.is_some() && current.is_ok_and(|current| current == *shown)
}

pub(crate) fn check(hub: &Hub, unlocked: &Unlocked, request: &Request) -> Result<(), DaemonError> {
    if !is_protected(request) || !hub.is_in_room() || matches!(unlocked, Unlocked::Page) {
        return Ok(());
    }
    let current = hub.with(|active| stored_pin(&active.engine))?;
    match unlocked {
        _ if current.1.is_none() => Ok(()),
        Unlocked::With(pin) if *pin == current => Ok(()),
        Unlocked::Password(shown) if is_way_out(request) => {
            match hub.with(|active| human::proven(&active.engine))? {
                Some(proven) if proven == *shown => Ok(()),
                _ => Err(DaemonError::Locked),
            }
        }
        _ => Err(DaemonError::Locked),
    }
}

/// What the Human needs to get rid of a machine that somebody took.
fn is_way_out(request: &Request) -> bool {
    matches!(
        request,
        Request::RemoveMachine { .. } | Request::ChangePassword { .. } | Request::Leave
    )
}

/// Allows protected actions for the right PIN, and for the web page. `home` is
/// the room that keeps the page. Pairing a phone needed the PIN of that one
/// only, so in the others the page has shown nothing yet.
pub(crate) async fn unlock_client(
    house: &House,
    hub: &Hub,
    home: &Hub,
    pin: Secret,
) -> Result<Unlocked, DaemonError> {
    if home.web.issued(&pin) {
        return Ok(match std::ptr::eq(hub, home) {
            true => Unlocked::Page,
            false => Unlocked::No,
        });
    }
    match unlock(house, hub, Some(pin.clone())).await {
        Err(wrong @ DaemonError::Pair(PairError::WrongPin)) => {
            let proven = hub.with(|active| human::proven(&active.engine))?;
            // One that is too short was meant as a PIN.
            match proven.filter(|_| pin.0.chars().count() >= MIN_PASSWORD_CHARS) {
                Some(proven) if check_proven(hub, pin).await.is_ok() => {
                    Ok(Unlocked::Password(proven))
                }
                _ => Err(wrong),
            }
        }
        shown => shown.map(Unlocked::With),
    }
}

/// Returns the current PIN if `pin` is right, or if there is no PIN.
pub(crate) async fn unlock(
    house: &House,
    hub: &Hub,
    pin: Option<Secret>,
) -> Result<StoredPin, DaemonError> {
    let current = hub.with(|active| stored_pin(&active.engine))?;
    let Some(hash) = current.1.clone() else {
        return Ok(current);
    };
    let pin = pin.ok_or(DaemonError::Locked)?;
    // Any program can create rooms with the default PIN, and must not get new attempts
    // at it with each.
    if defaults::check_if_default(house, &hash, &pin).await? {
        return Ok(current);
    }
    attempt(hub, PIN_ATTEMPTS)?;
    blocking(move || check_pin(&pin.0, &hash)).await?;
    keep(hub, PIN_ATTEMPTS, &Attempts::default())?;
    Ok(current)
}

/// Counts an attempt before it is checked, so that a crash cannot hide it.
pub(crate) fn attempt(hub: &Hub, name: &str) -> Result<(), DaemonError> {
    hub.with(|active| {
        let stored = active.engine.setting(name)?;
        let state = stored.map(|bytes| decode(&bytes)).transpose();
        let state = state.map_err(|_| PairError::Internal)?.unwrap_or_default();
        let mut attempts = Attempts::restore(state);
        attempts.begin(now() / 1000)?;
        save(&active.engine, name, &attempts)
    })
}

fn save(engine: &Engine, name: &str, attempts: &Attempts) -> Result<(), DaemonError> {
    let state = encode(&attempts.state()).map_err(|_| PairError::Internal)?;
    Ok(engine.set_setting(name, &state)?)
}

pub(crate) fn keep(hub: &Hub, name: &str, attempts: &Attempts) -> Result<(), DaemonError> {
    hub.with(|active| save(&active.engine, name, attempts))
}

/// Stretching a secret takes a noticeable fraction of a second.
pub(crate) async fn blocking<T: Send + 'static>(
    action: impl FnOnce() -> Result<T, PairError> + Send + 'static,
) -> Result<T, DaemonError> {
    let result = tokio::task::spawn_blocking(action).await;
    Ok(result.map_err(|_| PairError::Internal)??)
}

/// By somebody who showed the PIN of `before`, or the password.
async fn store_new(hub: &Hub, new: Option<Secret>, before: &StoredPin) -> Result<(), DaemonError> {
    let Some(new) = new else {
        return shared::change_here(hub, PIN, None::<Vec<u8>>);
    };
    let pin = new.clone();
    let hash = blocking(move || hash_pin(&pin.0)).await?;
    shared::change_here(hub, PIN, Some(hash))?;
    human::pin_changed(hub, before, new).await
}

/// Changes the PIN or the password.
pub(crate) async fn change(
    house: &House,
    hub: &Arc<Hub>,
    request: Request,
) -> Result<(), DaemonError> {
    match request {
        Request::ChangePassword { password, current } => {
            change_password(hub, current, password).await
        }
        Request::SetPin {
            current,
            new,
            password,
        } => set_pin(house, hub, current, new, password).await,
        Request::ResetPin { password, new } => reset_pin(hub, password, new).await,
        // `requests` names those that come here.
        _ => Err(EngineError::Internal.into()),
    }
}

async fn set_pin(
    house: &House,
    hub: &Hub,
    current: Option<Secret>,
    new: Option<Secret>,
    password: Option<Secret>,
) -> Result<(), DaemonError> {
    let before = unlock(house, hub, current).await?;
    if before.1.is_none() && new.is_some() {
        prove_human(hub, password).await?;
    }
    store_new(hub, new, &before).await
}

/// Before the first PIN. Any program can ask for one, and could then do all that
/// needs a PIN, on every machine of the room.
async fn prove_human(hub: &Hub, password: Option<Secret>) -> Result<(), DaemonError> {
    let (is_owner, is_alone) = hub.with(|active| {
        let engine = &active.engine;
        let machines = engine.machines().into_iter();
        let own = machines.filter(|(id, _)| engine.is_same_human(*id));
        // One that was brought here knows the password before the room tells it.
        let is_told = shared::load::<Vec<u8>>(engine, PASSWORD)?.is_some();
        let is_owner = is_told || human::proven(engine)?.is_some();
        Ok::<_, DaemonError>((is_owner, own.count() <= 1))
    })?;
    // An invited Human knows no password of the room. With one machine there is
    // no other one that the PIN would open.
    if !is_owner {
        return is_alone.then_some(()).ok_or(DaemonError::NothingToProve);
    }
    prove(hub, password.ok_or(DaemonError::PasswordNeeded)?, true).await
}

/// Shows with the password that the Human asks. `shared_too`: see `compare`.
async fn prove(hub: &Hub, password: Secret, shared_too: bool) -> Result<(), DaemonError> {
    let is_known = hub.with(|active| human::proven(&active.engine))?.is_some();
    let is_unproven = is_unproven(hub)?;
    if !is_known && is_unproven {
        return Err(DaemonError::PasswordReplaced);
    }
    compare(hub, password, shared_too && !is_unproven).await
}

/// Whether the password of now is one that anybody could have chosen here.
fn is_unproven(hub: &Hub) -> Result<bool, DaemonError> {
    hub.with(|active| {
        let changed = shared::load::<Vec<u8>>(&active.engine, PASSWORD)?;
        let unproven = shared::load::<u64>(&active.engine, UNPROVEN)?;
        Ok::<_, DaemonError>(
            unproven.is_some_and(|(_, at)| changed.is_some_and(|(changed, _)| changed == at)),
        )
    })
}

/// Changes the password. Without a PIN, somebody who forgot the old one can do it
/// too, and so can a program. Its new one is then good for joining, and not for the
/// first PIN.
async fn change_password(
    hub: &Arc<Hub>,
    current: Option<Secret>,
    new: Secret,
) -> Result<(), DaemonError> {
    // `check` asked for the PIN, if there is one. It can be one of somebody who took a
    // machine, so it does not replace a password that was proven here.
    let (has_pin, is_known) = hub.with(|active| {
        let engine = &active.engine;
        let is_known = human::proven(engine)?.is_some();
        Ok::<_, DaemonError>((stored_pin(engine)?.1.is_some(), is_known))
    })?;
    let is_proven = match &current {
        Some(current) => {
            check_proven(hub, current.clone()).await?;
            has_pin || is_known || !is_unproven(hub)?
        }
        None if is_known && has_pin => return join::change_password(hub, new).await.map(|_| ()),
        None => has_pin,
    };
    let verifier = join::change_password(hub, new).await?;
    if is_proven {
        hub.with(|active| human::keep_password(&active.engine, Some(&verifier)))?;
        if let Some(current) = current {
            human::tell_password(hub, current, verifier);
        }
        return Ok(());
    }
    hub.with(|active| {
        let changed = shared::load::<Vec<u8>>(&active.engine, PASSWORD)?;
        let changed = changed.map_or(0, |(changed, _)| changed);
        shared::save_here(&active.engine, UNPROVEN, &changed)
    })
}

/// For a forgotten PIN. The room password is a stronger secret, which only
/// the Human knows.
async fn reset_pin(hub: &Hub, password: Secret, new: Option<Secret>) -> Result<(), DaemonError> {
    prove(hub, password, false).await?;
    keep(hub, PIN_ATTEMPTS, &Attempts::default())?;
    let before = hub.with(|active| stored_pin(&active.engine))?;
    store_new(hub, new, &before).await
}

/// Whether this is the room password.
pub(crate) async fn check_password(hub: &Hub, password: Secret) -> Result<(), DaemonError> {
    compare(hub, password, true).await
}

/// Whether this is the password that was proven here, or the shared one if none was. Any
/// machine of the Human can replace the shared one, also one that somebody took.
async fn check_proven(hub: &Hub, password: Secret) -> Result<(), DaemonError> {
    compare(hub, password, false).await
}

/// Attempts are limited. `shared_too`: the shared password counts also if another one was
/// proven here, for a Human who forgot that one.
async fn compare(hub: &Hub, password: Secret, shared_too: bool) -> Result<(), DaemonError> {
    let (proven, shared) = hub.with(|active| {
        let engine = &active.engine;
        let shared = shared::load::<Vec<u8>>(engine, PASSWORD)?;
        Ok::<_, DaemonError>((human::proven(engine)?, shared.map(|(_, shared)| shared)))
    })?;
    let shared = shared.or(proven.clone()).ok_or(DaemonError::NoRoom)?;
    let first = proven.clone().unwrap_or_else(|| shared.clone());
    let other = (first != shared).then(|| shared.clone());
    let is_replaced = other.is_some();
    let second = other.filter(|_| shared_too);
    attempt(hub, RESET_ATTEMPTS)?;
    let checked = blocking(move || {
        let is = |verifier: &[u8]| Verifier::from_bytes(verifier)?.check(&password.0);
        match (is(&first), second) {
            (Err(PairError::Rejected), Some(second)) => is(&second),
            (checked, _) => checked,
        }
    });
    checked.await.map_err(|error| match error {
        DaemonError::Pair(PairError::Rejected) if is_replaced => {
            ProofProblem::WrongPassword(human::own_name(hub)).into()
        }
        error => error,
    })?;
    keep(hub, RESET_ATTEMPTS, &Attempts::default())?;
    // Now it is proven here too, unless anybody could have chosen it.
    if proven.is_none() && !is_unproven(hub)? {
        hub.with(|active| human::keep_password(&active.engine, Some(&shared)))?;
    }
    Ok(())
}
