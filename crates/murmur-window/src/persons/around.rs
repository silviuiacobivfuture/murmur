//! People on the same net who share no room with this Human: what is known of them, and
//! what the Human does.

use std::time::{Duration, Instant};

use murmur_proto::{
    AroundAsk, AroundReply, Failure, NetPerson, PeopleAsk, PeopleReply, Reply, Request,
};

use super::{Meeting, Read};
use crate::{action::Action, app::App, overlays::Overlay};

/// A failed look is not repeated at once, and an open request is looked after this often.
const AGAIN: Duration = Duration::from_secs(5);

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Near {
    /// The name that others see, or none.
    FindMe(Option<String>),
    ShowRoom(bool),
    /// The room.
    Join(String),
    /// The person.
    Agent(String),
    /// Proves who decides, right before it is done.
    Password,
    /// Who asked, and the room that this machine enters by it.
    Yes(String, Option<String>),
    /// Who asked, and whether they are blocked now.
    No(String, bool),
    /// The room.
    Enter(String),
    Back,
    Unblock,
}

impl Near {
    pub fn failed(&self) -> String {
        match self {
            Self::FindMe(_) | Self::ShowRoom(_) => "What others see did not change".into(),
            Self::Join(room) => format!("The owner of {room} did not get your request"),
            Self::Agent(who) => format!("{who} did not get your request"),
            Self::Password => "Nothing was sent".into(),
            Self::Yes(who, _) => format!("{who} did not get your yes"),
            Self::No(who, _) => format!("{who} did not get your answer"),
            Self::Enter(room) => format!("This machine did not enter the room {room}"),
            Self::Back => "The request is still there".into(),
            Self::Unblock => "They are still blocked".into(),
        }
    }

    pub fn succeeded(&self) -> String {
        match self {
            Self::FindMe(Some(name)) => format!("Others on your net can see the name {name} now"),
            Self::FindMe(None) => "Others on your net do not see your name any more".into(),
            Self::ShowRoom(true) => "Others on your net can see this room now".into(),
            Self::ShowRoom(false) => "Others on your net do not see this room any more".into(),
            Self::Join(room) => {
                format!("You asked to join {room}. The owner has 7 days to answer")
            }
            Self::Agent(who) => format!("You asked {who} for an agent. They have 1 day to answer"),
            Self::Password => String::new(),
            Self::Yes(_, Some(room)) => {
                format!("This machine is in the room {room} now. Choose the agent in the Inbox")
            }
            Self::Yes(who, None) => format!("{who} can enter this room now, for 1 day"),
            Self::No(who, true) => format!("You said no to {who}, and get no more requests"),
            Self::No(who, false) => format!("You said no to {who}"),
            Self::Enter(room) => format!("This machine is in the room {room} now"),
            Self::Back => "The request is gone".into(),
            Self::Unblock => "They can ask you again".into(),
        }
    }
}

impl From<Near> for Action {
    fn from(near: Near) -> Self {
        Meeting::Near(near).into()
    }
}

pub fn request(ask: AroundAsk) -> Request {
    Request::People(PeopleAsk::Around(ask))
}

#[derive(Default)]
pub struct Nearby {
    /// `AroundReply::Mine`, of this room.
    mine: Option<(String, AroundReply)>,
    /// Who is there, and how many computers showed nothing. `None` before a look.
    pub found: Option<(Vec<NetPerson>, usize)>,
    pub failure: Option<Failure>,
    pub is_looking: bool,
    is_fresh: bool,
    is_asked: bool,
    at: Option<Instant>,
}

impl Nearby {
    pub fn stale(&mut self) {
        self.is_fresh = false;
    }

    pub fn mine(&self, room: &str) -> Option<&AroundReply> {
        let (of, mine) = self.mine.as_ref()?;
        (of == room).then_some(mine)
    }

    pub(super) fn came(&mut self, room: String, result: Result<Reply, Failure>) {
        match result {
            Ok(Reply::People(PeopleReply::Around(AroundReply::Found { people, silent }))) => {
                (self.found, self.failure) = (Some((people, silent)), None);
                self.is_looking = false;
            }
            Ok(Reply::People(PeopleReply::Around(mine @ AroundReply::Mine { .. }))) => {
                (self.mine, self.is_asked) = (Some((room, mine)), false);
            }
            Ok(_) => {}
            // What was known stays.
            Err(failure) => {
                (self.failure, self.is_fresh) = (Some(failure), false);
                (self.is_looking, self.is_asked) = (false, false);
            }
        }
    }
}

impl App {
    /// Asks for the settings and the requests, while they are looked at.
    pub(crate) fn want_near(&mut self) {
        let room = self.here();
        let near = &mut self.persons.near;
        let is_other = near.mine(&room).is_none();
        let waits = match near.mine(&room) {
            Some(AroundReply::Mine { asked, .. }) => asked.iter().any(|one| one.state.is_open()),
            _ => false,
        };
        let is_early = near.at.is_some_and(|at| at.elapsed() < AGAIN);
        let is_known = near.is_fresh && !is_other && (!waits || is_early);
        let has_failed = near.failure.is_some() && is_early;
        if is_known || near.is_asked || has_failed || !self.model.is_online() {
            return;
        }
        if let Some(id) = self.link.ask_in(None, request(AroundAsk::Mine)) {
            (near.is_fresh, near.is_asked, near.at) = (true, true, Some(Instant::now()));
            self.persons.reads.insert(id, Read::Near(room));
        }
    }

    pub(crate) fn look_around(&mut self) {
        let room = self.here();
        if let Some(id) = self.link.ask_in(None, request(AroundAsk::Look)) {
            let near = &mut self.persons.near;
            (near.is_looking, near.failure) = (true, None);
            self.persons.reads.insert(id, Read::Near(room));
        }
    }

    pub(crate) fn act_near(&mut self, near: Near, ask: AroundAsk) {
        self.act(near.into(), request(ask));
    }

    /// Returns the failure if it still has to be shown.
    pub(crate) fn near_refused(&mut self, failure: Failure) -> Option<Failure> {
        if let Some(Overlay::Around(sheet)) = &mut self.overlay {
            sheet.refused(failure);
            return None;
        }
        Some(failure)
    }

    /// Returns whether it is to be said that it was done.
    pub(crate) fn near_done(&mut self, near: &Near) -> bool {
        self.persons.near.stale();
        if *near == Near::Password {
            crate::overlays::around::proved(self);
            return false;
        }
        if !matches!(near, Near::Back | Near::Unblock) {
            let is_it = |open: &mut Overlay| matches!(open, Overlay::Around(_));
            self.overlay.take_if(is_it);
        }
        true
    }
}
