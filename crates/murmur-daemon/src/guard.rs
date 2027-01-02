//! The optional PIN that keeps other programs from acting as the Human. It is
//! the same for the whole room, so no machine is a way around it.
//!
//! Its limit: hooks and agents cannot know the PIN, so what they need stays
//! open. That is sending as an agent of this machine, and `Turn`, which can
//! claim that a Human started the turn and so resets the agent's hop limit. An
//! agent that runs commands can therefore pose as another local agent, but not
//! as the Human.

use murmur_engine::{Engine, EngineError};
use murmur_pair::{Attempts, MIN_PASSWORD_CHARS, PairError, check_pin, hash_pin};
use murmur_proto::{Needs, ProofProblem, Request, Secret, decode, encode};

use crate::{
    DaemonError, defaults,
    house::House,
    hub::{Hub, now},
    human,
    login::Compared,
    own::{
        self,
        password::{Typed, learn, open},
    },
    shared::{self, PASSWORD, PIN, Stamped},
    web,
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
    /// It is the web page, where the Human signed in.
    Page,
}

/// What a client typed to unlock.
pub(crate) enum Shown {
    /// The pass of the page, and whether this is its room.
    Page {
        is_here: bool,
    },
    /// The PIN of the room, or anything if it has none.
    Pin(StoredPin),
    Password(Typed),
}

/// Whether only the Human may ask for this, by the table in `murmur_proto`.
fn is_protected(request: &Request) -> bool {
    match request.rule().needs {
        Needs::Nothing | Needs::Proof => false,
        Needs::Human => !can_wait(request),
        Needs::Login | Needs::Password => true,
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
        _ => Err(DaemonError::Locked),
    }
}

/// Allows protected actions for the right PIN, and for the web page. `page` is where that
/// is kept. It opens the room whose PIN protects it. In the others the page has shown
/// nothing yet.
pub(crate) async fn unlock_client(
    house: &House,
    hub: &Hub,
    page: &Hub,
    pin: Secret,
) -> Result<Shown, DaemonError> {
    if page.web.issued(&pin) {
        return Ok(Shown::Page {
            is_here: std::ptr::eq(hub, std::sync::Arc::as_ptr(&web::room(house).hub)),
        });
    }
    match unlock(house, hub, Some(pin.clone())).await {
        Err(wrong @ DaemonError::Pair(PairError::WrongPin)) => {
            // Somebody who took a machine can change the PIN, and must not keep the Human
            // from what ends that. One that is too short was meant as a PIN.
            let is_long = pin.0.chars().count() >= MIN_PASSWORD_CHARS;
            if !is_long {
                return Err(wrong);
            }
            let typed = compare(hub, pin).await;
            typed.map(Shown::Password).map_err(|_| wrong)
        }
        // Without a PIN, only the password can be meant.
        Ok((_, None))
            if own::keeper(hub).is_some() && pin.0.chars().count() >= MIN_PASSWORD_CHARS =>
        {
            compare(hub, pin).await.map(Shown::Password)
        }
        shown => shown.map(Shown::Pin),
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

/// Changes the PIN.
pub(crate) async fn change(
    house: &House,
    hub: &Hub,
    request: Request,
    compared: &Compared,
) -> Result<(), DaemonError> {
    match request {
        Request::SetPin {
            current,
            new,
            password,
        } => set_pin(house, hub, (current, new), password, compared).await,
        Request::ResetPin { password, new } => reset_pin(hub, password, new, compared).await,
        // `requests` names those that come here.
        _ => Err(EngineError::Internal.into()),
    }
}

async fn set_pin(
    house: &House,
    hub: &Hub,
    (current, new): (Option<Secret>, Option<Secret>),
    password: Option<Secret>,
    compared: &Compared,
) -> Result<(), DaemonError> {
    let before = unlock(house, hub, current).await?;
    // A password that is not needed is not compared, so it shows nothing.
    if before.1.is_none() && new.is_some() {
        prove_human(hub, password, compared).await?;
    }
    store_new(hub, new, &before).await
}

/// Before the first PIN. Any program can ask for one, and could then do all that
/// needs a PIN, on every machine of the room.
async fn prove_human(
    hub: &Hub,
    password: Option<Secret>,
    compared: &Compared,
) -> Result<(), DaemonError> {
    let (is_told, is_alone) = hub.with(|active| {
        let engine = &active.engine;
        let machines = engine.machines().into_iter();
        let own = machines.filter(|(id, _)| engine.is_same_human(*id));
        // One that was brought here knows the password before the room tells it.
        let is_told = shared::load::<Vec<u8>>(engine, PASSWORD)?.is_some();
        Ok::<_, DaemonError>((is_told, own.count() <= 1))
    })?;
    let is_owner = is_told || human::proven_for(hub)?.is_some() || own::keeper(hub).is_some();
    // An invited Human may have no password. With one machine there is
    // no other one that the PIN would open.
    if !is_owner {
        return is_alone.then_some(()).ok_or(DaemonError::NothingToProve);
    }
    compared.note(&prove(hub, password.ok_or(DaemonError::PasswordNeeded)?).await?);
    Ok(())
}

/// Shows with the password that the Human asks, for what a program must not get by a
/// password that it chose itself.
pub(crate) async fn prove(hub: &Hub, password: Secret) -> Result<Typed, DaemonError> {
    compare_where_kept(hub, password, true, true).await
}

/// Where the password is kept: in the group of the Human's machines, or in a room before
/// there is one. Two groups can become one meanwhile, and then it is the other one.
async fn compare_where_kept(
    hub: &Hub,
    password: Secret,
    must_be_proven: bool,
    is_limited: bool,
) -> Result<Typed, DaemonError> {
    loop {
        let keeper = own::keeper(hub);
        let used = keeper.as_deref().unwrap_or(hub);
        let result = compare_in((hub, used), password.clone(), must_be_proven, is_limited).await;
        match result {
            // What was noted in the group of before would end with it.
            Ok(_) | Err(DaemonError::NoRoom) if own::is_replaced(hub, used) => {}
            result => {
                let is_humans = own::is_group(used);
                return result.map(|typed| Typed { is_humans, ..typed });
            }
        }
    }
}

/// Whether the password of now is one that anybody could have chosen here. A mark without
/// a time came along from the group of before.
pub(crate) fn is_unproven(hub: &Hub) -> Result<bool, DaemonError> {
    hub.with(|active| {
        let changed = shared::load::<Vec<u8>>(&active.engine, PASSWORD)?;
        let unproven = shared::load::<u64>(&active.engine, UNPROVEN)?;
        Ok::<_, DaemonError>(
            unproven.is_some_and(|(_, at)| {
                changed.is_some_and(|(changed, _)| at == 0 || changed == at)
            }),
        )
    })
}

/// For a forgotten PIN. The murmur password is a stronger secret, which only
/// the Human knows.
async fn reset_pin(
    hub: &Hub,
    password: Secret,
    new: Option<Secret>,
    compared: &Compared,
) -> Result<(), DaemonError> {
    let typed = prove(hub, password).await?;
    keep(hub, PIN_ATTEMPTS, &Attempts::default())?;
    let before = hub.with(|active| stored_pin(&active.engine))?;
    if before.1.is_some() || new.is_some() {
        compared.note(&typed);
    }
    store_new(hub, new, &before).await
}

/// Whether this is the password of the Human.
pub(crate) async fn check_password(hub: &Hub, password: Secret) -> Result<(), DaemonError> {
    compare(hub, password).await.map(|_| ())
}

/// Notes that anybody could have chosen the password of now, since nobody showed the one
/// of before.
pub(crate) fn mark_unproven(hub: &Hub) -> Result<(), DaemonError> {
    hub.with(|active| {
        let changed = shared::load::<Vec<u8>>(&active.engine, PASSWORD)?;
        let changed = changed.map_or(0, |(changed, _)| changed);
        shared::save_here(&active.engine, UNPROVEN, &changed)
    })
}

/// Checks the password that was proven here, or the shared one if none was. Any machine of
/// the Human can replace the shared one, also one that somebody took. If the Human did,
/// the one of before leads to the new one here, see `own::password::believe`. Attempts are
/// limited.
pub(crate) async fn compare(hub: &Hub, password: Secret) -> Result<Typed, DaemonError> {
    compare_where_kept(hub, password, false, true).await
}

/// The same for the page, which has a pause of its own for each device. One that is the
/// same for all would let any stranger keep the Human out.
pub(crate) async fn compare_on_page(hub: &Hub, password: Secret) -> Result<Typed, DaemonError> {
    compare_where_kept(hub, password, false, false).await
}

async fn compare_in(
    (asked, hub): (&Hub, &Hub),
    password: Secret,
    must_be_proven: bool,
    is_limited: bool,
) -> Result<Typed, DaemonError> {
    if must_be_proven && human::proven_for(asked)?.is_none() && is_unproven(hub)? {
        return Err(DaemonError::PasswordReplaced);
    }
    let (proven, shared) = hub.with(|active| {
        let engine = &active.engine;
        let shared = shared::load::<Vec<u8>>(engine, PASSWORD)?;
        Ok::<_, DaemonError>((human::proven(engine)?, shared.map(|(_, shared)| shared)))
    })?;
    let shared = shared.or(proven.clone()).ok_or(DaemonError::NoRoom)?;
    let first = proven.clone().unwrap_or_else(|| shared.clone());
    let is_replaced = first != shared;
    if is_limited {
        attempt(hub, RESET_ATTEMPTS)?;
    }
    let (now, again) = (shared.clone(), password.clone());
    let checked = blocking(move || open(first, &password));
    let mut typed = checked.await.map_err(|error| match error {
        DaemonError::Pair(PairError::Rejected) if is_replaced => {
            ProofProblem::WrongPassword(human::own_name(hub)).into()
        }
        error => error,
    })?;
    if is_limited {
        keep(hub, RESET_ATTEMPTS, &Attempts::default())?;
    }
    let is_unproven = is_unproven(hub)?;
    // What checks a password is made with chance, so the same one can have other bytes.
    let same = blocking(move || Ok(is_replaced.then(|| open(now, &again).ok()).flatten()));
    let same = same.await?;
    hub.with(|active| {
        if let Some(same) = same {
            own::password::keep(&active.engine, &same.verifier, Some(same.signer.id()))?;
            typed = same;
        }
        // Now it is proven here too, unless anybody could have chosen it.
        if proven.is_none() && !is_unproven {
            human::keep_password(&active.engine, Some(&shared))?;
        }
        learn(&active.engine, &typed)
    })?;
    Ok(typed)
}
