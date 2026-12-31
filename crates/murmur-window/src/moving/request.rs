//! What is asked of the daemon to move an agent, and what comes of it.

use murmur_core::{Address, Label, MachineId};
use murmur_proto::{
    ArrangeAsk, ControlAsk, ControlReply, Failure, MachineInfo, Reply, Request, RoomInfo, Secret,
    WaitingChange,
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
            room: room.id.clone(),
            from: (here.clone(), self.room_called(&here)),
            had,
        };
        let action = Move {
            title,
            to: room.name.to_string(),
            machine: machine.name.clone(),
            back: Some(back),
            had: false,
        };
        let request = request(
            (&machine.name, machine.is_this),
            &agent.name,
            &room.id,
            password,
        );
        self.act(Moved::Go(Box::new(action)).into(), request);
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
        if let Moved::Go(_) = moved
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
        let Moved::Go(it) = moved else { return true };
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
