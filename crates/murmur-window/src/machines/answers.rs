//! What the machines answered.

use std::time::Instant;

use murmur_core::MachineId;
use murmur_proto::{
    ControlReply, DiskScan, Failure, Live, MachineReply, POINT_EVERY_MILLIS, Reply, SshInfo,
};

use super::{Gauges, reading::Asked, words};
use crate::app::{App, View};

/// As many as the graph of the last minutes has.
const SAMPLES: usize = 150;
/// The scan is gone, or what it found there.
const NO_RESULT: &str = "disk.no_result";

impl Gauges {
    fn take_live(&mut self, live: Live) {
        if self
            .live
            .as_ref()
            .is_some_and(|one| one.number == live.number)
        {
            return;
        }
        let point = words::point_of(&live);
        self.samples.push(point.clone());
        let surplus = self.samples.len().saturating_sub(SAMPLES);
        self.samples.drain(..surplus);
        // The history has a new point each minute. The window adds it itself.
        if let Some(points) = &mut self.points {
            let last = points.last().map_or(0, |last| last.at);
            if point.at >= last + POINT_EVERY_MILLIS {
                points.push(point);
                let surplus = points.len().saturating_sub(murmur_proto::MAX_POINTS);
                points.drain(..surplus);
            }
        }
        self.live = Some(live);
    }

    fn take(&mut self, reply: MachineReply) {
        match reply {
            MachineReply::Specs(specs) => self.specs = Some(specs),
            MachineReply::Live(live) => self.take_live(live),
            MachineReply::History(points) => self.points = Some(points),
            MachineReply::Warnings { limits, now } => {
                self.limits = Some(limits);
                self.warnings = now;
                self.warned = Some(Instant::now());
            }
            MachineReply::Disk(scan) => self.take_scan(scan),
            MachineReply::Failed(_) => {}
        }
    }

    /// What only tells that a scan runs has no result with it.
    fn take_scan(&mut self, mut scan: DiskScan) {
        if scan.found.is_none() {
            scan.found = self.disk.scan.take().and_then(|before| before.found);
        }
        self.disk.scan = Some(scan);
        self.disk.failure = None;
        self.scan_later();
    }
}

impl App {
    /// Returns the answer if it belongs to somebody else.
    pub(crate) fn machine_answered(
        &mut self,
        id: u64,
        result: Result<Reply, Failure>,
    ) -> Option<Result<Reply, Failure>> {
        let Some((of, asked)) = self.machines.asked.remove(&id) else {
            return Some(result);
        };
        let result = match result {
            Ok(Reply::Machine(MachineReply::Failed(failure))) => Err(failure),
            other => other,
        };
        if matches!(&result, Err(failure) if failure.code == crate::control::LOCKED) {
            self.model.unlocked = false;
        }
        let (sign, is_open) = (self.sign_of(of), self.view == View::Machine);
        let known = self.machines.known.entry(of).or_default();
        match asked {
            Asked::Disk => {
                known.disk.is_busy = false;
                match result {
                    Ok(Reply::Machine(reply)) => known.take(reply),
                    Ok(_) => {}
                    Err(failure) if failure.code == NO_RESULT => {
                        // The folder is gone since. What is above it may be there.
                        known.disk.scan = known.disk.under.is_empty().then(DiskScan::default);
                        known.disk.under.clear();
                    }
                    Err(failure) => known.disk.failure = Some(failure),
                }
            }
            Asked::Settings => {
                known.afar.is_busy = false;
                match result {
                    Ok(Reply::Control(ControlReply::Settings(settings))) => {
                        (known.afar.settings, known.afar.failure) = (Some(*settings), None);
                    }
                    Ok(_) => {}
                    Err(failure) => known.afar.failure = Some(failure),
                }
            }
            Asked::Ssh => {
                known.ssh.is_busy = false;
                match result {
                    Ok(Reply::Ssh(info)) => known.ssh.took(info),
                    Ok(_) => {}
                    Err(failure) => known.ssh.failure = Some(failure),
                }
            }
            _ => match result {
                Ok(Reply::Machine(reply)) => {
                    known.take(reply);
                    known.went(asked, is_open);
                }
                Ok(_) => {}
                Err(failure) => known.failed(failure, sign),
            },
        }
        None
    }

    /// The Human changed something there, and this is how it is now.
    pub(crate) fn machine_changed(&mut self, name: &murmur_core::Label, reply: Reply) {
        let Some(id) = self.machine_called(name) else {
            return;
        };
        if let Reply::Machine(reply) = reply {
            self.machines.known.entry(id).or_default().take(reply);
        }
    }

    /// What is allowed there is different now.
    pub(crate) fn permits_changed(&mut self, name: &murmur_core::Label) {
        if let Some(id) = self.machine_called(name) {
            self.look_ssh(id);
            self.look_settings(id);
        }
    }

    pub(crate) fn machine_called(&self, name: &murmur_core::Label) -> Option<MachineId> {
        let mut all = self.model.status.iter().flat_map(|status| &status.machines);
        all.find(|one| one.name == *name).map(|one| one.id)
    }
}

impl super::Terminals {
    fn took(&mut self, info: SshInfo) {
        self.info = Some(info);
        self.failure = None;
    }
}
