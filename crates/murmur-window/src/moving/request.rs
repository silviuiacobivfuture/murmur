//! What is asked of the daemon to move an agent, and what comes of it.

use murmur_core::{Address, Label, MachineId};
use murmur_proto::{
    ArrangeAsk, ControlAsk, ControlReply, Failure, LoginAsk, LoginReply, MachineInfo, Reply,
    Request, RoomInfo, RoomState, RoomThere, Secret, WaitingChange,
};

use crate::{action::Action, app::App, kit::Undo, manage::Taken, model, names, overlays::Overlay};

/// For what is told about a move.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Move {
    title: String,
    /// The name of the room it goes to.
    to: String,
    machine: Label,
    /// How it comes back. `None` if this was the way back.
    back: Option<Back>,
    /// It had a role or a project, which do not come back.
    had: bool,
}

/// The way back to the room where an agent was.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Back {
    title: String,
    name: Label,
    machine: MachineId,
    /// The ID of the room it is in now.
    room: String,
    /// The ID and the name of the room it was in.
    from: (String, String),
    had: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Moved {
    Go(Box<Move>),
    /// A move that waited does not happen.
    TakeBack(String),
    /// Looks for the rooms that only other machines of the Human serve.
    Look,
    /// This machine gets into a room first.
    Enter {
        room: String,
        name: Label,
    },
}

impl From<Moved> for Action {
    fn from(moved: Moved) -> Self {
        Self::Move(moved)
    }
}

impl Moved {
    pub fn failed(&self) -> String {
        match self {
            Self::Go(it) => format!("{} was not moved", it.title),
            Self::TakeBack(title) => format!("The move of {title} was not taken back"),
            Self::Look => "Your other rooms are not known".into(),
            Self::Enter { name, .. } => format!("This machine did not come into {name}"),
        }
    }

    pub fn succeeded(&self, reply: &Reply) -> String {
        match (self, reply) {
            (Self::Go(it), Reply::Control(ControlReply::Waits { .. })) => {
                format!(
                    "{} moves to {} when {} is back",
                    it.title, it.to, it.machine
                )
            }
            (Self::Go(it), _) => {
                let lost = match it.had {
                    true => ". Its roles and project did not come back",
                    false => "",
                };
                format!("{} is in {} now{lost}", it.title, it.to)
            }
            (Self::TakeBack(title), _) => format!("{title} stays here"),
            (Self::Look, _) => String::new(),
            (Self::Enter { name, .. }, _) => format!("This machine is in {name} now"),
        }
    }
}

/// For the machine that has the agent.
fn request(
    (machine, is_this): (&Label, bool),
    agent: &Label,
    to: &str,
    password: Option<Secret>,
) -> Request {
    let change = Request::Arrange(ArrangeAsk::MoveAgent {
        agent: agent.clone(),
        to: to.to_owned(),
    });
    match is_this {
        true => change,
        false => Request::Control(ControlAsk::Do {
            machine: machine.clone(),
            room: None,
            change: Box::new(change),
            sure: false,
            password,
        }),
    }
}

impl App {
    /// Moves an agent of the shown room, after the yes.
    pub(crate) fn move_agent(&mut self, who: &Address, room: &RoomInfo, password: Option<Secret>) {
        self.move_to(who, (room.id.clone(), room.name.clone()), password);
    }

    fn move_to(&mut self, who: &Address, (to, name): (String, Label), password: Option<Secret>) {
        let Some((machine, agent)) = self.model.agent(who) else {
            return;
        };
        let work = self.model.work_of(who);
        let had = work.is_some_and(|work| !work.roles.is_empty() || work.project.is_some());
        let here = self.here();
        let title = model::title(agent);
        let back = Back {
            title: title.clone(),
            name: agent.name.clone(),
            machine: machine.id,
            room: to.clone(),
            from: (here.clone(), self.room_called(&here)),
            had,
        };
        let action = Move {
            title,
            to: name.to_string(),
            machine: machine.name.clone(),
            back: Some(back),
            had: false,
        };
        let request = request((&machine.name, machine.is_this), &agent.name, &to, password);
        self.act(Moved::Go(Box::new(action)).into(), request);
    }

    pub(crate) fn look_further(&mut self) {
        self.act(Moved::Look.into(), Request::Login(LoginAsk::Rooms));
    }

    /// If nobody of the room is on, murmur tries it for 24 hours, and the agent stays.
    pub(crate) fn enter_first(&mut self, room: &RoomInfo, password: Secret) {
        let id = &room.id;
        let bytes =
            (0..id.len() / 2).map(|at| u8::from_str_radix(id.get(2 * at..2 * at + 2)?, 16).ok());
        let Some(Ok(bytes)) = bytes.collect::<Option<Vec<_>>>().map(TryInto::try_into) else {
            return;
        };
        let rooms = vec![bytes];
        let entering = Moved::Enter {
            room: id.clone(),
            name: room.name.clone(),
        };
        let ask = LoginAsk::Enter { rooms, password };
        self.act(entering.into(), Request::Login(ask));
    }

    /// The machine is in, or not yet. Returns whether to say so.
    fn entered(&mut self, room: String, name: Label, rooms: Vec<RoomThere>) -> bool {
        // Whoever closed the sheet in the meantime did not say yes to the move.
        let Some(Overlay::Move(sheet)) = &mut self.overlay else {
            let mut all = rooms.iter();
            return all.any(|one| one.name == name && one.state == RoomState::Here);
        };
        if let Some(who) = sheet.entered(&room, rooms) {
            self.move_to(&who, (room, name), None);
        }
        false
    }

    /// It can have another name there, and so can its machine.
    pub(crate) fn move_back(&mut self, back: Back) {
        let room = self.rooms().iter().find(|room| room.id == back.room);
        let members = room.into_iter().flat_map(|room| &room.members);
        // The Human may have opened the room meanwhile.
        let shown = self.model.status.iter().flat_map(|status| &status.machines);
        let shown = shown.filter(|_| self.is_here(&back.room));
        let there = members
            .map(|one| {
                let agents = one.agents.iter();
                let agents = agents.map(|agent| (agent.name.clone(), agent.title.clone()));
                (one.id, one.name.clone(), one.is_this, agents.collect())
            })
            .chain(shown.map(|one: &MachineInfo| {
                let agents = one.agents.iter();
                let agents =
                    agents.map(|agent| (names::address(one, agent).agent, model::title(agent)));
                (
                    one.id,
                    one.name.clone(),
                    one.is_this,
                    agents.collect::<Vec<_>>(),
                )
            }));
        let found = { there }.find(|(id, ..)| *id == back.machine);
        let Some((_, machine, is_this, agents)) = found else {
            let to = self.room_called(&back.room);
            let failure = Failure {
                code: "window.move".into(),
                message: format!("{to} does not show it yet"),
                why: "its machine told nothing new since the move".into(),
                fix: format!("open {to} and move it from there"),
            };
            let title = format!("{} did not move back", back.title);
            return self.notices.problem(title, failure);
        };
        let same = agents.iter().find(|(name, _)| *name == back.name);
        let same = same.or(agents.iter().find(|(_, title)| *title == back.title));
        let name = same.map_or(&back.name, |(name, _)| name);
        let request = request((&machine, is_this), name, &back.from.0, None);
        let action = Move {
            title: back.title,
            to: back.from.1,
            machine,
            back: None,
            had: back.had,
        };
        self.act_in(&back.room, Moved::Go(Box::new(action)).into(), request);
    }

    /// Asks again for a move that waits, because its machine did not do it or the PIN is
    /// needed once more.
    pub(crate) fn move_waiting(&mut self, title: String, to: String, waiting: &WaitingChange) {
        let action = Move {
            title,
            to,
            machine: waiting.machine.clone(),
            back: None,
            had: false,
        };
        let ask = ControlAsk::Do {
            machine: waiting.machine.clone(),
            room: None,
            change: Box::new(waiting.change.clone()),
            sure: false,
            password: None,
        };
        self.act(Moved::Go(Box::new(action)).into(), Request::Control(ask));
    }

    /// Returns the failure if the sheet does not show it.
    pub(crate) fn move_refused(&mut self, moved: &Moved, failure: Failure) -> Option<Failure> {
        if *moved == Moved::Look {
            if let Some(Overlay::Move(sheet)) = &mut self.overlay {
                sheet.missed_further(&failure);
            }
            return None;
        }
        if matches!(moved, Moved::Go(_) | Moved::Enter { .. })
            && let Some(Overlay::Move(sheet)) = &mut self.overlay
            && sheet.is_waiting()
        {
            sheet.refused(failure);
            return None;
        }
        Some(failure)
    }

    /// Returns whether to say that it worked.
    pub(crate) fn moved(&mut self, moved: Moved, reply: &Reply) -> bool {
        let it = match (moved, reply) {
            (Moved::Go(it), _) => it,
            (Moved::Look, Reply::Login(LoginReply::Rooms { rooms })) => {
                if let Some(Overlay::Move(sheet)) = &mut self.overlay {
                    sheet.learn_further(rooms.clone());
                }
                return false;
            }
            (Moved::Enter { room, name }, Reply::Login(LoginReply::Rooms { rooms })) => {
                return self.entered(room, name, rooms.clone());
            }
            (other, _) => return other != Moved::Look,
        };
        self.overlay
            .take_if(|open| matches!(open, Overlay::Move(sheet) if sheet.is_waiting()));
        if let Reply::Control(ControlReply::Waits { .. }) = reply {
            return true;
        }
        let Some(back) = it.back else { return true };
        let words = format!("{} is in {} now", it.title, it.to);
        self.managing.undo = Some((Undo::new(words), Taken::Agent(back)));
        false
    }
}
