//! The optional PIN that keeps other programs from acting as the Human. It is
//! the same for the whole session, so no machine is a way around it.
//!
//! Its limit: hooks and agents cannot know the PIN, so what they need stays
//! open. That is sending as an agent of this machine, and `Turn`, which can
//! claim that a Human started the turn and so resets the agent's hop limit. An
//! agent that runs commands can therefore pose as another local agent, but not
//! as the Human.

use murmur_engine::Engine;
use murmur_pair::{Attempts, PairError, Verifier, check_pin, hash_pin};
use murmur_proto::{DialogReply, Request, Secret, Sender, decode, encode};

use crate::{
    DaemonError,
    hub::{Hub, now},
    shared::{self, PASSWORD, PIN, Stamped},
};

/// Limiters are stored, so that restarting the daemon does not reset them.
const PIN_ATTEMPTS: &str = "pin_attempts";
const RESET_ATTEMPTS: &str = "reset_attempts";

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
            | Request::PhonePasses { .. }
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

pub(crate) async fn set_pin(
    hub: &Hub,
    current: Option<Secret>,
    new: Option<Secret>,
) -> Result<(), DaemonError> {
    unlock(hub, current).await?;
    store_new(hub, new).await
}

/// For a forgotten PIN. The session password is a stronger secret, which only
/// the Human knows.
pub(crate) async fn reset_pin(
    hub: &Hub,
    password: Secret,
    new: Option<Secret>,
) -> Result<(), DaemonError> {
    check_password(hub, password).await?;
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
