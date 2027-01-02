//! How the machines were in the last day, one point for each minute. A file keeps it, so an
//! update of murmur does not empty the lines on the screens.

use std::{
    collections::{BTreeMap, VecDeque},
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
};

use murmur_core::MachineId;
use murmur_proto::{Signs, SignsGap, SignsPoint};
use serde::{Deserialize, Serialize};

pub(super) const MINUTE: u64 = 60_000;
const DAY: u64 = 24 * 60 * MINUTE;
/// Signs come twice a minute. A longer time without any is a gap.
const GAP: u64 = 3 * MINUTE;
const FILE: &str = "past.json";
/// More than a Human has machines, so that the file stays small.
const MAX_MACHINES: usize = 50;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Of {
    points: VecDeque<SignsPoint>,
    /// From when until when this machine saw that it was away.
    away: VecDeque<(u64, u64)>,
}

#[derive(Debug, Default)]
pub(super) struct Past {
    machines: BTreeMap<MachineId, Of>,
}

impl Past {
    /// Without a file, or with one that nobody can read, it begins empty.
    pub(super) fn open(folder: &Path, now: u64) -> Self {
        let read = fs::read(folder.join(FILE)).ok();
        let read =
            read.and_then(|bytes| serde_json::from_slice::<Vec<(MachineId, Of)>>(&bytes).ok());
        let mut past = Self {
            machines: read.unwrap_or_default().into_iter().collect(),
        };
        past.forget(now);
        past
    }

    pub(super) fn save(&self, folder: &Path) -> io::Result<()> {
        let all: Vec<_> = self.machines.iter().collect();
        let bytes = serde_json::to_vec(&all)?;
        let draft = folder.join("past.new");
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&draft)?.write_all(&bytes)?;
        fs::rename(draft, folder.join(FILE))
    }

    fn of(&mut self, machine: MachineId) -> Option<&mut Of> {
        let has_room = self.machines.len() < MAX_MACHINES;
        match has_room || self.machines.contains_key(&machine) {
            true => Some(self.machines.entry(machine).or_default()),
            false => None,
        }
    }

    pub(super) fn add(&mut self, machine: MachineId, at: u64, signs: &Signs) {
        let Some(of) = self.of(machine) else { return };
        // The clock here was turned back.
        while of.points.back().is_some_and(|last| last.at > at) {
            of.points.pop_back();
        }
        let point = SignsPoint {
            at,
            cpu: signs.cpu,
            memory: signs.memory,
            disk: signs.disk,
            heat: signs.heat,
            battery: signs.battery,
        };
        match of.points.back_mut() {
            Some(last) if last.at / MINUTE == at / MINUTE => worst(last, &point),
            _ => of.points.push_back(point),
        }
    }

    /// This machine sees now that another one is away.
    pub(super) fn add_away(&mut self, machine: MachineId, at: u64) {
        let Some(of) = self.of(machine) else { return };
        match of.away.back_mut() {
            // If murmur did not run here for a while, nobody knows what was then.
            Some((_, until)) if *until <= at && at - *until <= GAP => *until = at,
            _ => of.away.push_back((at, at)),
        }
    }

    /// What is older than a day, or is from a wrong clock.
    pub(super) fn forget(&mut self, now: u64) {
        let begin = now.saturating_sub(DAY);
        let end = now + MINUTE;
        for of in self.machines.values_mut() {
            of.points.retain(|one| (begin..=end).contains(&one.at));
            of.away
                .retain(|(from, until)| *until >= begin && *until <= end && from <= until);
        }
        self.machines
            .retain(|_, of| !of.points.is_empty() || !of.away.is_empty());
    }

    /// The worst of each `step`, and the times without any.
    pub(super) fn show(
        &self,
        machine: MachineId,
        (from, until): (u64, u64),
        step: u64,
    ) -> (Vec<SignsPoint>, Vec<SignsGap>) {
        let Some(of) = self.machines.get(&machine) else {
            return (Vec::new(), gaps(&[], &VecDeque::new(), from, until));
        };
        let within = of
            .points
            .iter()
            .filter(|one| (from..=until).contains(&one.at));
        let all: Vec<_> = within.cloned().collect();
        let gaps = gaps(&all, &of.away, from, until);
        let mut points: Vec<SignsPoint> = Vec::new();
        for point in all {
            match points.last_mut() {
                Some(last) if last.at / step == point.at / step => worst(last, &point),
                _ => points.push(point),
            }
        }
        (points, gaps)
    }
}

/// Keeps the time of the first.
fn worst(one: &mut SignsPoint, other: &SignsPoint) {
    one.cpu = one.cpu.max(other.cpu);
    one.memory = one.memory.max(other.memory);
    one.disk = one.disk.max(other.disk);
    one.heat = one.heat.max(other.heat);
    one.battery = match (one.battery, other.battery) {
        (Some(one), Some(other)) => Some(one.min(other)),
        (one, other) => one.or(other),
    };
}

fn gaps(
    points: &[SignsPoint],
    away: &VecDeque<(u64, u64)>,
    from: u64,
    until: u64,
) -> Vec<SignsGap> {
    let mut gaps = Vec::new();
    let mut last = from;
    for next in points.iter().map(|one| one.at).chain([until]) {
        if next.saturating_sub(last) > GAP {
            split(&mut gaps, away, last, next);
        }
        last = next;
    }
    gaps
}

/// A gap without signs is known to be a time away only where somebody saw that.
fn split(gaps: &mut Vec<SignsGap>, away: &VecDeque<(u64, u64)>, from: u64, until: u64) {
    let mut add = |from: u64, until: u64, away: bool| {
        if until > from {
            gaps.push(SignsGap { from, until, away });
        }
    };
    let mut last = from;
    for (begin, end) in away {
        let (mut begin, mut end) = ((*begin).max(last), (*end).min(until));
        if end < begin {
            continue;
        }
        // Between the last signs and the first look some time always passes.
        if begin - last <= GAP {
            begin = last;
        }
        if until - end <= GAP {
            end = until;
        }
        add(last, begin, false);
        add(begin, end, true);
        last = end.max(last);
    }
    add(last, until, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 100 * DAY;
    const IT: MachineId = MachineId([7; 32]);

    fn signs(cpu: u16) -> Signs {
        Signs {
            cpu,
            battery: Some(50),
            ..Signs::default()
        }
    }

    fn minute(number: u64) -> u64 {
        START + number * MINUTE
    }

    #[test]
    fn a_minute_has_one_point_with_the_worst() {
        let mut past = Past::default();
        past.add(IT, minute(0), &signs(10));
        past.add(IT, minute(0) + 30_000, &signs(900));
        past.add(IT, minute(1), &signs(20));
        let (points, gaps) = past.show(IT, (minute(0), minute(1)), MINUTE);
        let all: Vec<_> = points.iter().map(|one| one.cpu).collect();
        assert_eq!(all, [900, 20]);
        assert_eq!(gaps, []);
        let (points, _) = past.show(IT, (minute(0), minute(1)), 10 * MINUTE);
        assert_eq!(points.len(), 1);
    }

    #[test]
    fn a_gap_is_a_time_away_only_if_this_machine_saw_it() {
        let mut past = Past::default();
        past.add(IT, minute(0), &signs(1));
        for at in 1..=20 {
            past.add_away(IT, minute(at));
        }
        past.add(IT, minute(21), &signs(1));
        // Now murmur does not run here for a while.
        past.add(IT, minute(51), &signs(1));
        let (_, gaps) = past.show(IT, (minute(0), minute(51)), MINUTE);
        let gap = |from, until, away| SignsGap {
            from: minute(from),
            until: minute(until),
            away,
        };
        assert_eq!(gaps, [gap(0, 21, true), gap(21, 51, false)]);
    }

    #[test]
    fn a_time_away_that_was_seen_in_parts_has_a_part_that_nobody_knows() {
        let mut past = Past::default();
        for at in (0..=10).chain(40..=50) {
            past.add_away(IT, minute(at));
        }
        let (points, gaps) = past.show(IT, (minute(0), minute(50)), MINUTE);
        assert_eq!(points, []);
        let all: Vec<_> = gaps.iter().map(|gap| gap.away).collect();
        assert_eq!(all, [true, false, true]);
        let (_, gaps) = past.show(MachineId([8; 32]), (minute(0), minute(50)), MINUTE);
        assert_eq!(gaps.len(), 1);
        assert!(!gaps[0].away, "nobody saw this machine at all");
    }

    #[test]
    fn it_is_there_after_a_restart_and_forgets_what_is_old() {
        let folder = tempfile::tempdir().unwrap();
        let mut past = Past::default();
        past.add(IT, minute(0), &signs(1));
        past.add(IT, minute(60), &signs(2));
        past.save(folder.path()).unwrap();
        let of = |now| {
            let past = Past::open(folder.path(), now);
            past.show(IT, (minute(0), minute(60)), MINUTE).0.len()
        };
        assert_eq!(of(minute(61)), 2);
        assert_eq!(of(minute(30) + DAY), 1);
        assert_eq!(of(minute(61) + DAY), 0);
        fs::write(folder.path().join(FILE), "[[").unwrap();
        assert_eq!(of(minute(61)), 0, "a broken file is no reason to stop");
    }
}
