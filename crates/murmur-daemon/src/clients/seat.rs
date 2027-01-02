//! What a local client has shown, in the room that it is with.

use std::sync::Arc;

use murmur_client::{Stream, process_of};
use murmur_proto::{
    ControlAsk, LogAsk, LoginAsk, LoginReply, Needs, Request, RouteAsk, Secret, TaskAsk,
};
use tokio::sync::OwnedSemaphorePermit;

use crate::{
    DaemonError,
    guard::{self, Shown, Unlocked},
    house::House,
    hub::Hub,
    lines::Lines,
    log::{self, events},
    login::{self, Compared, LoginError, Seat as Login, Typed},
    own::password,
    page,
};

/// What is known about the client.
pub(crate) struct By {
    /// It showed the pass of this machine's page.
    pub(crate) is_page: bool,
    /// It showed the PIN, or is the page. In a room without a PIN: the Human is logged in
    /// there. Else see `Author::Somebody`.
    pub(crate) is_proven: bool,
    /// It showed the PIN itself. The page alone is open to whoever holds the phone.
    pub(crate) gave_pin: bool,
    /// That PIN, to show it to another machine. See `human`.
    pub(crate) pin: Option<Secret>,
    /// The Human is logged in where it is. Never the page.
    pub(crate) is_in: bool,
    /// It is a Claude, or below one.
    pub(crate) is_agent: bool,
    /// See `Asked`.
    pub(crate) reads: u16,
    /// What its handler says about a password in the request.
    pub(crate) compared: Compared,
}

pub(crate) struct Visitor {
    pub(super) lines: Lines,
    pub(super) seat: Seat,
    /// It said which room it means.
    pub(super) chose: bool,
    /// Its place among those served at once.
    _place: OwnedSemaphorePermit,
}

impl Visitor {
    pub(crate) fn new(stream: Stream, place: OwnedSemaphorePermit) -> Self {
        let login = Login::new(process_of(&stream));
        Self {
            lines: Lines::new(stream),
            seat: Seat {
                login,
                unlocked: Unlocked::No,
                pin: None,
                is_page: false,
                log: log::Opened::default(),
            },
            chose: false,
            _place: place,
        }
    }
}

pub(crate) struct Seat {
    pub(super) login: Login,
    unlocked: Unlocked,
    pin: Option<Secret>,
    /// It showed the pass of this machine's page, whichever room it is with now.
    is_page: bool,
    /// The password was typed here to read the log of murmur.
    log: log::Opened,
}

impl Seat {
    /// Opens the log of murmur on this connection, or closes it again. An agent has its own
    /// way to read it, and never this one.
    pub(super) async fn use_log(&mut self, house: &House, ask: LogAsk) -> Result<(), DaemonError> {
        self.log.close();
        if let LogAsk::Open { password } = ask {
            if !self.is_page && self.login.is_agent(house) {
                return Err(LoginError::Agent.into());
            }
            password::typed_for_login(house, password).await?;
            self.log.open();
        }
        Ok(())
    }

    /// What it has shown for a room counts for no other one.
    pub(super) fn lock(&mut self) {
        self.unlocked = Unlocked::No;
        self.pin = None;
        self.login.forget_typed();
    }

    /// With the PIN of the room, the password of murmur, or the pass of the page.
    pub(super) async fn unlock(
        &mut self,
        house: &House,
        hub: &Hub,
        typed: Secret,
    ) -> Result<(), DaemonError> {
        self.lock();
        let page = page::home(house);
        if let Some(pass) = typed.0.strip_prefix(murmur_web::CLOSED)
            && page.web.issued(&Secret(pass.to_owned()))
        {
            self.is_page = true;
            return Ok(());
        }
        self.is_page |= page.web.issued(&typed);
        match guard::unlock_client(house, hub, &page, typed.clone()).await? {
            Shown::Page { is_here: true } => self.unlocked = Unlocked::Page,
            Shown::Page { is_here: false } => {}
            Shown::Password(typed) => {
                login::typed(house, hub, &mut self.login, Typed::Password(typed))?;
            }
            Shown::Pin(stored) => {
                if stored.1.is_some() {
                    // The page is no place where the Human logs in.
                    if !self.is_page {
                        let was = Typed::Pin(stored.clone(), typed.clone());
                        login::typed(house, hub, &mut self.login, was)?;
                    }
                    self.pin = Some(typed);
                }
                self.unlocked = Unlocked::With(stored);
            }
        }
        Ok(())
    }

    /// The requests that are about the place of the client itself.
    pub(super) async fn log_in(
        &mut self,
        house: &Arc<House>,
        ask: LoginAsk,
    ) -> Result<LoginReply, DaemonError> {
        let what = events::Login::of(&ask);
        let done = match self.is_page {
            true => login::page::ask(house, &mut self.login, ask).await,
            false => login::ask(house, &mut self.login, ask).await,
        };
        events::login(house, what, self.is_page, &done);
        done
    }

    /// After a request that was carried out. The page is no place where the Human logs in.
    pub(super) fn enter(&mut self, house: &House, compared: &Compared) -> Result<(), DaemonError> {
        match self.is_page {
            true => Ok(()),
            false => compared.enter(house, &mut self.login),
        }
    }

    /// Whether it may ask for this.
    pub(super) fn check(
        &mut self,
        house: &House,
        hub: &Hub,
        request: &Request,
    ) -> Result<(), DaemonError> {
        if self.log.allows(request) {
            return Ok(());
        }
        // The Human signed in there, which counts as a login in every room.
        if self.is_page {
            if login::page::check(house, hub, &mut self.login, request)? {
                return Ok(());
            }
        } else {
            if login::check(house, hub, &mut self.login, request)? {
                return Ok(());
            }
            if !guard::gave_pin(hub, &self.unlocked)
                && let Some((stored, typed)) = login::remembered(house, hub, &mut self.login)
            {
                self.unlocked = Unlocked::With(stored);
                self.pin = Some(typed);
            }
        }
        guard::check(hub, &self.unlocked, request)
    }

    pub(super) fn by(&mut self, house: &House, hub: &Hub, request: &Request, reads: u16) -> By {
        // On some systems it takes a moment to see where a client sits, and hooks come often.
        let looks = self.login.is_known() || needs_author(request);
        let is_shown = guard::is_proven(hub, &self.unlocked);
        By {
            is_page: self.is_page,
            is_proven: is_shown || (looks && login::is_proven(house, hub, &mut self.login)),
            gave_pin: guard::gave_pin(hub, &self.unlocked),
            pin: self.pin.clone(),
            is_in: looks && !self.is_page && self.login.is_in(house),
            is_agent: looks && self.login.is_agent(house),
            reads,
            compared: Compared::default(),
        }
    }
}

/// Whether it matters for this request that the Human asks.
fn needs_author(request: &Request) -> bool {
    let is_open = request.rule().needs == Needs::Nothing;
    let is_asked = matches!(
        request,
        Request::Room(_)
            | Request::Change(_)
            | Request::Context(_)
            | Request::Login(_)
            // Only the Human makes the router start, and reads what they wrote to it.
            | Request::Route(
                RouteAsk::Find { .. } | RouteAsk::Chat { .. } | RouteAsk::Places { .. }
            )
            | Request::Backup(_)
            // What others share is only for the Human.
            | Request::Share(_)
            | Request::People(_)
            // It has what other people ask for.
            | Request::Inbox
            // It acts in the windows of another machine.
            | Request::Control(ControlAsk::Press { .. })
            // To check less needs the Human.
            | Request::Task(TaskAsk::Levels { .. })
    );
    !is_open || is_asked
}
