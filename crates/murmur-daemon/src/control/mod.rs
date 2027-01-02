//! Setting one machine of the Human from another one, or from the page. `ControlAsk` is
//! the one way for all of it, and `there` the one place where a machine carries out what
//! another one asks for. It does so with the same code as for its own clients.
//!
//! The machine that asks takes every secret out first (`seal`). The one that is asked
//! wants the Human's yes for itself, and a proof for each change: see `human`.

mod later;
mod look;
mod moves;
mod permit;
mod program;
mod stream;
mod there;
mod trial;

use std::{pin::Pin, sync::Arc};

use murmur_core::{Label, MachineId};
use murmur_net::NetError;
use murmur_proto::{
    Area, ControlAsk, ControlKind, ControlReply, Errand, Knows, PeerAnswer, PeerAsked, PeerControl,
    Reply, Request, Sealed, Secret,
};

pub use self::program::Program;
pub(crate) use self::{
    later::{State, run as run_later, waiting},
    permit::is_due as offers_permits,
    program::{Runner, handle as local},
    stream::Keys,
    there::{Next, answer},
    trial::{begin as begin_trial, keep as keep_trial, run as run_trial, switch as try_net},
};
use crate::{
    ControlError, DaemonError,
    clients::By,
    defaults::Kind,
    guard::{self, blocking},
    house::{House, Room},
    hub::{Hub, lock},
    human::{self, Shown, Unheard},
    invite,
    requests::{self, After},
};

/// Whom a request is about.
#[derive(Clone)]
struct Target {
    id: MachineId,
    name: Label,
}

impl Target {
    fn find(hub: &Hub, name: Label) -> Result<Self, DaemonError> {
        let id = hub.with(|active| Ok::<_, DaemonError>(active.engine.own_machine(&name)?))?;
        Ok(Self { id, name })
    }

    fn is_here(&self, hub: &Hub) -> bool {
        self.id == hub.key.id()
    }

    fn is_online(&self, hub: &Hub) -> bool {
        lock(&hub.links).contains_key(&self.id)
    }

    fn away(&self) -> DaemonError {
        ControlError::Away(self.name.to_string()).into()
    }

    async fn ask(
        &self,
        hub: &Hub,
        ask: PeerControl,
        typed: Option<(Knows, Secret)>,
    ) -> Result<ControlReply, Unheard> {
        match human::ask(hub, self.id, &PeerAsked::Control(ask), typed).await? {
            PeerAnswer::Control(reply) => Ok(reply),
            _ => Err(NetError::Incompatible.into()),
        }
    }
}

fn shown(reply: ControlReply) -> (Reply, After) {
    (Reply::Control(reply), After::Nothing)
}

type Boxed<'a> = Pin<Box<dyn Future<Output = Result<(Reply, After), DaemonError>> + Send + 'a>>;

/// As `requests::handle`, which this comes from.
fn again<'a>(house: &'a House, room: &'a Arc<Room>, request: Request, by: By) -> Boxed<'a> {
    Box::pin(requests::handle(house, room, request, by))
}

/// For the clients of this machine.
pub(crate) async fn handle(
    house: &House,
    room: &Arc<Room>,
    ask: ControlAsk,
    by: By,
) -> Result<(Reply, After), DaemonError> {
    let hub = &room.hub;
    match ask {
        ControlAsk::Look { machine, room: of } => {
            let target = Target::find(hub, machine)?;
            if target.is_here(hub) {
                let of = there::other_room(house, room, of.as_deref())?;
                return Ok(shown(look::settings(house, &of, hub).await?));
            }
            let reply = target.ask(hub, PeerControl::Look { room: of }, None).await;
            Ok(shown(reply.map_err(|error| error.or_away(target.away()))?))
        }
        ControlAsk::Do {
            machine,
            room: of,
            change,
            sure,
            password,
        } => {
            let target = Target::find(hub, machine)?;
            let kind = change.control().ok_or(ControlError::NotOffered)?;
            if target.is_here(hub) {
                // Its PIN is that of this room.
                if let Some(of) = of.filter(|_| kind != ControlKind::Reads)
                    && !Arc::ptr_eq(&house.find(&of)?, room)
                {
                    return Err(ControlError::ChooseRoom(of).into());
                }
                return here(house, room, *change, kind, sure, by).await;
            }
            let typed = match kind {
                ControlKind::Reads => None,
                _ => Some((Knows::Pin, human::carried(hub, Area::Control, &by)?)),
            };
            let errand = seal(*change, of, sure).await?;
            if kind == ControlKind::CanWait && !target.is_online(hub) {
                let pin = typed.map(|(_, pin)| pin).unwrap_or_default();
                return Ok(shown(later::keep(house, hub, target, errand, pin)?));
            }
            let typed = match password {
                Some(password) if typed.is_some() => Some((Knows::Password, password)),
                _ => typed,
            };
            let ask = PeerControl::Do(Box::new(errand.clone()));
            let reply = target.ask(hub, ask, typed).await;
            let reply = reply.map_err(|error| error.or_away(target.away()))?;
            // An older one must not come after it.
            later::replace(house, hub, &target, &errand)?;
            if let ControlReply::Trying { id, seconds, .. } = &reply {
                later::confirm(house, hub, &target, id.clone(), *seconds)?;
            }
            Ok(shown(reply))
        }
        ControlAsk::Bring {
            machine,
            into,
            name,
            password,
        } => {
            let target = Target::find(hub, machine)?;
            let into = house.find(&into)?;
            let pin = human::carried(hub, Area::Control, &by)?;
            let bring = invite_there(&into, name.unwrap_or(target.name.clone()), password).await?;
            let reply = target.ask(hub, bring, Some((Knows::Pin, pin))).await;
            Ok(shown(reply.map_err(|error| error.or_away(target.away()))?))
        }
        ControlAsk::Allow {
            machine,
            allowed,
            before,
            password,
        } => {
            let target = Target::find(hub, machine)?;
            match (target.is_here(hub), allowed) {
                (true, true) => {
                    human::allow(house, hub, Area::Control, Shown::Here(&by), None).await?;
                }
                (true, false) => human::forbid(house, Area::Control)?,
                (false, true) => {
                    let pin = human::carried(hub, Area::Control, &by)?;
                    let secrets = (pin, before, password);
                    human::allow_there(hub, target.id, Area::Control, secrets, (None, None))
                        .await
                        .map_err(|error| error.or_away(target.away()))?;
                }
                (false, false) => human::forbid_there(hub, target.id, Area::Control)
                    .await
                    .map_err(|error| error.or_away(target.away()))?,
            }
            Ok((Reply::Done, After::Nothing))
        }
        ControlAsk::Permits => Ok(shown(permit::all(hub).await?)),
        ControlAsk::Permit {
            machine,
            allowed,
            parts,
            folders,
            password,
        } => {
            let target = Target::find(hub, machine)?;
            let wish = permit::Wish {
                parts,
                folders,
                password,
            };
            let reply = permit::set(house, hub, &target, allowed, wish, &by).await?;
            Ok(shown(reply))
        }
        ControlAsk::NotNow => {
            permit::answered(house, hub)?;
            Ok((Reply::Done, After::Nothing))
        }
        ControlAsk::Keep { machine, id } => {
            let target = Target::find(hub, machine)?;
            if target.is_here(hub) {
                trial::keep(house, &id, None)?;
            } else {
                let asked = target.ask(hub, PeerControl::Keep { id }, None).await;
                asked.map_err(|error| error.or_away(target.away()))?;
            }
            Ok((Reply::Done, After::Nothing))
        }
        ControlAsk::Press { act, of } => Ok(shown(stream::press(house, act, of, &by).await?)),
        ControlAsk::Waiting => Ok(shown(ControlReply::Waiting {
            changes: waiting(hub),
        })),
        ControlAsk::TakeBack { id } => {
            later::take_back(house, hub, &id)?;
            Ok((Reply::Done, After::Nothing))
        }
    }
}

/// On this machine, for whoever could ask for the request itself.
async fn here(
    house: &House,
    room: &Arc<Room>,
    change: Request,
    kind: ControlKind,
    sure: bool,
    by: By,
) -> Result<(Reply, After), DaemonError> {
    if !sure && matches!(kind, ControlKind::Cuts | ControlKind::Tries) {
        let lines = there::warnings(room, &change, true)?;
        return Ok(shown(ControlReply::Warns { lines }));
    }
    if let (ControlKind::Tries, Request::ChangeNets { change, password }) = (kind, &change) {
        guard::check_password(&room.hub, password.clone()).await?;
        let (reply, after) = trial::begin(house, &room.hub, change, None).await?;
        return Ok((Reply::Control(reply), after));
    }
    let (answer, after) = again(house, room, change, by).await?;
    let answer = Box::new(answer);
    Ok((Reply::Control(ControlReply::Done { answer }), after))
}

/// Takes out what must not travel. The other machine gets only what can check it.
async fn seal(
    mut change: Request,
    room: Option<String>,
    sure: bool,
) -> Result<Errand, DaemonError> {
    let (password, pin) = change.take_secrets();
    let store = async |kind: Kind, secret: Option<Secret>| match secret {
        Some(secret) => blocking(move || kind.store(&secret)).await.map(Some),
        None => Ok(None),
    };
    let sealed = Sealed {
        password: store(Kind::Password, password).await?,
        pin: store(Kind::Pin, pin).await?,
    };
    Ok(Errand {
        change,
        room,
        sure,
        sealed,
    })
}

/// Lets one other machine into a room of this one. The Human shows its password here,
/// so the machine does not have to see it.
async fn invite_there(
    into: &Room,
    name: Label,
    password: Secret,
) -> Result<PeerControl, DaemonError> {
    let hub = &into.hub;
    if !hub.with(|active| Ok::<_, DaemonError>(active.engine.is_owners()))? {
        let (_, room) = hub.room().ok_or(DaemonError::NoRoom)?;
        return Err(ControlError::NotYourRoom(room.to_string()).into());
    }
    let typed = guard::compare(hub, password).await?;
    let Reply::Invited { code, .. } = invite::issue(into, None).await? else {
        return Err(NetError::Incompatible.into());
    };
    Ok(PeerControl::Bring {
        invitation: code,
        name,
        verifier: typed.verifier,
    })
}
