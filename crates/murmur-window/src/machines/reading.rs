//! What is asked of the machines, and when. Nothing is, if nobody looks.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use eframe::egui::Context;
use murmur_core::MachineId;
use murmur_proto::{
    ControlAsk, DiskAsk, Failure, MachineAsk, MachineInfo, MachineTopic, Request, SshAsk,
};

use super::{Gauges, Machines};
use crate::{
    app::{App, View},
    control::{LOCKED, NEEDS_LOGIN},
};

/// Between two questions for new values: on the page of a machine, and in the list.
const PAUSE: Duration = Duration::from_millis(2_100);
const LIST: Duration = Duration::from_secs(5);
const WARNINGS: Duration = Duration::from_secs(60);
const SCAN: Duration = Duration::from_millis(1_500);
const AFTER_FAILURE: Duration = Duration::from_secs(8);
/// Then somebody may have left a window without a PIN open.
const ALONE: Duration = Duration::from_secs(600);
const LEVELS: u8 = 2;

/// Asking again changes nothing until the machine or the room does.
const LASTING: [&str; 6] = [
    "work.pin_needed",
    "machine.pin_needed",
    "machine.outdated",
    "machine.not_yours",
    LOCKED,
    NEEDS_LOGIN[0],
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Asked {
    Specs,
    Live,
    History,
    Warnings,
    Disk,
    Ssh,
    Settings,
}

impl Asked {
    /// Those that follow one another.
    fn is_gauge(self) -> bool {
        !matches!(self, Self::Disk | Self::Ssh | Self::Settings)
    }
}

fn sign(app: &App, machine: &MachineInfo) -> String {
    let version = machine.facts.as_ref().map(|facts| &facts.version);
    let has_pin = app.model.status.as_ref().is_some_and(|one| one.pin_set);
    format!("{has_pin} {} {version:?}", machine.online)
}

impl Machines {
    fn is_asked(&self, id: MachineId, is_same: impl Fn(Asked) -> bool) -> bool {
        self.asked
            .values()
            .any(|(of, asked)| *of == id && is_same(*asked))
    }

    pub(crate) fn of(&mut self, id: MachineId) -> &mut Gauges {
        self.known.entry(id).or_default()
    }
}

impl Gauges {
    /// What is asked next. The page of a machine needs more than the list.
    fn next(&self, is_open: bool, now: Instant) -> Asked {
        let is_old = |then: Instant| now.saturating_duration_since(then) > WARNINGS;
        if self.live.is_none() {
            Asked::Live
        } else if self.warned.is_none_or(is_old) {
            Asked::Warnings
        } else if is_open && self.points.is_none() {
            Asked::History
        } else if self.specs.is_none() {
            Asked::Specs
        } else {
            Asked::Live
        }
    }

    pub(super) fn failed(&mut self, failure: murmur_proto::Failure, sign: String) {
        self.sign = LASTING.contains(&failure.code.as_str()).then_some(sign);
        self.next = Some(Instant::now() + AFTER_FAILURE);
        self.failure = Some(failure);
    }

    /// After a new value there is a pause, and none between different questions.
    pub(super) fn went(&mut self, asked: Asked, is_open: bool) {
        self.failure = None;
        self.sign = None;
        let pause = if is_open { PAUSE } else { LIST };
        self.next = (asked == Asked::Live).then(|| Instant::now() + pause);
        // The first values are there, and what else is needed comes at once.
        if self.points.is_none() && is_open || self.specs.is_none() || self.warned.is_none() {
            self.next = None;
        }
    }

    pub(super) fn scan_later(&mut self) {
        self.disk.next = Some(Instant::now() + SCAN);
    }
}

impl App {
    /// Runs in every frame before it is drawn: forgets, and asks for what is missing. The
    /// log is about the machines too.
    pub(crate) fn tend_machines(&mut self, ctx: &Context) {
        self.tend_logs(ctx);
        let now = Instant::now();
        if self.machines.room != self.room {
            self.machines = Machines {
                room: self.room.clone(),
                ..Machines::default()
            };
        }
        if self.model.is_locked() && !self.machines.known.is_empty() {
            self.machines.known.clear();
            self.machines.asked.clear();
        }
        let is_touched = ctx.input(|input| !input.raw.events.is_empty());
        if is_touched || self.machines.touched.is_none() {
            self.machines.touched = Some(now);
        }
        let is_opened = self.view == View::Machine;
        let open = self.machines.open.filter(|_| is_opened);
        if is_opened && self.model.status.is_some() && open.is_none() {
            // The window was closed here.
            self.view = View::Machines;
        }
        let is_left = |then: Instant| now.saturating_duration_since(then) > ALONE;
        let is_hidden = ctx.input(|input| input.viewport().visible() == Some(false));
        let is_seen = !is_hidden && self.model.is_online() && self.has_view();
        if !is_seen || self.machines.touched.is_some_and(is_left) {
            return;
        }
        let Some(status) = self.model.status.clone() else {
            return;
        };
        let looked = status.machines.iter().filter(|one| match self.view {
            View::Machines => true,
            View::Machine => open == Some(one.id),
            _ => false,
        });
        let mut soonest: Option<Instant> = None;
        for machine in looked
            .filter(|one| self.silent(one).is_none())
            .collect::<Vec<_>>()
        {
            let next = self.follow(machine, open.is_some(), now);
            soonest = [soonest, next].into_iter().flatten().min();
        }
        if let Some(next) = soonest {
            ctx.request_repaint_after(next.saturating_duration_since(now));
        }
    }

    /// Asks one machine the next question. Returns when it has another one.
    fn follow(&mut self, machine: &MachineInfo, is_open: bool, now: Instant) -> Option<Instant> {
        let id = machine.id;
        let sign = sign(self, machine);
        let known = self.machines.of(id);
        if known.sign.as_ref().is_some_and(|before| *before == sign) {
            return None;
        }
        let due = known.next;
        let asked = known.next(is_open, now);
        let is_due = due.is_none_or(|next| next <= now);
        if is_due && !self.machines.is_asked(id, Asked::is_gauge) {
            let after = self.gauges(id).and_then(|known| known.live.as_ref());
            let after = after.map_or(0, |live| live.number);
            let topic = match asked {
                Asked::Specs => MachineTopic::Specs,
                Asked::History => MachineTopic::History,
                Asked::Warnings => MachineTopic::Warnings,
                _ => MachineTopic::Live { after, wait_ms: 0 },
            };
            self.ask_machine(machine, asked, topic);
        }
        if !is_open || self.gauges(id).is_none_or(|known| known.live.is_none()) {
            return due.filter(|next| *next > now);
        }
        let known = self.machines.of(id);
        let (disk, ssh, afar) = (&known.disk, &known.ssh, &known.afar);
        let is_running = disk
            .scan
            .as_ref()
            .is_some_and(|scan| scan.running.is_some());
        let wants_scan = disk.failure.is_none()
            && !disk.is_busy
            && match &disk.scan {
                None => true,
                Some(_) => is_running && disk.next.is_none_or(|next| next <= now),
            };
        let wants_ssh = ssh.info.is_none() && ssh.failure.is_none() && !ssh.is_busy;
        let wants_settings = afar.settings.is_none() && afar.failure.is_none() && !afar.is_busy;
        let scan_due = disk.next.filter(|_| is_running);
        if wants_scan {
            self.show_disk(id, None, Vec::new());
        }
        if wants_ssh {
            self.look_ssh(id);
        }
        if wants_settings {
            self.look_settings(id);
        }
        let next = [due, scan_due].into_iter().flatten();
        next.filter(|next| *next > now).min()
    }

    fn ask_machine(&mut self, machine: &MachineInfo, asked: Asked, about: MachineTopic) -> bool {
        let ask = MachineAsk {
            machine: Some(machine.name.clone()),
            about,
        };
        let sent = self.link.ask(Request::Machine(ask));
        if let Some(id) = sent {
            self.machines.asked.insert(id, (machine.id, asked));
        }
        sent.is_some()
    }

    fn ask_disk(&mut self, id: MachineId, ask: DiskAsk) {
        let Some(machine) = self.model.machine(id).cloned() else {
            return;
        };
        let is_sent = self.ask_machine(&machine, Asked::Disk, MachineTopic::Disk(ask));
        self.machines.of(id).disk.is_busy = is_sent;
    }

    /// Opens a level of what was found. Without a place it is that of the last scan.
    pub(crate) fn show_disk(&mut self, id: MachineId, place: Option<String>, under: Vec<String>) {
        self.machines.of(id).disk.under.clone_from(&under);
        self.machines.shows_all = false;
        let show = DiskAsk::Show {
            place,
            under,
            levels: LEVELS,
            wait_ms: 0,
        };
        self.ask_disk(id, show);
    }

    /// Without a place it is the disk with the files of the Human.
    pub(crate) fn scan_disk(&mut self, id: MachineId, place: Option<String>) {
        let disk = &mut self.machines.of(id).disk;
        (disk.failure, disk.under) = (None, Vec::new());
        self.ask_disk(id, DiskAsk::Scan { place });
    }

    pub(crate) fn stop_scan(&mut self, id: MachineId) {
        self.ask_disk(id, DiskAsk::Stop);
    }

    pub(crate) fn look_ssh(&mut self, id: MachineId) {
        let Some(machine) = self.model.machine(id).map(|one| one.name.clone()) else {
            return;
        };
        let sent = self.link.ask(Request::Ssh(SshAsk::Look { machine }));
        if let Some(asked) = sent {
            self.machines.asked.insert(asked, (id, Asked::Ssh));
        }
        self.machines.of(id).ssh.is_busy = sent.is_some();
    }

    pub(crate) fn look_settings(&mut self, id: MachineId) {
        let Some(machine) = self.model.machine(id).map(|one| one.name.clone()) else {
            return;
        };
        let look = ControlAsk::Look {
            machine,
            room: None,
        };
        let sent = self.link.ask(Request::Control(look));
        if let Some(asked) = sent {
            self.machines.asked.insert(asked, (id, Asked::Settings));
        }
        self.machines.of(id).afar.is_busy = sent.is_some();
    }

    /// Asks again after a failure.
    pub(crate) fn retry_machine(&mut self, id: MachineId) {
        let known = self.machines.of(id);
        (known.failure, known.sign, known.next) = (None, None, None);
    }

    /// What was refused for want of a login is asked again.
    pub(crate) fn logged_in(&mut self) {
        let refused = |failure: &Option<Failure>| {
            let code = failure.as_ref().map(|failure| failure.code.as_str());
            code == Some(NEEDS_LOGIN[0])
        };
        for known in self.machines.known.values_mut() {
            if refused(&known.failure) {
                (known.failure, known.sign, known.next) = (None, None, None);
            }
        }
        self.logs.look_again();
    }

    pub(crate) fn retry_disk(&mut self, id: MachineId) {
        self.machines.of(id).disk.failure = None;
        self.show_disk(id, None, Vec::new());
    }

    pub(super) fn sign_of(&self, id: MachineId) -> String {
        self.model
            .machine(id)
            .map_or_else(String::new, |machine| sign(self, machine))
    }

    /// The machines that are asked for something now, for tests.
    #[doc(hidden)]
    pub fn machines_asked(&self) -> usize {
        let all = self.machines.asked.values();
        all.map(|(id, _)| id).collect::<HashSet<_>>().len()
    }
}
