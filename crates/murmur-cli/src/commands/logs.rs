//! `murmur logs`: what murmur did and what failed, on all machines of the Human.

use murmur_core::Label;
use murmur_proto::{LogAsk, LogLevel, LogRecord, LogWanted, MachineLog, Reply, Request};

use super::Outcome;
use crate::{
    CliError, Env,
    args::{Logs, OnOff},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    text::{clean, wrap},
};

pub async fn run(env: &mut Env, args: Logs) -> Outcome {
    if let Some(agents) = args.agents {
        return allow(env, agents == OnOff::On).await;
    }
    let machines: Result<Vec<Label>, _> = args.machines.iter().map(|name| name.parse()).collect();
    let limit = usize::from(args.limit);
    let wanted = LogWanted {
        parts: args.parts.iter().map(|part| part.part()).collect(),
        level: Some(args.level.level()),
        since: args
            .since
            .map_or(0, |ago| env.look().now.saturating_sub(ago)),
        text: args.text.unwrap_or_default(),
        limit,
        ..LogWanted::default()
    };
    let mut daemon = Daemon::connect(env).await?;
    let ask = LogAsk::Read {
        machines: machines?,
        wanted,
        follow: false,
    };
    let reply = daemon.request(env, &Request::Log(ask)).await?;
    let Reply::Log { machines } = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let text = text(&env.look(), machines, limit);
    env.print(&text)?;
    Ok(exit::OK)
}

async fn allow(env: &mut Env, allowed: bool) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let ask = Request::Log(LogAsk::SetAgents { allowed });
    let reply = daemon.request(env, &ask).await?;
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    env.note(match allowed {
        true => "Your agents may read the log, on all your machines. Each reading is in the log.",
        false => "Your agents may not read the log any more, on all your machines.",
    });
    Ok(exit::OK)
}

/// Newest last, next to the prompt.
fn text(look: &Look, machines: &[MachineLog], limit: usize) -> String {
    let mut all: Vec<(u64, &Label, &LogRecord)> = Vec::new();
    for log in machines {
        let here = |at: u64| at.saturating_add_signed(log.ahead.saturating_neg());
        let records = log.records.iter();
        all.extend(records.map(|record| (here(record.at), &log.machine, record)));
    }
    all.sort_by_key(|(at, _, record)| (*at, record.number));
    let older = all.len().saturating_sub(limit);
    let mut text = String::new();
    for (at, machine, record) in &all[older..] {
        text += &line(look, *at, machine, record);
    }
    if all.is_empty() {
        text += "Nothing in the log fits.\n";
    }
    for log in machines {
        if let Some(why) = &log.why {
            let words = match log.records.is_empty() {
                true => format!("No log from {}: {}. {}.", log.machine, why.message, why.fix),
                false => format!(
                    "{} does not answer: {}. You see what it sent before: warnings, errors, \
                     starts and stops.",
                    log.machine, why.message
                ),
            };
            text += &format!("{}\n", look.hint(&clean(&words)));
        }
        if log.ahead != 0 {
            let way = if log.ahead > 0 { "ahead" } else { "behind" };
            let words = format!(
                "The clock of {} is {} s {way}. The times here are corrected.",
                log.machine,
                log.ahead.unsigned_abs() / 1000
            );
            text += &format!("{}\n", look.hint(&words));
        }
    }
    text
}

fn line(look: &Look, at: u64, machine: &Label, record: &LogRecord) -> String {
    let (word, tone) = match record.level {
        LogLevel::Detail => ("detail", Tone::Quiet),
        LogLevel::Info => ("info", Tone::Plain),
        LogLevel::Warning => ("warning", Tone::Warn),
        LogLevel::Error => ("error", Tone::Bad),
    };
    let mut head = format!("{}  {machine}  {}", look.time(at), look.paint(tone, word));
    if let Some(peer) = &record.peer {
        head += &format!("  with {peer}");
    }
    if let Some(room) = &record.room {
        head += &format!("  room {}", clean(room));
    }
    let mut body = clean(&record.says());
    if record.times > 1 {
        body += &format!(" ({} times)", record.times);
    }
    if !record.code.is_empty() {
        body += &format!(" [{}]", clean(&record.code));
    }
    let mut text = format!("{head}\n");
    for part in wrap(&body, look.width.map(|width| width.saturating_sub(2))) {
        text += &format!("  {part}\n");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look() -> Look {
        Look {
            color: false,
            shades: false,
            width: None,
            now: 0,
            zone: jiff::tz::TimeZone::UTC,
        }
    }

    fn record(at: u64, text: &str) -> LogRecord {
        serde_json::from_value(serde_json::json!({
            "at": at, "level": "error", "part": "files", "text": text, "code": "store.full",
            "times": 3, "peer": "desk", "room": "home",
        }))
        .unwrap()
    }

    fn log(machine: &str, ahead: i64, records: Vec<LogRecord>) -> MachineLog {
        MachineLog {
            machine: machine.parse().unwrap(),
            records,
            ahead,
            why: None,
        }
    }

    #[test]
    fn records_of_all_machines_are_in_the_order_in_which_they_happened() {
        let machines = [
            log(
                "laptop",
                0,
                vec![record(1_000, "first"), record(90_000, "third")],
            ),
            // Its clock is a minute ahead.
            log("desk", 60_000, vec![record(70_000, "second")]),
        ];
        let look = look();
        let all = text(&look, &machines, 50);
        let at = |word: &str| all.find(word).unwrap();
        assert!(
            at("first") < at("second") && at("second") < at("third"),
            "{all}"
        );
        assert!(
            all.contains("laptop  error  with desk  room home\n  first (3 times) [store.full]")
        );
        assert!(all.contains("The clock of desk is 60 s ahead. The times here are corrected."));

        let newest = text(&look, &machines, 1);
        assert!(
            newest.contains("third") && !newest.contains("second"),
            "{newest}"
        );
    }

    #[test]
    fn a_machine_without_a_log_says_why() {
        let mut off = log("desk", 0, Vec::new());
        off.why = Some(murmur_proto::Failure {
            code: "net.unreachable".into(),
            message: "desk is off".into(),
            why: "w".into(),
            fix: "start it".into(),
        });
        let text = text(&look(), &[off], 5);
        assert!(
            text.contains("No log from desk: desk is off. start it."),
            "{text}"
        );
    }
}
