//! Https for the page, so that a phone can have it as an app. Off until the Human
//! turns it on (`set`), and then on for all of their machines that can serve the page.
//!
//! 1. A machine without a good certificate makes a key and tells the others its
//!    public half, in its `TrustFacts`.
//! 2. The machine that serves the page signs for those that ask, all at once
//!    (`sign`). The key of the authority exists only in that moment.
//! 3. Each machine finds its certificate in what that one says, checks it, and keeps
//!    it (`kept`). Then it stops asking.
//!
//! Both sides know from the connection which machine speaks. Everything that is told
//! is public.

mod kept;
mod sign;

use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use murmur_cert::{CertError, Key, Place, is_good};
use murmur_core::MachineId;
use murmur_proto::{SignedFor, TrustFacts};
use tokio::task::block_in_place;

use self::{
    kept::{Certificate, Kept},
    sign::{Signer, names},
};
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock, now},
    page::{self, holder},
    plane::may_share,
    shared::MAX_AHEAD,
    web,
};

/// Several things often change at once.
const TOGETHER: Duration = Duration::from_millis(50);
/// Dates of certificates come with every look, though nobody changes anything.
const PAUSE: Duration = Duration::from_secs(60);

impl From<CertError> for DaemonError {
    fn from(error: CertError) -> Self {
        Self::Io(error.to_string())
    }
}

/// What this machine keeps in mind between two looks.
#[derive(Default)]
struct Mind {
    signer: Signer,
    /// The room and the certificate that the page has now.
    shown: Option<([u8; 16], Vec<u8>)>,
    failed: Option<String>,
}

/// Turns https on or off, on all machines that can serve the page.
pub(crate) fn set(house: &House, hub: &Hub, enabled: bool) -> Result<(), DaemonError> {
    web::home(house, hub)?;
    let home = page::home(house);
    bring(house, &home)?;
    home.update(|engine| {
        let mut kept = kept::load(engine)?;
        kept.changed = now().max(kept.changed.saturating_add(1));
        kept.wanted = enabled;
        kept::save(engine, &kept)
    })
}

pub(crate) async fn run(house: Arc<House>) {
    let mut mind = Mind::default();
    let mut changes = house.first().hub.fleet.changes.subscribe();
    loop {
        changes.borrow_and_update();
        let looked = look(&house, &mut mind).await;
        let pause = looked.unwrap_or_else(|error| {
            // It is tried again, and told only once.
            let told = Some(error.to_string());
            if mind.failed != told {
                house.first().hub.problem(&error);
                mind.failed = told;
            }
            PAUSE
        });
        tokio::select! {
            () = tokio::time::sleep(pause) => {}
            changed = changes.changed() => match changed {
                Ok(()) => tokio::time::sleep(TOGETHER).await,
                Err(_) => return,
            },
        }
    }
}

/// Returns when to look again, if nothing changes before that.
async fn look(house: &House, mind: &mut Mind) -> Result<Duration, DaemonError> {
    let home = page::home(house);
    let hub = &*home;
    for other in house.rooms().into_iter().chain(house.own.places()) {
        if !Arc::ptr_eq(&other.hub, &home) {
            other.hub.web.https.turn_off();
        }
    }
    let Some(id) = hub.room_id() else {
        show(hub, mind, None)?;
        tell(house, None, None);
        return Ok(PAUSE);
    };
    if hub.is_removed() {
        // Whoever joins again does so as a new machine.
        hub.with(|active| kept::forget(&active.engine))?;
        show(hub, mind, None)?;
        tell(house, None, None);
        return Ok(PAUSE);
    }
    bring(house, &home)?;
    let mut kept = hear(hub)?;
    let mut facts = TrustFacts {
        wanted: kept.wanted,
        changed: kept.changed,
        ..TrustFacts::default()
    };
    if !kept.wanted {
        *mind = Mind::default();
        hub.web.https.turn_off();
        tell(house, None, Some(facts).filter(|facts| facts.changed > 0));
        return Ok(PAUSE);
    }

    let own = lock(&hub.fleet.roles).clone();
    let address = own.page_url.as_deref().and_then(address_of);
    let mut pause = PAUSE;
    if let Some(address) = address {
        if own.able && kept.needs(address.ip(), now()) {
            if kept.asked.is_none() {
                kept.asked = Some(Key::new()?.secret()?.to_vec());
                hub.with(|active| kept::save(&active.engine, &kept))?;
            }
        } else if kept.asked.take().is_some() {
            hub.with(|active| kept::save(&active.engine, &kept))?;
        }
        if own.serving && holder(house) == Some(hub.key.id()) {
            let asked = kept.asked.as_deref().map(public).transpose()?;
            let asked = asked.map(|key| (key, address.ip()));
            if let Some(wait) = mind.signer.look(hub, asked).await? {
                pause = wait;
            }
        } else {
            mind.signer = Signer::default();
        }
        if let Some(new) = find(house, hub, mind, &kept, address.ip()).await? {
            kept.take(new, address.ip(), now());
            hub.with(|active| kept::save(&active.engine, &kept))?;
        }
    }
    facts.asks = kept.asked.as_deref().map(public).transpose()?;
    facts.signed = mind.signer.signed().to_vec();
    let usable = address.map_or_else(Vec::new, |at| kept.usable(at.ip(), now()));
    facts.authorities = usable.iter().map(|one| one.authority.clone()).collect();
    let first = usable.first().copied();
    show(hub, mind, first.map(|certificate| (id, certificate)))?;
    let secure_url = address.filter(|_| first.is_some());
    tell(
        house,
        secure_url.map(|at| format!("https://{at}/")),
        Some(facts),
    );
    Ok(pause)
}

/// What the room kept that had the page before there was a group goes on there, with the
/// certificates that phones know.
fn bring(house: &House, home: &Arc<Hub>) -> Result<(), DaemonError> {
    let room = web::room(house).hub.clone();
    if Arc::ptr_eq(&room, home) || !room.is_in_room() || home.with(|a| kept::is_there(&a.engine))? {
        return Ok(());
    }
    let before = room.with(|active| kept::load(&active.engine))?;
    if before.changed > 0 {
        home.with(|active| kept::save(&active.engine, &before))?;
    }
    Ok(())
}

/// The same for a machine that goes to another group. Phones know its certificate, and
/// nobody should have to install another one.
pub(crate) fn carry_over(before: &Hub, after: &Hub) -> Result<(), DaemonError> {
    let kept = before.with(|active| kept::load(&active.engine))?;
    after.with(|active| match kept.changed > 0 {
        true => kept::save(&active.engine, &kept),
        false => Ok(()),
    })
}

/// What the Human chose while this machine was between both groups.
pub(crate) fn carry_late(before: &Hub, after: &Hub) -> Result<(), DaemonError> {
    let late = before.with(|active| kept::load(&active.engine))?;
    after.with(
        |active| match late.changed > kept::load(&active.engine)?.changed {
            true => kept::save(&active.engine, &late),
            false => Ok(()),
        },
    )
}

/// Takes over what the Human wants, if another machine heard of it later.
fn hear(hub: &Hub) -> Result<Kept, DaemonError> {
    hub.with(|active| {
        let engine = &active.engine;
        let mut kept = kept::load(engine)?;
        let machines = engine.machines().into_iter();
        let others = machines.filter(|(id, _)| *id != engine.id() && may_share(hub, engine, *id));
        let said = others.filter_map(|(id, _)| hub.fleet.of(id)?.roles?.trust);
        let said = said.map(|facts| (facts.changed, facts.wanted));
        // One from far in the future would block all later ones.
        let limit = now().saturating_add(MAX_AHEAD);
        let newest = said.filter(|(changed, _)| *changed <= limit).max();
        if let Some(newest) = newest.filter(|newest| *newest > (kept.changed, kept.wanted)) {
            (kept.changed, kept.wanted) = newest;
            kept::save(engine, &kept)?;
        }
        Ok::<_, DaemonError>(kept)
    })
}

/// The certificate that this machine asked for, once the one that serves the page
/// signed it. Whatever is wrong with it, this machine goes on asking.
async fn find(
    house: &House,
    hub: &Hub,
    mind: &Mind,
    kept: &Kept,
    address: IpAddr,
) -> Result<Option<Certificate>, DaemonError> {
    let Some((secret, holder)) = kept.asked.as_ref().zip(holder(house)) else {
        return Ok(None);
    };
    let own = hub.key.id();
    let signed = match holder == own {
        true => mind.signer.signed().to_vec(),
        false => signed_by(hub, holder)?,
    };
    let key = Key::read(secret)?;
    let public = STANDARD.encode(key.public());
    let mut mine = signed
        .into_iter()
        .filter(|one| one.machine == own && one.key == public);
    let Some(mine) = mine.next() else {
        return Ok(None);
    };
    let names = names(&hub.network).await;
    let name = names.and_then(|names| names.this.dns_name);
    let place = Place::new(address, name.as_deref());
    let is_fine = || {
        let authority = STANDARD.decode(&mine.authority.certificate).ok()?;
        let certificate = STANDARD.decode(&mine.certificate).ok()?;
        let good = |at: u64| is_good(&authority, &certificate, &key, &place, at / 1000).is_ok();
        // It says itself when it ends, and that must be true.
        let end = mine.authority.until;
        (good(now()) && good(end.saturating_sub(1000))).then_some(certificate)
    };
    let certificate = block_in_place(is_fine);
    Ok(certificate.map(|certificate| Certificate {
        address,
        secret: secret.clone(),
        certificate,
        authority: mine.authority,
    }))
}

fn signed_by(hub: &Hub, machine: MachineId) -> Result<Vec<SignedFor>, DaemonError> {
    let may = hub.with(|active| Ok::<_, DaemonError>(may_share(hub, &active.engine, machine)))?;
    let facts = hub.fleet.of(machine).filter(|_| may);
    let trust = facts.and_then(|facts| facts.roles?.trust);
    Ok(trust.map_or_else(Vec::new, |trust| trust.signed))
}

fn public(secret: &[u8]) -> Result<String, CertError> {
    Ok(STANDARD.encode(Key::read(secret)?.public()))
}

/// Where a page is, by what its machine says.
fn address_of(url: &str) -> Option<SocketAddr> {
    let host = url.strip_prefix("http://")?;
    host.strip_suffix('/')?.parse().ok()
}

/// Gives the page this certificate, or none.
fn show(
    hub: &Hub,
    mind: &mut Mind,
    new: Option<([u8; 16], &Certificate)>,
) -> Result<(), DaemonError> {
    let shown = new.map(|(room, one)| (room, one.certificate.clone()));
    if mind.shown == shown && hub.web.https.is_on() == shown.is_some() {
        return Ok(());
    }
    match new {
        Some((_, one)) => hub.web.https.turn_on(&one.certificate, &one.secret)?,
        None => hub.web.https.turn_off(),
    }
    mind.shown = shown;
    Ok(())
}

/// Tells other machines and screens, if something is new.
fn tell(house: &House, secure_url: Option<String>, trust: Option<TrustFacts>) {
    {
        let first = house.first();
        let mut roles = lock(&first.hub.fleet.roles);
        if roles.secure_url == secure_url && roles.trust == trust {
            return;
        }
        roles.secure_url = secure_url;
        roles.trust = trust;
    }
    house.changed();
}
