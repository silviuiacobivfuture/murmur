//! The one password. What is shared in the group can be replaced by any machine of it,
//! also by one that somebody took. So each machine believes only a password that was
//! proven on it, or one that the password of before has signed.

use std::sync::Arc;

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_net::{MachineKey, verify_signature};
use murmur_pair::{MIN_PASSWORD_CHARS, PairError, Verifier, is_common};
use murmur_proto::{Knows, OwnFacts, PasswordChange, PeerAsked, PeerOwn, ProofProblem, Secret};

use super::{adopt, in_rooms, load, own_rooms, save, told};
use crate::{
    DaemonError, OwnError,
    guard::{self, blocking},
    house::House,
    hub::{Hub, lock},
    human::{self, Proven, keep_password, proven},
    login::Compared,
    shared::{self, PASSWORD},
};

/// The public half of what the proven password signs with. Only known after somebody
/// typed it here.
const KEY: &str = "password_key";
/// The last changes, oldest first, for machines that were off.
const CHANGES: &str = "password_changes";
const MAX_CHANGES: usize = 16;

/// A password that was typed and is right.
pub(crate) struct Typed {
    pub(crate) verifier: Vec<u8>,
    pub(crate) signer: MachineKey,
    /// It was compared with the one of the Human, and not with that of a room.
    pub(crate) is_humans: bool,
}

pub(super) fn key(engine: &Engine) -> Result<Option<MachineId>, DaemonError> {
    load(engine, KEY)
}

pub(super) fn set_key(engine: &Engine, key: Option<MachineId>) -> Result<(), DaemonError> {
    save(engine, KEY, &key)
}

pub(super) fn changes(engine: &Engine) -> Result<Vec<PasswordChange>, DaemonError> {
    load(engine, CHANGES)
}

pub(crate) fn shared(engine: &Engine) -> Result<Option<Vec<u8>>, DaemonError> {
    Ok(shared::load::<Vec<u8>>(engine, PASSWORD)?.map(|(_, verifier)| verifier))
}

/// What a new own room keeps. `None` if there is no password yet.
pub(crate) fn for_room(house: &House) -> Result<Option<Vec<u8>>, DaemonError> {
    let Some(group) = house.own.group() else {
        return Ok(None);
    };
    group.with(|active| {
        // The shared one arrives a moment after this machine came into a group.
        match shared(&active.engine)? {
            Some(shared) => Ok(Some(shared)),
            None => proven(&active.engine),
        }
    })
}

/// Marks a password without telling what checks it.
pub(super) fn mark(verifier: &[u8]) -> [u8; 32] {
    *blake3::hash(verifier).as_bytes()
}

/// Keeps one that was proven here.
pub(crate) fn keep(
    engine: &Engine,
    verifier: &Vec<u8>,
    key: Option<MachineId>,
) -> Result<(), DaemonError> {
    keep_password(engine, Some(verifier))?;
    save(engine, KEY, &key)
}

/// Slow by design.
pub(crate) fn open(verifier: Vec<u8>, password: &Secret) -> Result<Typed, PairError> {
    let secret = Verifier::from_bytes(&verifier)?.open(&password.0)?;
    let signer = MachineKey::from_seed(&secret).map_err(|_| PairError::Internal)?;
    Ok(Typed {
        verifier,
        signer,
        is_humans: false,
    })
}

/// Makes what checks a new password.
pub(super) async fn make(password: Secret) -> Result<Typed, DaemonError> {
    blocking(move || {
        let verifier = Verifier::create(&password.0)?.to_bytes().to_vec();
        open(verifier, &password)
    })
    .await
}

/// Notes the key of a password that was right, if it is the one that counts here.
pub(crate) fn learn(engine: &Engine, typed: &Typed) -> Result<(), DaemonError> {
    if proven(engine)?.as_ref() == Some(&typed.verifier) && key(engine)?.is_none() {
        save(engine, KEY, &Some(typed.signer.id()))?;
    }
    Ok(())
}

/// Somebody types the password on this machine, for more than to log in.
pub(crate) async fn typed(house: &House, password: Secret) -> Result<Typed, DaemonError> {
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let typed = guard::prove(&group, password).await?;
    // Perhaps this is what was missing to believe a change.
    group.changed();
    Ok(typed)
}

/// The same only to log in. It may be one that somebody chose without the one of before.
pub(crate) async fn typed_for_login(house: &House, password: Secret) -> Result<(), DaemonError> {
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let checked = guard::compare(&group, password.clone()).await;
    logged_in(house, &group, checked, password).await
}

/// The same on the page, which counts the wrong ones itself (`page::pause`).
pub(crate) async fn typed_on_page(house: &House, password: Secret) -> Result<(), DaemonError> {
    let group = house.own.group().ok_or(OwnError::NoPassword)?;
    let checked = guard::compare_on_page(&group, password.clone()).await;
    logged_in(house, &group, checked, password).await
}

async fn logged_in(
    house: &House,
    group: &Hub,
    checked: Result<Typed, DaemonError>,
    password: Secret,
) -> Result<(), DaemonError> {
    if let Err(error) = checked {
        return Err(adopt::explain(house, group, error, password).await);
    }
    group.changed();
    Ok(())
}

/// Refuses what anybody would try first.
pub(crate) fn check_new(house: &House, new: &Secret) -> Result<(), DaemonError> {
    if new.0.chars().count() < MIN_PASSWORD_CHARS {
        return Err(PairError::PasswordTooShort {
            minimum: MIN_PASSWORD_CHARS,
        }
        .into());
    }
    let mut names = Vec::new();
    for room in in_rooms(house) {
        names.extend(room.hub.room().map(|(_, name)| name.to_string()));
        room.hub.with(|active| {
            let engine = &active.engine;
            names.extend(engine.machines().iter().map(|(_, name)| name.to_string()));
            names.extend(
                engine
                    .human_name(engine.human_of(engine.id()))
                    .map(|name| name.to_string()),
            );
            Ok::<_, DaemonError>(())
        })?;
    }
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    match is_common(&new.0, &names) {
        true => Err(OwnError::Common.into()),
        false => Ok(()),
    }
}

/// The password of now, for whatever puts another one in its place. `None` if there is
/// none. The other way is `lost::forgot`, which takes a day.
pub(super) async fn present(
    house: &House,
    current: Option<Secret>,
) -> Result<Option<Typed>, DaemonError> {
    adopt::begin(house).await?;
    let Some(group) = house.own.group() else {
        // The password of a room is on its way here.
        return match own_rooms(house).is_empty() {
            true => Ok(None),
            false => Err(OwnError::OldNeeded.into()),
        };
    };
    let current = current.ok_or(OwnError::OldNeeded)?;
    match typed(house, current.clone()).await {
        Ok(typed) => Ok(Some(typed)),
        Err(error) => Err(adopt::explain(house, &group, error, current).await),
    }
}

/// Changes it, or chooses the first one.
pub(crate) async fn change(
    house: &Arc<House>,
    current: Option<Secret>,
    new: Secret,
    compared: &Compared,
) -> Result<(), DaemonError> {
    let _alone = house.own.alone.lock().await;
    check_new(house, &new)?;
    let old = present(house, current.clone()).await?;
    let made = make(new).await?;
    let (Some(old), Some(group), Some(current)) = (old, house.own.group(), current) else {
        adopt::choose(house, made).await?;
        return told::refresh(house);
    };
    replace(&group, &made, &old)?;
    compared.note(&old);
    spread(house, &group)?;
    tell(&group, current, &made);
    told::refresh(house)
}

fn replace(group: &Hub, made: &Typed, old: &Typed) -> Result<(), DaemonError> {
    shared::change_here(group, PASSWORD, made.verifier.clone())?;
    let mut change = PasswordChange {
        before: old.signer.id(),
        key: made.signer.id(),
        verifier: made.verifier.clone(),
        signature: Vec::new(),
    };
    change.signature = old.signer.sign(&change.bytes())?.to_vec();
    group.with(|active| {
        let engine = &active.engine;
        keep(engine, &made.verifier, Some(made.signer.id()))?;
        let mut all = changes(engine)?;
        all.push(change);
        save_changes(engine, all)
    })
}

pub(super) fn save_changes(
    engine: &Engine,
    mut all: Vec<PasswordChange>,
) -> Result<(), DaemonError> {
    let extra = all.len().saturating_sub(MAX_CHANGES);
    all.drain(..extra);
    save(engine, CHANGES, &all)
}

/// Each own room keeps a copy, with which 0.6.0 can go on, and lets machines join that
/// have it.
pub(super) fn spread(house: &House, group: &Hub) -> Result<(), DaemonError> {
    let (now_shared, now_proven) = group.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>((shared(engine)?, proven(engine)?))
    })?;
    let Some(verifier) = now_shared else {
        return Ok(());
    };
    for room in own_rooms(house) {
        let known = room.hub.with(|active| shared(&active.engine))?;
        if known.as_ref() != Some(&verifier) {
            shared::change_here(&room.hub, PASSWORD, verifier.clone())?;
            if let (Some((_, name)), Some(known)) = (room.hub.room(), known) {
                adopt::remember(group, name, known)?;
            }
        }
        room.hub
            .with(|active| keep_password(&active.engine, now_proven.as_ref()))?;
    }
    Ok(())
}

/// Machines that are on hear the new password with a proof of the old one, so also those
/// that never saw the old one typed.
fn tell(group: &Arc<Hub>, old: Secret, made: &Typed) {
    let machines: Vec<_> = lock(&group.links).keys().copied().collect();
    for machine in machines {
        let (hub, old) = (group.clone(), old.clone());
        let asked = PeerAsked::Own(PeerOwn::Changed {
            verifier: made.verifier.clone(),
            key: made.signer.id(),
        });
        group.spawn(async move {
            // If it fails, the signed change is still there, or somebody types it there.
            let _ = human::ask(&hub, machine, &asked, Some((Knows::Password, old))).await;
        });
    }
}

/// Another machine changed it, and showed the one of before.
pub(super) fn changed(
    house: &House,
    shown: Proven,
    verifier: &Vec<u8>,
    key: MachineId,
) -> Result<(), DaemonError> {
    if !shown.is_password() {
        return Err(ProofProblem::Missing.into());
    }
    Verifier::from_bytes(verifier)?;
    let group = house.own.group().ok_or(DaemonError::NoRoom)?;
    group.with(|active| keep(&active.engine, verifier, Some(key)))?;
    for room in own_rooms(house) {
        room.hub
            .with(|active| keep_password(&active.engine, Some(verifier)))?;
    }
    group.changed();
    Ok(())
}

/// Takes changes from other machines that the password of before has signed, one after
/// the other.
pub(super) fn believe(house: &House) -> Result<(), DaemonError> {
    let group = house.own.group().ok_or(DaemonError::NoRoom)?;
    let told: Vec<OwnFacts> = super::told::heard(&group);
    let signed: Vec<_> = told.into_iter().flat_map(|facts| facts.changes).collect();
    let new = group.with(|active| {
        let engine = &active.engine;
        let (mut all, mut newest) = (changes(engine)?, None);
        // Whoever made one cannot keep this going for ever.
        for _ in 0..MAX_CHANGES {
            let before = key(engine)?;
            let is_next = |change: &&PasswordChange| Some(change.before) == before;
            let Some(next) = signed
                .iter()
                .filter(is_next)
                .find(|change| is_signed(change))
            else {
                break;
            };
            keep(engine, &next.verifier, Some(next.key))?;
            newest = Some(next.verifier.clone());
            all.push(next.clone());
        }
        if newest.is_some() {
            save_changes(engine, all)?;
        }
        Ok::<_, DaemonError>(newest)
    })?;
    if let Some(new) = new {
        for room in own_rooms(house) {
            room.hub
                .with(|active| keep_password(&active.engine, Some(&new)))?;
        }
    }
    Ok(())
}

fn is_signed(change: &PasswordChange) -> bool {
    let signature = change.signature.as_slice().try_into();
    signature.is_ok_and(|signature| verify_signature(change.before, &change.bytes(), signature))
        && change.before != change.key
        && Verifier::from_bytes(&change.verifier).is_ok()
}
