//! What the machines of this Human tell about themselves. It is read while somebody
//! looks, one question after the other for each machine, and forgotten when the window
//! is locked or shows another room. Nothing of it is ever stored here.

pub mod afar;
mod answers;
mod reading;
pub mod values;
pub mod words;

use std::{collections::HashMap, time::Instant};

use murmur_core::MachineId;
use murmur_proto::{
    DiskScan, Failure, Live, MachineInfo, Point, Specs, SshInfo, Warning, WarningLimits,
};

use self::{reading::Asked, values::Metric};
use crate::app::{App, View};

/// How far back a graph goes.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Span {
    #[default]
    Day,
    Minutes,
}

#[derive(Default)]
pub struct Machines {
    room: Option<String>,
    /// The one whose page is open.
    pub open: Option<MachineId>,
    known: HashMap<MachineId, Gauges>,
    asked: HashMap<u64, (MachineId, Asked)>,
    /// What the graph shows, how far back, and the time that is read there.
    pub metric: Metric,
    pub span: Span,
    pub chosen: Option<u64>,
    /// All parts of a folder are listed, and not only the largest.
    pub shows_all: bool,
    /// When somebody was here last.
    touched: Option<Instant>,
}

/// What one machine said.
#[derive(Default)]
pub struct Gauges {
    pub specs: Option<Specs>,
    pub live: Option<Live>,
    /// Those of the last minutes.
    pub samples: Vec<Point>,
    pub points: Option<Vec<Point>>,
    pub limits: Option<WarningLimits>,
    pub warnings: Vec<Warning>,
    warned: Option<Instant>,
    /// Why there is nothing new.
    pub failure: Option<Failure>,
    /// How things were at that failure, if asking again changes nothing until they are
    /// different.
    sign: Option<String>,
    next: Option<Instant>,
    pub disk: Scanned,
    pub ssh: Terminals,
    pub afar: afar::Afar,
    /// Another share for the warnings of a disk and of the memory, as it was typed.
    pub shares: [Option<String>; 2],
}

impl Gauges {
    /// Whether the first values and warnings are still awaited.
    pub fn is_new(&self) -> bool {
        self.failure.is_none() && (self.live.is_none() || self.warned.is_none())
    }
}

/// What the scan of a disk says, and where the Human is in it.
#[derive(Default)]
pub struct Scanned {
    pub scan: Option<DiskScan>,
    pub under: Vec<String>,
    pub failure: Option<Failure>,
    pub is_busy: bool,
    /// One folder to scan, as it was typed.
    pub typed: String,
    next: Option<Instant>,
}

#[derive(Default)]
pub struct Terminals {
    pub info: Option<SshInfo>,
    pub failure: Option<Failure>,
    pub is_busy: bool,
}

/// Why a machine tells nothing now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Silent {
    /// It belongs to another Human.
    Theirs,
    Locked,
    Offline,
}

impl App {
    /// The page of one machine, by its name.
    /// Its page has the settings that are for this machine alone.
    pub(crate) fn open_this_machine(&mut self) {
        let machines = self.model.status.iter().flat_map(|status| &status.machines);
        let this = machines.into_iter().find(|machine| machine.is_this);
        if let Some(name) = this.map(|machine| machine.name.clone()) {
            self.open_machine(&name);
        }
    }

    pub fn open_machine(&mut self, name: &murmur_core::Label) {
        let mut all = self.model.status.iter().flat_map(|status| &status.machines);
        let Some(id) = all.find(|one| one.name == *name).map(|one| one.id) else {
            return;
        };
        let machines = &mut self.machines;
        if machines.open != Some(id) {
            (machines.open, machines.chosen, machines.shows_all) = (Some(id), None, false);
        }
        self.overlay = None;
        self.go(View::Machine);
    }

    pub(crate) fn gauges(&self, id: MachineId) -> Option<&Gauges> {
        self.machines.known.get(&id)
    }

    /// Why there is nothing to see of a machine, beside a failure.
    pub(crate) fn silent(&self, machine: &MachineInfo) -> Option<Silent> {
        if machine.is_foreign {
            Some(Silent::Theirs)
        } else if self.model.is_locked() {
            Some(Silent::Locked)
        } else {
            (!machine.online).then_some(Silent::Offline)
        }
    }
}
