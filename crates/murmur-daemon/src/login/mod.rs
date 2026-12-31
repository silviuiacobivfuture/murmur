//! Logging in: the Human shows once after the computer starts that they sit here.
//!
//! It counts for one place, which is a terminal or the window, and never for all programs
//! of the user. An agent runs commands too, and would be the Human then. Which terminal a
//! client is in says `murmur_client::place`. The window holds a key that only it knows.
//!
//! `check` is the one place that decides whether a login is enough for a request. The PIN
//! of a room comes after it, see `guard`.

mod boot;
mod kept;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Instant,
};

use murmur_client::place::Place;
use murmur_proto::{LoginAsk, LoginReply, Needs, Request, Secret, Status};
use tokio::task::block_in_place;

use self::kept::Kept;
pub use self::kept::LoginError;
use crate::{
    DaemonError,
    clients::By,
    guard::{self, StoredPin},
    house::House,
    hub::{Hub, lock},
    own::{self, password},
};

/// Says where a client sits, by the number of its process. Tests have their own.
pub type FindPlace = Arc<dyn Fn(u32) -> Place + Send + Sync>;

pub(crate) struct Logins {
    find: Option<FindPlace>,
    kept: Mutex<Option<Kept>>,
    /// The PIN that was typed in a place, for one room. Only in memory.
    pins: Mutex<HashMap<(String, [u8; 16]), Pin>>,
}

struct Pin {
    stored: StoredPin,
    typed: Secret,
    used: Instant,
}

/// What is known about one connection.
#[derive(Default)]
pub(crate) struct Seat {
    process: Option<u32>,
    /// Looked for once it is needed, since most requests need none.
    place: Option<Place>,
    /// It showed the key of a window.
    window: Option<String>,
    /// The password was typed on it, or the PIN while the Human was logged in elsewhere.
    is_in: bool,
    /// The password was typed, for one request that wants it each time.
    typed: bool,
}

impl Seat {
    pub(crate) fn new(process: Option<u32>) -> Self {
        Self {
            process,
            ..Self::default()
        }
    }

    /// What was typed for one room and request counts for no other one.
    pub(crate) fn forget_typed(&mut self) {
        self.typed = false;
    }

    /// Whether it costs nothing to say where the client is.
    pub(crate) fn is_known(&self) -> bool {
        self.place.is_some() || self.window.is_some()
    }

    fn place(&mut self, house: &House) -> Place {
        if let Some(place) = &self.place {
            return place.clone();
        }
        let place = match (&house.login.find, self.process) {
            (Some(find), process) => find(process.unwrap_or_default()),
            (None, Some(process)) => {
                let claudes = murmur_client::instances::notes(&house.socket);
                let claudes: Vec<_> = claudes.into_iter().map(|(pid, _)| pid).collect();
                block_in_place(|| murmur_client::place::of(process, &claudes))
            }
            (None, None) => Place::Nowhere,
        };
        self.place = Some(place.clone());
        place
    }

    /// Under what a login is kept. `None` where only this connection counts.
    fn name(&mut self, house: &House) -> Option<String> {
        match (self.place(house), &self.window) {
            (Place::Agent, _) => None,
            (_, Some(window)) => Some(format!("window {window}")),
            (Place::Terminal(first), None) => Some(format!("terminal {first}")),
            (Place::Nowhere, None) => None,
        }
    }

    pub(crate) fn is_agent(&mut self, house: &House) -> bool {
        self.place(house) == Place::Agent
    }

    pub(crate) fn is_in(&mut self, house: &House) -> bool {
        if self.is_agent(house) {
            return false;
        }
        self.is_in
            || self
                .name(house)
                .is_some_and(|name| house.login.knows(house, &name))
    }

    /// The password was right, or a PIN while the Human is logged in elsewhere.
    fn enter(&mut self, house: &House) -> Result<(), DaemonError> {
        self.is_in = true;
        match self.name(house) {
            Some(name) => house.login.note(house, name),
            None => Ok(()),
        }
    }
}

impl Logins {
    pub(crate) fn new(find: Option<FindPlace>) -> Self {
        Self {
            find,
            kept: Mutex::default(),
            pins: Mutex::default(),
        }
    }

    fn with<T>(
        &self,
        house: &House,
        action: impl FnOnce(&mut Kept) -> T,
    ) -> Result<T, DaemonError> {
        let mut kept = lock(&self.kept);
        let kept = match &mut *kept {
            Some(kept) => kept,
            none => none.insert(kept::load(house)?),
        };
        let before = kept.clone();
        let done = action(kept);
        if *kept != before {
            kept::save(house, kept)?;
        }
        Ok(done)
    }

    fn knows(&self, house: &House, name: &str) -> bool {
        self.with(house, |kept| kept.uses(name)).unwrap_or(false)
    }

    /// Whether the Human is logged in at any place of this machine.
    fn is_anywhere(&self, house: &House) -> bool {
        self.with(house, Kept::is_any).unwrap_or(false)
    }

    fn note(&self, house: &House, name: String) -> Result<(), DaemonError> {
        self.with(house, |kept| kept.note(name))
    }

    /// Before the group is another one, since the one of before keeps the logins.
    pub(crate) fn load(&self, house: &House) -> Result<(), DaemonError> {
        self.with(house, |_| ())
    }

    /// The group is another one now, and holds nothing about logins yet.
    pub(crate) fn save(&self, house: &House) -> Result<(), DaemonError> {
        match &*lock(&self.kept) {
            Some(kept) => kept::save(house, kept),
            None => Ok(()),
        }
    }

    fn end(&self, house: &House, name: Option<&str>) -> Result<(), DaemonError> {
        lock(&self.pins).retain(|(place, _), _| name.is_some_and(|name| place != name));
        self.with(house, |kept| kept.end(name))
    }
}

/// Fails if the login is not enough for a request. Returns whether the password was typed
/// for it, so that the PIN of the room is no question any more.
pub(crate) fn check(
    house: &House,
    hub: &Hub,
    seat: &mut Seat,
    request: &Request,
) -> Result<bool, DaemonError> {
    let rule = request.rule();
    let has_password = house.own.group().is_some();
    let needs = match (rule.needs, request) {
        // The password of murmur protects it, and nobody typed that.
        (Needs::Proof, Request::CreateRoom { password: None, .. }) if has_password => Needs::Login,
        // Its handler leaves a question to the Human.
        (Needs::Human, Request::EnableAgent { .. }) => return Ok(false),
        // It is checked with the password that came along.
        (
            Needs::Login,
            Request::Invite {
                password: Some(_), ..
            },
        ) if !seat.is_agent(house) => return Ok(false),
        (needs, _) => needs,
    };
    match needs {
        Needs::Nothing => return Ok(false),
        // An agent does not know what has to be in it. But murmur never asks for that in a
        // Claude, and an agent must not choose the first one.
        Needs::Proof if rule.manages && in_use(house) && seat.is_agent(house) => {
            return Err(LoginError::Agent.into());
        }
        Needs::Proof => return Ok(false),
        // Before the first room there is nothing to protect.
        _ if !hub.is_in_room() => return Ok(false),
        _ => {}
    }
    if seat.is_agent(house) {
        return Err(LoginError::Agent.into());
    }
    if !has_password {
        return Err(LoginError::NoPassword.into());
    }
    let is_way_out = matches!(request, Request::Leave);
    if (needs == Needs::Password || is_way_out) && std::mem::take(&mut seat.typed) {
        return Ok(true);
    }
    match (seat.is_in(house), needs) {
        (false, _) => Err(LoginError::Needed.into()),
        (true, Needs::Password) => Err(LoginError::Password.into()),
        (true, _) => Ok(false),
    }
}

/// Whether somebody uses murmur on this machine already.
fn in_use(house: &House) -> bool {
    house.own.group().is_some() || house.rooms().iter().any(|room| room.hub.is_in_room())
}

/// A client typed something for a room: its PIN, or the password of murmur. `has_pin` says
/// that it was the PIN, and `None` that the room has none.
pub(crate) fn typed(
    house: &House,
    hub: &Hub,
    seat: &mut Seat,
    was: Typed,
) -> Result<(), DaemonError> {
    if seat.is_agent(house) {
        return Err(LoginError::Agent.into());
    }
    match was {
        Typed::Password => {
            seat.enter(house)?;
            seat.typed = true;
        }
        // The short way, while the Human is logged in at another place.
        Typed::Pin(stored, typed) => {
            if !seat.is_in(house) && house.login.is_anywhere(house) {
                seat.enter(house)?;
            }
            if let (Some(place), Some(room)) = (seat.name(house), hub.room_id()) {
                let pin = Pin {
                    stored,
                    typed,
                    used: Instant::now(),
                };
                lock(&house.login.pins).insert((place, room), pin);
            }
        }
    }
    Ok(())
}

pub(crate) enum Typed {
    Password,
    Pin(StoredPin, Secret),
}

/// The PIN that was typed in this place a short time ago.
pub(crate) fn remembered(house: &House, hub: &Hub, seat: &mut Seat) -> Option<(StoredPin, Secret)> {
    let room = hub.room_id()?;
    let place = seat.is_in(house).then(|| seat.name(house))??;
    let mut pins = lock(&house.login.pins);
    pins.retain(|_, pin| pin.used.elapsed() < house.timing.pin_kept);
    let pin = pins.get_mut(&(place, room))?;
    pin.used = Instant::now();
    Some((pin.stored.clone(), pin.typed.clone()))
}

/// The requests that are about the place of the client itself.
pub(crate) async fn ask(
    house: &Arc<House>,
    seat: &mut Seat,
    ask: LoginAsk,
) -> Result<LoginReply, DaemonError> {
    match ask {
        LoginAsk::In { password, once } => {
            if seat.is_agent(house) {
                return Err(LoginError::Agent.into());
            }
            password::typed_for_login(house, password).await?;
            match once {
                true => seat.is_in = true,
                false => seat.enter(house)?,
            }
            seat.typed = true;
        }
        LoginAsk::Out { everywhere } => {
            let name = seat.name(house);
            seat.is_in = false;
            seat.typed = false;
            // An agent may end it, and can begin none.
            if everywhere || name.is_some() {
                house
                    .login
                    .end(house, name.as_deref().filter(|_| !everywhere))?;
            }
        }
        LoginAsk::Key => {
            if seat.is_agent(house) {
                return Err(LoginError::Agent.into());
            }
            if !seat.is_in(house) {
                return Err(LoginError::Needed.into());
            }
            let key = crate::house::hex(&crate::profile::random::<32>()?);
            seat.window = Some(mark(&key));
            seat.enter(house)?;
            return Ok(LoginReply::Key { key: Secret(key) });
        }
        LoginAsk::Show => {}
        // Whether it still counts is in the answer.
        LoginAsk::Use { key } => seat.window = Some(mark(&key.0)),
        // `own` answers all others.
        _ => return Err(murmur_engine::EngineError::Internal.into()),
    }
    house.first().hub.changed();
    Ok(LoginReply::State(info(house, seat)))
}

fn mark(key: &str) -> String {
    blake3::hash(key.as_bytes()).to_string()
}

pub(crate) fn info(house: &House, seat: &mut Seat) -> murmur_proto::LoginInfo {
    murmur_proto::LoginInfo {
        logged_in: seat.is_in(house),
        is_agent: seat.is_agent(house),
        ..own::info(house)
    }
}

/// Adds to a status whether the client is logged in, if that is known.
pub(crate) fn seen(mut status: Status, by: &By) -> Status {
    if let Some(login) = &mut status.login {
        (login.logged_in, login.is_agent) = (by.is_in, by.is_agent);
    }
    status
}

/// Somebody typed the password for something else, so they are logged in as well.
pub(crate) fn came_with(house: &House, seat: &mut Seat, request: &Request) -> bool {
    let has_it = match request {
        Request::CreateRoom { password, .. } => password.is_some(),
        Request::Join { .. } | Request::ChangePassword { .. } | Request::ResetPin { .. } => true,
        Request::SetPin { password, .. } | Request::Invite { password, .. } => password.is_some(),
        Request::Login(ask) => matches!(
            ask,
            LoginAsk::Join { .. } | LoginAsk::Enter { .. } | LoginAsk::Remove { .. }
        ),
        _ => false,
    };
    has_it && !seat.is_agent(house)
}

/// See `came_with`. After the request, which checked it.
pub(crate) fn is_right(house: &House, seat: &mut Seat) -> Result<(), DaemonError> {
    match house.own.group().is_some() {
        true => seat.enter(house),
        false => Ok(()),
    }
}

/// Whether the login alone shows the Human in this room, which it does without a PIN.
pub(crate) fn is_proven(house: &House, hub: &Hub, seat: &mut Seat) -> bool {
    let pin = hub.with(|active| guard::stored_pin(&active.engine));
    pin.is_ok_and(|(_, pin)| pin.is_none()) && seat.is_in(house)
}
