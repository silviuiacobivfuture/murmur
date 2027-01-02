//! What machines did by themselves after an update, and what waits for the Human there.

use murmur_client::ClientError;
use murmur_proto::{Failure, MachineInfo, Moved, MovedStep, Status, StepButton, StepState};

use crate::{
    CliError, Env,
    check::{Check, Repair},
    look::{Look, Tone},
    text::{clean, count, indent},
};

fn of(machine: &MachineInfo) -> Option<&Moved> {
    machine.facts.as_ref()?.moved.as_ref()
}

/// A block for each machine that did something or waits for something. Empty without any.
pub fn view(look: &Look, status: &Status) -> String {
    let mut text = String::new();
    for machine in &status.machines {
        // A machine that was just installed did nothing for an update.
        let is_shown = |moved: &&Moved| {
            !moved.steps.is_empty() && (moved.before.is_some() || moved.open().count() > 0)
        };
        let Some(moved) = of(machine).filter(is_shown) else {
            continue;
        };
        text += &format!("  {}\n", title(look, machine, moved));
        let (quiet, others): (Vec<_>, Vec<_>) = moved
            .steps
            .iter()
            .partition(|step| step.state == StepState::Done && step.why.is_empty());
        if !quiet.is_empty() {
            let done = quiet.iter().map(|step| step.step.title());
            let done = format!("Done: {}.", done.collect::<Vec<_>>().join(", "));
            text += &look.paint(Tone::Quiet, &indent(&done, 4, look.width));
            text += "\n";
        }
        for step in others {
            text += &line(look, machine, step);
        }
    }
    match text.is_empty() {
        true => text,
        false => format!("\n{}{text}", look.heading("After the update")),
    }
}

fn title(look: &Look, machine: &MachineInfo, moved: &Moved) -> String {
    let name = look.paint(Tone::Strong, machine.name.as_str());
    let version = clean(&moved.version);
    let from = moved.before.as_deref().map(clean);
    let from = from.map_or(String::new(), |before| format!(" (before: {before})"));
    let waits = match moved.open().count() {
        0 => "nothing waits for you".into(),
        waits => format!("{} for you", count(waits, "thing waits", "things wait")),
    };
    format!("{name} {version}{from}: {waits}")
}

fn line(look: &Look, machine: &MachineInfo, step: &MovedStep) -> String {
    let (mark, tone) = match step.state {
        StepState::Done | StepState::Kept => ("-", Tone::Quiet),
        StepState::Login | StepState::Waits => ("!", Tone::Warn),
        StepState::Failed => ("✗", Tone::Bad),
    };
    let mut words = format!("{mark} {}: {}", step.step.title(), sentence(&step.said));
    if !step.why.is_empty() {
        words += &format!(" {}", sentence(&step.why));
    }
    if !step.fix.is_empty() {
        words += &format!(" What to do: {}", sentence(&step.fix));
    }
    words += &match step.button() {
        Some(StepButton::Again) => {
            format!(" Or run `murmur doctor --fix --on {}`.", machine.name)
        }
        Some(StepButton::StartAgents) => {
            let all = step.agents.iter();
            let all = all.map(|agent| format!("`murmur agents restart {agent}@{}`", machine.name));
            let all: Vec<_> = all.collect();
            format!(" murmur can start these again: {}.", all.join(", "))
        }
        None => String::new(),
    };
    look.paint(tone, &indent(&words, 4, look.width)) + "\n"
}

/// With a capital letter and a full stop. The name of murmur never has one.
fn sentence(words: &str) -> String {
    let words = clean(words);
    let words = words.trim().trim_end_matches('.');
    if words.starts_with("murmur") {
        return format!("{words}.");
    }
    let mut all = words.chars();
    let first = all.next().into_iter().flat_map(char::to_uppercase);
    format!("{}{}.", first.collect::<String>(), all.as_str())
}

/// Runs the steps once more. What fails is then in the list of machines, with its reason.
pub fn again(env: &mut Env, program: &str) -> Result<(), CliError> {
    let failed = |why: String| {
        CliError::Client(ClientError::Refused(Failure {
            code: "update.waits".into(),
            message: "a part of the last update did not work again".into(),
            why,
            fix: "run `murmur machines`, which says for each part what to do".into(),
        }))
    };
    match env.system.run(program, &["moving-on"]) {
        Ok(ran) if ran.success => Ok(()),
        Ok(ran) => Err(failed([ran.stdout.trim(), ran.stderr.trim()].join(" "))),
        Err(error) => Err(failed(error.to_string())),
    }
}

/// Of this machine, for `murmur doctor`.
pub fn check(status: &Status) -> Vec<Check> {
    const NAME: &str = "After the update";
    let own = status.machines.iter().find(|machine| machine.is_this);
    let Some(moved) = own.and_then(of).filter(|moved| !moved.steps.is_empty()) else {
        return Vec::new();
    };
    let open = moved.open().map(|step| {
        let lost = match step.why.is_empty() {
            true => "a part of the new version",
            false => &step.why,
        };
        let check = Check::warning(NAME, "update.waits", &step.said, lost, &step.fix);
        match step.button() {
            Some(StepButton::Again) => check.repaired_by(Repair::MoveOn),
            _ => check,
        }
    });
    let mut checks: Vec<_> = open.collect();
    let later = moved
        .steps
        .iter()
        .filter(|step| step.state == StepState::Login);
    checks.extend(later.map(|step| Check::ok(NAME, false, &step.said)));
    if checks.is_empty() {
        let version = clean(&moved.version);
        let found = format!("all parts are of version {version}");
        checks.push(Check::ok(NAME, false, found));
    }
    checks
}
