//! A task that was created for an agent is then given to it.

use murmur_core::Address;
use murmur_proto::{Request, Sender, TaskAct, TaskAsk};

use crate::{action::Action, app::App};

impl App {
    pub(super) fn give_new(&mut self, room: Option<String>, key: String, to: Address) {
        let act = TaskAct::Give {
            task: key.clone(),
            to: to.clone(),
            note: String::new(),
        };
        let ask = TaskAsk::Act {
            from: Sender::User,
            act,
            sure: false,
        };
        let room = room.unwrap_or_else(|| self.here());
        self.act_in(&room, Action::GiveNew { key, to }, Request::Task(ask));
    }
}
