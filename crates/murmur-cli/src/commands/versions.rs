//! Machines with different versions of murmur, and new versions: what waits, and
//! what the Human can do about it.

use murmur_proto::{
    MachineVersion, Request, Status, Update, UpdateAnswer, UpdateAsk, UpdateNotice, Versions,
};

use super::{Outcome, finish};
use crate::{
    Env,
    check::Check,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    refused::Refused,
    table::{Cell, cell, column, table},
    text::{clean, count, indent},
};

pub const TITLE: &str = "Different versions";

/// Every machine with its version, what waits, and the way out.
pub fn view(look: &Look, versions: &Versions) -> String {
    let rows: Vec<_> = versions.machines.iter().map(|m| row(look, m)).collect();
    let columns = [
        column("MACHINE"),
        column("VERSION"),
        column("STATE").optional(2),
        column("WAITING").optional(1),
        column("UPDATE"),
    ];
    let mut text = table(look, &columns, &rows);
    for machine in &versions.machines {
        if let Some(Update::Failed(failure)) = &machine.update {
            let failed = format!(
                "{}: {}. {}. Fix: {}",
                machine.machine,
                clean(&failure.message),
                clean(&failure.why),
                clean(&failure.fix)
            );
            text += &look.paint(Tone::Bad, &indent(&failed, 2, look.width));
            text += "\n";
        }
    }
    text + &look.hint(&next(versions))
}

fn row(look: &Look, machine: &MachineVersion) -> Vec<Cell> {
    let version = match machine.version.as_deref() {
        None => "0.1.1 or older".to_owned(),
        Some("?") => "not known yet".to_owned(),
        Some(version) => clean(version),
    };
    let (tone, mark) = match machine.is_newest {
        true => (Tone::Good, ", newest"),
        false => (Tone::Warn, ""),
    };
    let away = look.since(machine.since);
    let state = match (machine.online, away.as_str()) {
        (true, _) => cell(Tone::Quiet, "online"),
        (false, "") => cell(Tone::Quiet, "away"),
        (false, away) => cell(Tone::Quiet, format!("away for {away}")),
    };
    let update = match &machine.update {
        Some(Update::Running) => cell(Tone::Move, "updating"),
        Some(Update::Failed(_)) => cell(Tone::Bad, "failed"),
        _ if machine.is_newest => "".into(),
        _ => match &machine.human {
            Some(human) => cell(Tone::Guest, format!("ask {human} to update")),
            None if machine.went_back => cell(Tone::Warn, "went back to this one"),
            None => "".into(),
        },
    };
    vec![
        cell(Tone::Strong, machine.machine.as_str()),
        cell(tone, format!("{version}{mark}")),
        state,
        match machine.waiting {
            0 => "".into(),
            waiting => cell(Tone::Warn, waiting.to_string()),
        },
        update,
    ]
}

/// What it means and what to do.
fn next(versions: &Versions) -> String {
    let lead = versions.about_lead().map(|lead| format!(" {lead}"));
    steps(versions) + &lead.unwrap_or_default()
}

fn steps(versions: &Versions) -> String {
    const MEANS: &str = "murmur works only between machines with the same version. Messages, \
                         answers and files wait until then, and none is lost.";
    let target = clean(&versions.target);
    let behind = versions.machines.iter().filter(|m| !m.is_newest);
    let own: Vec<_> = behind.filter(|machine| machine.human.is_none()).collect();
    if versions.running {
        return format!("{MEANS} The update runs. `murmur machines` shows how it goes.");
    }
    if own.is_empty() {
        return format!("{MEANS} Only their Human can update the others.");
    }
    let mut text = format!("{MEANS} `murmur update --everywhere` updates all to {target}.");
    if own.iter().any(|machine| !machine.online) {
        text += " A machine that is away does it when it is back.";
    }
    if let Some(back) = own.iter().find(|machine| machine.went_back) {
        let version = clean(back.version.as_deref().unwrap_or_default());
        text += &format!(
            " {} went back to {version}. To keep that, go back on the others as well: \
             `murmur update --version {version}` on each of them.",
            back.machine
        );
    }
    if !versions.later {
        text += " `murmur update --later` makes this small.";
    }
    text
}

/// For the list of what waits: in one line.
pub fn title(versions: &Versions) -> String {
    let behind = versions.machines.iter().filter(|m| !m.is_newest).count();
    let waiting: u32 = versions.machines.iter().map(|m| m.waiting).sum();
    let mut text = format!(
        "{TITLE}: {} {}",
        count(behind, "machine does not have", "machines do not have"),
        clean(&versions.target)
    );
    if waiting > 0 {
        text += &format!(", and {waiting} waiting");
    }
    text
}

/// A new version that nobody has said anything about yet.
pub fn open_notice(status: &Status) -> Option<&UpdateNotice> {
    let notice = status.update.as_ref()?;
    (status.versions.is_none() && notice.answer.is_none()).then_some(notice)
}

pub fn notice_title(notice: &UpdateNotice) -> String {
    format!("murmur {} is there", clean(&notice.release.version))
}

pub fn notice_view(look: &Look, notice: &UpdateNotice) -> String {
    let machines: Vec<_> = notice.machines.iter().map(ToString::to_string).collect();
    let mut text = indent(&format!("For {}.", machines.join(", ")), 2, look.width) + "\n";
    let notes = clean(&notice.release.notes);
    if !notes.is_empty() {
        text += &indent(&format!("What is new: {notes}"), 2, look.width);
        text += "\n";
    }
    text + &look.hint(
        "`murmur update --everywhere` installs it on all machines, `murmur update --later` asks \
         again in a day, and `murmur update --skip` leaves this one out.",
    )
}

/// Both of them, for the views that list everything that waits.
pub fn blocks(look: &Look, status: &Status) -> Vec<String> {
    let mut blocks = Vec::new();
    if let Some(versions) = &status.versions {
        let title = look.paint(Tone::Move, &format!("⇅ {}", title(versions)));
        let more = match versions.later {
            true => look.hint("Not now, as you said. `murmur machines` shows all about it."),
            false => view(look, versions),
        };
        blocks.push(format!("{title}\n{more}"));
    }
    if let Some(notice) = open_notice(status) {
        let title = look.paint(Tone::Title, &format!("↑ {}", notice_title(notice)));
        blocks.push(format!("{title}\n{}", notice_view(look, notice)));
    }
    blocks
}

pub fn check(status: &Status) -> Check {
    const NAME: &str = "Versions";
    let Some(versions) = &status.versions else {
        return Check::ok(NAME, false, "no machine is known to have another one");
    };
    let machines = versions.machines.iter().map(|machine| {
        let version = match machine.version.as_deref() {
            None => "0.1.1 or older".into(),
            Some("?") => "not known yet".into(),
            Some(version) => clean(version),
        };
        format!("{} has {version}", machine.machine)
    });
    let machines: Vec<_> = machines.collect();
    Check::warning(
        NAME,
        "versions.differ",
        format!("they differ: {}", machines.join(", ")),
        "messages, answers and files wait until all have the same",
        "murmur update --everywhere",
    )
}

/// What the Human says about the version that is offered now.
pub async fn answer(env: &mut Env, answer: UpdateAnswer) -> Outcome {
    if env.inside_claude {
        return Err(Refused::ByHand.into());
    }
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let offered = status.versions.as_ref().map(|versions| &versions.target);
    let offered = offered.or(status.update.as_ref().map(|notice| &notice.release.version));
    let Some(version) = offered.cloned() else {
        env.print("No version waits for an answer.")?;
        return Ok(exit::OK);
    };
    let done = match (&status.versions, answer) {
        (Some(_), _) => format!(
            "Saved. What waits for {} goes on waiting. `murmur update --everywhere` updates all.",
            clean(&version)
        ),
        (None, UpdateAnswer::Skip) => {
            format!("murmur {} is skipped, on every machine.", clean(&version))
        }
        (None, _) => format!(
            "Saved for every machine. murmur asks about {} again in a day.",
            clean(&version)
        ),
    };
    let ask = UpdateAsk::Answer { version, answer };
    let reply = daemon.perform(env, &Request::Updates(ask)).await?;
    finish(env, &reply, &done)
}
