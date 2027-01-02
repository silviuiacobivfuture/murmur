//! `murmur reach` and `murmur why`: how the machines of the Human are, who reaches whom,
//! and why one is gone.

use murmur_core::Label;
use murmur_proto::{LogAsk, ReachRow, Reached, Reply, Request, Signs, WhyGone};

use super::Outcome;
use crate::{
    CliError, Env,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    table::{Cell, cell, column, table},
    text::{bytes, clean, wrap},
};

pub async fn reach(env: &mut Env) -> Outcome {
    let ask = LogAsk::Reaches {
        claude_session: None,
    };
    let reply = Daemon::connect(env)
        .await?
        .request(env, &Request::Log(ask))
        .await?;
    let Reply::Reaches { machines } = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let text = view(&env.look(), machines);
    env.print(&text)?;
    Ok(exit::OK)
}

pub async fn why(env: &mut Env, machine: String) -> Outcome {
    let machine: Label = machine.parse()?;
    let ask = Request::Log(LogAsk::Why { machine });
    let reply = Daemon::connect(env).await?.request(env, &ask).await?;
    let Reply::WhyGone(why) = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let text = reason(&env.look(), why);
    env.print(&text)?;
    Ok(exit::OK)
}

fn view(look: &Look, machines: &[ReachRow]) -> String {
    if machines.len() < 2 {
        return look.hint(
            "You have no other machine yet. `murmur setup` on another computer connects it.",
        );
    }
    let mut text = look.heading("Who reaches whom");
    let rows: Vec<Vec<Cell>> = machines.iter().flat_map(|row| pairs(look, row)).collect();
    let columns = [
        column("FROM"),
        column("TO"),
        column("STATE"),
        column("DELAY"),
        column("LOST").optional(2),
        column("WAY").optional(1),
        column("FOR").optional(3),
    ];
    text += &table(look, &columns, &rows);
    text += "\n";
    text += &look.heading("How the machines are");
    let rows: Vec<Vec<Cell>> = machines.iter().map(|row| signs(look, row)).collect();
    let columns = [
        column("MACHINE"),
        column("SEEN"),
        column("CPU"),
        column("MEMORY"),
        column("DISK"),
        column("HEAT").optional(1),
        column("BATTERY").optional(2),
        column("MURMUR").optional(3),
    ];
    text += &table(look, &columns, &rows);
    let gone = machines.iter().skip(1);
    let gone = gone.filter(|row| row.to.is_empty());
    for row in gone {
        text += &look.hint(&format!(
            "{0} says nothing now. `murmur why {0}` tells what is known.",
            row.machine
        ));
    }
    text
}

fn pairs(look: &Look, row: &ReachRow) -> Vec<Vec<Cell>> {
    let one = |to: &Label, how: &Reached| {
        let (word, tone) = match how.reached {
            true => ("✓ reaches it", Tone::Good),
            false => ("✗ does not", Tone::Bad),
        };
        let delay = how.micros.map(|micros| match micros {
            0..1000 => "< 1 ms".into(),
            micros => format!("{} ms", micros / 1000),
        });
        let way = match how.direct {
            Some(true) => "direct".into(),
            Some(false) => "through a relay".into(),
            None => clean(&how.code),
        };
        vec![
            row.machine.to_string().into(),
            to.to_string().into(),
            cell(tone, word),
            delay.unwrap_or_default().into(),
            share(how.loss).into(),
            way.into(),
            cell(Tone::Quiet, look.since(how.since)),
        ]
    };
    row.to.iter().map(|it| one(&it.to, &it.how)).collect()
}

fn signs(look: &Look, row: &ReachRow) -> Vec<Cell> {
    let seen = match row.at {
        Some(at) if look.now.saturating_sub(at) < 60_000 => "now".into(),
        Some(at) => format!("{} ago", look.since(at)),
        None => "not yet".into(),
    };
    let mut cells = vec![row.machine.to_string().into(), cell(Tone::Quiet, seen)];
    let Some(signs) = &row.signs else {
        cells.extend((0..6).map(|_| cell(Tone::Quiet, "")));
        return cells;
    };
    let Signs {
        cpu, memory, disk, ..
    } = *signs;
    let bad = |is_bad: bool| if is_bad { Tone::Bad } else { Tone::Plain };
    let heat = signs.heat.map(|heat| format!("{} °C", heat / 10));
    let battery = signs.battery.map(|left| format!("{left}%"));
    cells.extend([
        share(cpu).into(),
        cell(bad(signs.is_memory_full()), share(memory)),
        cell(bad(signs.is_disk_full()), share(disk)),
        cell(bad(signs.too_hot), heat.unwrap_or_default()),
        cell(bad(signs.is_battery_empty()), battery.unwrap_or_default()),
        cell(Tone::Quiet, bytes(signs.own_memory)),
    ]);
    cells
}

fn share(tenths: u16) -> String {
    format!("{}%", (tenths + 5) / 10)
}

fn reason(look: &Look, why: &WhyGone) -> String {
    let tone = match &why.gone {
        None => Tone::Good,
        Some(gone) if gone.is_fault() => Tone::Bad,
        Some(_) => Tone::Warn,
    };
    let since = match why.since {
        0 => String::new(),
        since => format!(", for {}", look.since(since)),
    };
    let mut text = format!("{}{since}\n", look.paint(tone, &clean(&why.what)));
    let mut part = |words: &str| {
        for line in wrap(&clean(words), look.width) {
            text += &format!("{line}\n");
        }
    };
    part(&why.means);
    if why.gone.is_some() {
        part(&format!("What to do: {}", why.next));
    }
    if !why.facts.is_empty() {
        text += "\n";
        text += &look.heading("What was seen");
        for fact in &why.facts {
            for (index, line) in wrap(&clean(fact), look.width.map(|it| it.saturating_sub(4)))
                .iter()
                .enumerate()
            {
                let mark = if index == 0 { "-" } else { " " };
                text += &format!("  {mark} {line}\n");
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use murmur_proto::{Gone, ReachCell};

    use super::*;

    fn look() -> Look {
        Look {
            color: false,
            shades: false,
            width: None,
            now: 1_000_000,
            zone: jiff::tz::TimeZone::UTC,
        }
    }

    fn row(machine: &str, to: &str, reached: bool) -> ReachRow {
        ReachRow {
            machine: machine.parse().unwrap(),
            at: Some(990_000),
            signs: Some(Signs {
                at: 1,
                memory: 980,
                disk: 420,
                ..Signs::default()
            }),
            to: vec![ReachCell {
                to: to.parse().unwrap(),
                how: Reached {
                    machine: murmur_core::MachineId([2; 32]),
                    reached,
                    micros: reached.then_some(12_000),
                    loss: 0,
                    direct: reached.then_some(false),
                    since: 0,
                    code: String::new(),
                },
            }],
        }
    }

    #[test]
    fn each_direction_has_its_own_line_and_a_sign_beside_the_colour() {
        let rows = [row("desk", "laptop", true), row("laptop", "desk", false)];
        let text = view(&look(), &rows);
        let line = |start: &str| text.lines().find(|line| line.starts_with(start)).unwrap();
        let there = line("desk");
        assert!(
            there.contains("✓ reaches it") && there.contains("12 ms"),
            "{text}"
        );
        assert!(there.contains("through a relay"), "{text}");
        assert!(line("laptop").contains("✗ does not"), "{text}");
        assert!(text.contains("98%") && text.contains("42%"), "{text}");
    }

    #[test]
    fn a_machine_that_is_gone_points_to_why() {
        let mut gone = row("laptop", "desk", false);
        gone.to.clear();
        let text = view(&look(), &[row("desk", "laptop", false), gone]);
        assert!(text.contains("`murmur why laptop`"), "{text}");
        let alone = view(&look(), &[row("desk", "laptop", false)]);
        assert!(alone.contains("no other machine yet"), "{alone}");
    }

    #[test]
    fn a_cause_comes_with_its_facts() {
        let words = Gone::MemoryFull.words(&"shop".parse().unwrap());
        let text = reason(
            &look(),
            &WhyGone {
                machine: "shop".parse().unwrap(),
                gone: Some(Gone::MemoryFull),
                since: 400_000,
                what: words.what,
                means: words.means,
                next: words.next,
                facts: vec!["Its last signs: memory 98 %.".into()],
            },
        );
        assert!(
            text.starts_with("shop does not answer, for 10m\n"),
            "{text}"
        );
        assert!(text.contains("What to do: ") && text.contains("  - Its last signs"));
    }
}
