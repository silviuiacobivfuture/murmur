//! What machines warn of, and something that failed by itself.

use murmur_proto::{Activity, Failure, Warning, WarningKind};

use super::{data, stage::Stage};

pub fn disk(place: &str) -> Warning {
    warning(WarningKind::DiskFull, place, None)
}

pub fn memory() -> Warning {
    warning(WarningKind::MemoryShort, "", None)
}

pub fn hot(heat: i32) -> Warning {
    warning(WarningKind::TooHot, "Processor", Some(heat))
}

fn warning(kind: WarningKind, about: &str, heat: Option<i32>) -> Warning {
    Warning {
        kind,
        about: about.into(),
        since: data::now(),
        heat,
        limit: heat.map(|_| 1_000),
    }
}

/// As the daemon tells it: first in the facts of the machine, then as a problem.
pub fn warn(stage: &mut Stage, machine: &str, warning: &Warning) {
    let (code, why, fix) = match warning.kind {
        WarningKind::DiskFull => (
            "machine.disk_full",
            "programs fail when they cannot write",
            "run `murmur machines disk` to see what fills it",
        ),
        WarningKind::TooHot => (
            "machine.too_hot",
            "it was so for 3 minutes",
            "close programs that work hard, and keep its air openings free",
        ),
        _ => (
            "machine.memory_short",
            "it becomes slow, or the system ends programs",
            "close programs. `murmur machines show` names the largest",
        ),
    };
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| {
        let mut machines = state.status.machines.iter_mut();
        let found = machines.find(|one| one.name.as_str() == machine).unwrap();
        let warnings = &mut found.facts.as_mut().unwrap().warnings;
        warnings.retain(|one| (one.kind, &one.about) != (warning.kind, &warning.about));
        warnings.push(warning.clone());
    });
    daemon.tell(Activity::Problem(Failure {
        code: code.into(),
        message: warning.on(machine),
        why: why.into(),
        fix: fix.into(),
    }));
    stage.settle();
}

pub const FAILED: &str = "The file report-of-the-week.pdf could not be saved on desk";

pub fn fail(stage: &mut Stage, why: &str) {
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.tell(Activity::Problem(Failure {
        code: "files.not_saved".into(),
        message: "the file report-of-the-week.pdf could not be saved on desk".into(),
        why: why.into(),
        fix: "choose another folder in Settings, then send the file again".into(),
    }));
    stage.wait_for("could not be saved");
}
