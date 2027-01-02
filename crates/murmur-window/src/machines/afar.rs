//! The settings of a machine, which can be set from each of the others. The machine
//! decides and checks the PIN itself.

use murmur_core::{Label, MachineId};
use murmur_proto::{
    Allowed, Area, ControlAsk, ControlKind, ControlReply, Failure, LocalAsk, LocalCheck,
    MachineSettings, Reply, Request, Secret,
};

use crate::{
    action::Action,
    app::App,
    overlays::{Overlay, ask_first::AskFirst, permit},
};

#[derive(Default)]
pub(crate) struct Afar {
    pub settings: Option<MachineSettings>,
    pub failure: Option<Failure>,
    pub is_busy: bool,
    /// What `murmur doctor` found there.
    pub checks: Option<Vec<LocalCheck>>,
    /// What the program there said last, such as which keys arrive.
    pub said: String,
}

/// A change with the words for it once it is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub machine: Label,
    pub room: Option<String>,
    pub request: Request,
    /// Such as "Notifications changed".
    pub done: &'static str,
}

impl App {
    /// Whether this machine may be set from here.
    pub(crate) fn may_set(&self, id: MachineId) -> bool {
        let is_this = self.model.machine(id).is_some_and(|one| one.is_this);
        let afar = self.gauges(id).map(|known| &known.afar);
        let settings = afar.and_then(|afar| afar.settings.as_ref());
        is_this || settings.is_some_and(|one| one.control == Allowed::Yes)
    }

    /// Has a machine carry out a change. Where nobody allowed it yet, that comes first.
    pub(crate) fn set_there(&mut self, change: Change) {
        self.set_with(change, false, None);
    }

    /// Returns whether it was sent.
    pub(crate) fn set_with(
        &mut self,
        change: Change,
        sure: bool,
        password: Option<Secret>,
    ) -> bool {
        let kind = change.request.control();
        let Some(id) = self.machine_called(&change.machine) else {
            return false;
        };
        if kind != Some(ControlKind::Reads) && !self.may_set(id) {
            permit::open(self, &change.machine, Area::Control);
            return false;
        }
        let ask = ControlAsk::Do {
            machine: change.machine.clone(),
            room: change.room.clone(),
            change: Box::new(change.request.clone()),
            sure,
            password,
        };
        // Only what can be asked about once more is kept, and that has no secrets.
        let may_ask = matches!(kind, Some(ControlKind::Cuts | ControlKind::Tries));
        let is_net = matches!(change.request, Request::ChangeNets { .. });
        let again = (may_ask && !is_net && !sure).then(|| Box::new(change.clone()));
        let action = Action::Afar {
            machine: change.machine,
            done: change.done,
            again,
        };
        self.act(action, Request::Control(ask))
    }

    /// The sheet that asked shows why. Returns the failure if there is none.
    pub(crate) fn afar_refused(&mut self, failure: Failure) -> Option<Failure> {
        match &mut self.overlay {
            Some(Overlay::Afar(sheet)) => sheet.refused(failure),
            Some(Overlay::Accept(sheet)) if sheet.is_afar() => sheet.refused(failure),
            _ => return Some(failure),
        }
        None
    }

    /// Returns whether that is all, so that it is told as done.
    pub(crate) fn set_done(
        &mut self,
        machine: &Label,
        again: Option<Box<Change>>,
        reply: Reply,
    ) -> bool {
        let Some(id) = self.machine_called(machine) else {
            return true;
        };
        self.overlay.take_if(|open| match open {
            Overlay::Afar(sheet) => sheet.is_for(machine),
            Overlay::Accept(sheet) => sheet.is_for(machine),
            _ => false,
        });
        let reply = match reply {
            Reply::Control(reply) => reply,
            _ => {
                self.look_settings(id);
                self.look_ssh(id);
                return true;
            }
        };
        match reply {
            ControlReply::Warns { lines } => {
                if let Some(change) = again {
                    self.ask_about(*change, lines);
                }
                false
            }
            ControlReply::Trying { text, .. } => {
                self.notices.done(text, None);
                false
            }
            ControlReply::Waits { .. } => {
                let words = format!("{machine} is away. It gets this when it is back");
                self.notices.done(words, None);
                false
            }
            ControlReply::Done { answer } => {
                let mut is_begun = false;
                if let Reply::Local(local) = *answer {
                    let afar = &mut self.machines.known.entry(id).or_default().afar;
                    is_begun = local.begun;
                    if !local.checks.is_empty() {
                        afar.checks = Some(local.checks);
                    }
                    afar.said = local.text;
                }
                if !is_begun {
                    self.look_settings(id);
                }
                true
            }
            _ => {
                self.permits_changed(machine);
                true
            }
        }
    }

    fn ask_about(&mut self, change: Change, lines: Vec<String>) {
        let machine = change.machine.clone();
        let (title, yes) = match &change.request {
            Request::Leave => (format!("Take {machine} out of the room?"), "Leave"),
            Request::SetWeb { .. } => ("Turn the web page off?".into(), "Turn off"),
            Request::Local(LocalAsk::Restart) => {
                (format!("Restart murmur on {machine}?"), "Restart")
            }
            Request::Local(LocalAsk::AtLogin { .. }) => (
                format!("Do not start murmur at login on {machine}?"),
                "Turn off",
            ),
            Request::Local(LocalAsk::Repair) => (format!("Repair murmur on {machine}?"), "Repair"),
            Request::Local(LocalAsk::Rollback) => (
                format!("Go back to the version before on {machine}?"),
                "Go back",
            ),
            _ => (format!("Change this on {machine}?"), "Go on"),
        };
        let ask = ControlAsk::Do {
            machine: machine.clone(),
            room: change.room,
            change: Box::new(change.request),
            sure: true,
            password: None,
        };
        let action = Action::Afar {
            machine: machine.clone(),
            done: change.done,
            again: None,
        };
        let sheet = AskFirst {
            effects: Some(("This happens:".into(), lines)),
            on: Some(machine.to_string()),
            ..AskFirst::new(title, yes, action, Request::Control(ask))
        };
        self.overlay = Some(Overlay::AskFirst(Box::new(sheet)));
    }
}
