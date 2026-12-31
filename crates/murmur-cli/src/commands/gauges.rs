//! `murmur machines show`, `disk` and `warnings`: what a machine tells about itself.

mod disk;
mod view;

use murmur_core::Label;
use murmur_proto::{
    DiskAsk, DiskScan, Known, LIVE_WAIT_MILLIS, Live, MachineAsk, MachineReply, MachineTopic,
    Reply, Request, Specs, WarningLimits,
};

use super::Outcome;
use crate::{
    CliError, Env,
    args::{DiskArgs, WarningArgs},
    daemon::Daemon,
    error::exit,
    look::Look,
    text::bytes,
};

/// How long one question waits for the end of a scan, and after how many of them
/// there is a line about its progress.
const STEP_MILLIS: u32 = 1_000;
const STEPS: u32 = 5;

struct Asker<'a> {
    env: &'a mut Env,
    daemon: &'a mut Daemon,
    machine: Option<Label>,
}

impl Asker<'_> {
    async fn ask(&mut self, about: MachineTopic) -> Result<MachineReply, CliError> {
        let request = Request::Machine(MachineAsk {
            machine: self.machine.clone(),
            about,
        });
        match self.daemon.request(self.env, &request).await? {
            Reply::Machine(reply) => Ok(reply),
            _ => Err(CliError::UnexpectedReply),
        }
    }

    async fn live(&mut self, after: u64) -> Result<Live, CliError> {
        let wait_ms = LIVE_WAIT_MILLIS;
        match self.ask(MachineTopic::Live { after, wait_ms }).await? {
            MachineReply::Live(live) => Ok(live),
            _ => Err(CliError::UnexpectedReply),
        }
    }

    async fn disk(&mut self, ask: DiskAsk) -> Result<DiskScan, CliError> {
        match self.ask(MachineTopic::Disk(ask)).await? {
            MachineReply::Disk(scan) => Ok(scan),
            _ => Err(CliError::UnexpectedReply),
        }
    }
}

fn name(machine: Option<String>) -> Result<Option<Label>, CliError> {
    Ok(machine.map(|name| name.parse()).transpose()?)
}

pub async fn show(
    env: &mut Env,
    daemon: &mut Daemon,
    machine: Option<String>,
    is_live: bool,
) -> Outcome {
    let machine = name(machine)?;
    let mut asker = Asker {
        env,
        daemon,
        machine: machine.clone(),
    };
    let MachineReply::Specs(specs) = asker.ask(MachineTopic::Specs).await? else {
        return Err(CliError::UnexpectedReply);
    };
    let mut after = 0;
    let mut is_first = true;
    loop {
        let live = asker.live(after).await?;
        // The same one again: the machine is slow.
        if live.number == after {
            continue;
        }
        after = live.number;
        print(
            asker.env,
            machine.as_ref(),
            &specs,
            &live,
            is_live,
            is_first,
        )?;
        is_first = false;
        if !is_live {
            return Ok(exit::OK);
        }
    }
}

fn print(
    env: &mut Env,
    machine: Option<&Label>,
    specs: &Specs,
    live: &Live,
    is_live: bool,
    is_first: bool,
) -> Result<(), CliError> {
    if env.json {
        let value = serde_json::json!({ "specs": specs, "live": live });
        return match is_live {
            // One object on each line.
            true => env.print(&crate::json::render(&value, false)?),
            false => env.print_json(&value),
        };
    }
    let look = env.look();
    let text = view::machine(&look, machine, specs, live);
    if !is_live || env.width.is_none() || !env.can_draw {
        return env.print(&text);
    }
    // Written over the last one, so that nothing flickers.
    let start = if is_first { "\x1b[2J\x1b[H" } else { "\x1b[H" };
    let lines = text.replace('\n', "\x1b[K\n");
    let end = look.hint("Press Ctrl+C to stop.");
    env.write_raw(format!("{start}{lines}\x1b[K\n{end}\x1b[J").as_bytes())
}

pub async fn disk(env: &mut Env, daemon: &mut Daemon, args: DiskArgs) -> Outcome {
    // `murmur machines disk /home` is about this machine.
    let is_path = |text: &String| text.contains(['/', '\\', ':']);
    let (machine, place) = match (args.machine, args.folder) {
        (Some(folder), None) if is_path(&folder) => (None, Some(folder)),
        other => other,
    };
    let mut asker = Asker {
        env,
        daemon,
        machine: name(machine)?,
    };
    if args.stop {
        asker.disk(DiskAsk::Stop).await?;
        asker
            .env
            .print("The scan stops. An earlier result stays.")?;
        return Ok(exit::OK);
    }
    let shown = |place: &Option<String>, wait_ms| DiskAsk::Show {
        place: place.clone(),
        under: Vec::new(),
        levels: 2,
        wait_ms,
    };
    let mut place = place;
    let mut scan = asker.disk(shown(&place, 0)).await?;
    if scan.running.is_none() && (args.again || scan.found.is_none()) {
        let new = DiskAsk::Scan {
            place: place.clone(),
        };
        scan = asker.disk(new).await?;
        // The machine may know it under another name, such as that of a link's target.
        place = scan.running.as_ref().map(|running| running.place.clone());
        asker
            .env
            .note("murmur looks at names and sizes. This can take minutes.");
    }
    let mut steps = 0;
    while let Some(running) = &scan.running {
        if steps % STEPS == STEPS - 1 {
            asker.env.note(&disk::progress(running));
        }
        steps += 1;
        scan = asker.disk(shown(&place, STEP_MILLIS)).await?;
    }
    if place.is_some() && scan.found.is_none() {
        // A small one can be ready before the first question.
        scan = asker.disk(shown(&place, 0)).await?;
    }
    if asker.env.json {
        asker.env.print_json(&scan)?;
    } else {
        let text = match &scan.found {
            Some(found) => disk::view(&asker.env.look(), found),
            None => "The scan was stopped, so there is no result.".into(),
        };
        asker.env.print(&text)?;
    }
    Ok(exit::OK)
}

pub async fn warnings(env: &mut Env, daemon: &mut Daemon, args: WarningArgs) -> Outcome {
    let mut asker = Asker {
        env,
        daemon,
        machine: name(args.machine)?,
    };
    let mut reply = asker.ask(MachineTopic::Warnings).await?;
    if let MachineReply::Warnings { limits, .. } = &reply {
        let new = WarningLimits {
            disk: args.disk.unwrap_or(limits.disk),
            memory: args.memory.unwrap_or(limits.memory),
            heat: args.heat.unwrap_or(limits.heat),
            ..limits.clone()
        };
        if new != *limits {
            reply = asker.ask(MachineTopic::SetWarnings(new)).await?;
        }
    }
    let MachineReply::Warnings { limits, now } = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    if asker.env.json {
        asker.env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let text = view::warnings(&asker.env.look(), limits, now);
    asker.env.print(&text)?;
    Ok(exit::OK)
}

/// Such as "81.5%", for tenths of a percent.
fn percent(share: u16) -> String {
    match share % 10 {
        0 => format!("{}%", share / 10),
        rest => format!("{}.{rest}%", share / 10),
    }
}

/// A bar of ten signs.
fn bar(look: &Look, share: u16, tone: crate::look::Tone) -> String {
    let full = usize::from((share + 50) / 100).min(10);
    let empty = look.paint(crate::look::Tone::Quiet, &"░".repeat(10 - full));
    look.paint(tone, &"█".repeat(full)) + &empty
}

fn share(part: u64, all: u64) -> u16 {
    u16::try_from(part.saturating_mul(1000) / all.max(1)).unwrap_or(1000)
}

fn told<T>(value: &Known<T>, text: impl Fn(&T) -> String) -> String {
    match value {
        Known::Is(value) => text(value),
        Known::Missing(missing) => format!("not available: {}", missing.words()),
    }
}

fn sizes(used: u64, total: u64) -> String {
    format!("{} of {}", bytes(used), bytes(total))
}
