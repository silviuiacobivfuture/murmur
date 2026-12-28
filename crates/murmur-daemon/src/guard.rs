//! The optional PIN that keeps other programs from acting as the Human. It is
//! the same for the whole session, so no machine is a way around it.
//!
//! Its limit: hooks and agents cannot know the PIN, so what they need stays
//! open. That is sending as an agent of this machine, and `Turn`, which can
//! claim that a Human started the turn and so resets the agent's hop limit. An
//! agent that runs commands can therefore pose as another local agent, but not
//! as the Human.

use murmur_engine::{Engine, EngineError};
use murmur_pair::{Attempts, PairError, Verifier, check_pin, hash_pin};
use murmur_proto::{DialogReply, Request, Secret, Sender, decode, encode};

use crate::{
    DaemonError,
    hub::{Hub, now},
    join,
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
    /// It is the web page. Pairing a phone needed the PIN.
    Page,
}

/// Whether only the Human may ask for this.
fn is_protected(request: &Request) -> bool {
    // A note is a message in the Human's name, also when it goes with a denial.
    if matches!(request, Request::Decide { note, .. } if !note.trim().is_empty()) {
        return true;
    }
    // Saying no is always possible.
    if let Request::AnswerDialog { reply, .. } = request {
        return *reply != DialogReply::Allow(false);
    }
    matches!(
        request,
        Request::Send {
            from: Sender::User,
            ..
        } | Request::Decide { allow: true, .. }
            | Request::SetPolicy { .. }
            | Request::SetTeam { .. }
            | Request::SetOrchestrator { .. }
            | Request::DismissAgent { .. }
            | Request::Update { .. }
            | Request::RestartAgent { .. }
            | Request::RenameMachine { .. }
            | Request::RemoveMachine { .. }
            | Request::Leave
            | Request::SetLimits { .. }
            | Request::SetFileLimits { .. }
            | Request::SetPopups { .. }
            | Request::ChangePassword { .. }
            | Request::Invite { .. }
            | Request::CancelInvitation { .. }
            | Request::NameHuman { .. }
            | Request::RemoveHuman { .. }
            | Request::SetWeb { .. }
            | Request::PairPhone
            | Request::RevokePhone { .. }
            | Request::AskRole { .. }
            | Request::AnswerRole { allow: true, .. }
            | Request::CancelRole { .. }
            | Request::SetMainOrder { .. }
            | Request::StartOrchestrator { .. }
            | Request::WaitForOrchestrator
            | Request::AllowStart { .. }
            // They can hold secrets.
            | Request::Work(_)
            | Request::Block(_)
    )
}

pub(crate) fn check(hub: &Hub, unlocked: &Unlocked, request: &Request) -> Result<(), DaemonError> {
    if !is_protected(request) || !hub.has_session() || matches!(unlocked, Unlocked::Page) {
        return Ok(());
    }
    let current = hub.with(|active| stored_pin(&active.engine))?;
    match unlocked {
        _ if current.1.is_none() => Ok(()),
        Unlocked::With(pin) if *pin == current => Ok(()),
        _ => Err(DaemonError::Locked),
    }
}

/// Allows protected actions for the right PIN, and for the web page. `home` is
/// the session that keeps the page. Pairing a phone needed the PIN of that one
/// only, so in the others the page has shown nothing yet.
pub(crate) async fn unlock_client(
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
    unlock(hub, Some(pin)).await.map(Unlocked::With)
}

/// Returns the current PIN if `pin` is right, or if there is no PIN.
async fn unlock(hub: &Hub, pin: Option<Secret>) -> Result<StoredPin, DaemonError> {
    let current = hub.with(|active| stored_pin(&active.engine))?;
    let Some(hash) = current.1.clone() else {
        return Ok(current);
    };
    let pin = pin.ok_or(DaemonError::Locked)?;
    attempt(hub, PIN_ATTEMPTS)?;
    blocking(move || check_pin(&pin.0, &hash)).await?;
    keep(hub, PIN_ATTEMPTS, &Attempts::default())?;
    Ok(current)
}

/// Counts an attempt before it is checked, so that a crash cannot hide it.
fn attempt(hub: &Hub, name: &str) -> Result<(), DaemonError> {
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

fn keep(hub: &Hub, name: &str, attempts: &Attempts) -> Result<(), DaemonError> {
    hub.with(|active| save(&active.engine, name, attempts))
}

/// Stretching a secret takes a noticeable fraction of a second.
pub(crate) async fn blocking<T: Send + 'static>(
    action: impl FnOnce() -> Result<T, PairError> + Send + 'static,
) -> Result<T, DaemonError> {
    let result = tokio::task::spawn_blocking(action).await;
    Ok(result.map_err(|_| PairError::Internal)??)
}

async fn store_new(hub: &Hub, new: Option<Secret>) -> Result<(), DaemonError> {
    let hash = match new {
        Some(pin) => Some(blocking(move || hash_pin(&pin.0)).await?),
        None => None,
    };
    shared::change_here(hub, PIN, hash)
}

/// Changes the PIN or the password.
pub(crate) async fn change(hub: &Hub, request: Request) -> Result<(), DaemonError> {
    match request {
        Request::ChangePassword { password, current } => {
            change_password(hub, current, password).await
        }
        Request::SetPin {
            current,
            new,
            password,
        } => set_pin(hub, current, new, password).await,
        Request::ResetPin { password, new } => reset_pin(hub, password, new).await,
        // `requests` names those that come here.
        _ => Err(EngineError::Internal.into()),
    }
}

async fn set_pin(
    hub: &Hub,
    current: Option<Secret>,
    new: Option<Secret>,
    password: Option<Secret>,
) -> Result<(), DaemonError> {
    let before = unlock(hub, current).await?;
    if before.1.is_none() && new.is_some() {
        prove_human(hub, password).await?;
    }
    store_new(hub, new).await
}

/// Before the first PIN. Any program can ask for one, and could then do all that
/// needs a PIN, on every machine of the session.
async fn prove_human(hub: &Hub, password: Option<Secret>) -> Result<(), DaemonError> {
    let (is_owner, is_alone) = hub.with(|active| {
        let engine = &active.engine;
        let machines = engine.machines().into_iter();
        let own = machines.filter(|(id, _)| engine.is_same_human(*id));
        let is_owner = shared::load::<Vec<u8>>(engine, PASSWORD)?.is_some();
        Ok::<_, DaemonError>((is_owner, own.count() <= 1))
    })?;
    // An invited Human knows no password of the session. With one machine there is
    // no other one that the PIN would open.
    if !is_owner {
        return is_alone.then_some(()).ok_or(DaemonError::NothingToProve);
    }
    prove(hub, password.ok_or(DaemonError::PasswordNeeded)?).await
}

/// Shows with the password that the Human asks.
async fn prove(hub: &Hub, password: Secret) -> Result<(), DaemonError> {
    if is_unproven(hub)? {
        return Err(DaemonError::PasswordReplaced);
    }
    check_password(hub, password).await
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
    hub: &Hub,
    current: Option<Secret>,
    new: Secret,
) -> Result<(), DaemonError> {
    // `check` asked for the PIN, if there is one.
    let has_pin = hub.with(|active| stored_pin(&active.engine))?.1.is_some();
    let is_proven = match current {
        _ if has_pin => true,
        Some(current) => {
            check_password(hub, current).await?;
            !is_unproven(hub)?
        }
        None => false,
    };
    join::change_password(hub, new).await?;
    if is_proven {
        return Ok(());
    }
    hub.with(|active| {
        let changed = shared::load::<Vec<u8>>(&active.engine, PASSWORD)?;
        let changed = changed.map_or(0, |(changed, _)| changed);
        shared::save_here(&active.engine, UNPROVEN, &changed)
    })
}

/// For a forgotten PIN. The session password is a stronger secret, which only
/// the Human knows.
async fn reset_pin(hub: &Hub, password: Secret, new: Option<Secret>) -> Result<(), DaemonError> {
    prove(hub, password).await?;
    keep(hub, PIN_ATTEMPTS, &Attempts::default())?;
    store_new(hub, new).await
}

/// Whether this is the session password. Attempts are limited.
pub(crate) async fn check_password(hub: &Hub, password: Secret) -> Result<(), DaemonError> {
    let verifier = hub.with(|active| shared::load::<Vec<u8>>(&active.engine, PASSWORD))?;
    let (_, verifier) = verifier.ok_or(DaemonError::NoSession)?;
    attempt(hub, RESET_ATTEMPTS)?;
    blocking(move || Verifier::from_bytes(&verifier)?.check(&password.0)).await?;
    keep(hub, RESET_ATTEMPTS, &Attempts::default())
}
