//! A machine and its load, as text.

use murmur_core::Label;
use murmur_proto::{
    Charging, DiskKind, Heat, Known, Live, Pressure, Specs, Speed, Warning, WarningKind,
    WarningLimits,
};

use super::{bar, percent, share, sizes, told};
use crate::{
    look::{Look, Tone, duration},
    table::{cell, column, table},
    text::{bytes, clean},
};

const PROCESSES: usize = 10;

pub fn machine(look: &Look, name: Option<&Label>, specs: &Specs, live: &Live) -> String {
    let title = name.map_or("This machine", Label::as_str);
    let mut text = look.heading(title);
    text.push('\n');
    let mut line = |name: &str, value: String| {
        text += &format!(
            "{} {value}\n",
            look.paint(Tone::Quiet, &format!("{name:<12}"))
        );
    };
    let plain = |value: &Known<String>| told(value, |value| clean(value));
    line("Model", plain(&specs.model));
    let version = specs.version.value().map(|version| clean(version));
    let system = match version {
        Some(version) => format!("{} {version}", plain(&specs.system)),
        None => plain(&specs.system),
    };
    line("System", format!("{system}, {}", specs.architecture));
    line("Kernel", plain(&specs.kernel));
    let cores = match specs.cores.value() {
        Some(cores) => format!("{cores} cores, {} threads", specs.threads),
        None => format!("{} threads", specs.threads),
    };
    line("Processor", format!("{}, {cores}", plain(&specs.cpu)));
    let gpus = told(&specs.gpus, |gpus| {
        gpus.iter()
            .map(|gpu| clean(gpu))
            .collect::<Vec<_>>()
            .join(", ")
    });
    line("Graphics", gpus);
    let on = |started: &u64| duration(live.at.saturating_sub(*started) / 1000);
    line("On for", told(&specs.started, on));
    line("", String::new());

    let busy = |share: u16| match share {
        900.. => Tone::Bad,
        700.. => Tone::Warn,
        _ => Tone::Good,
    };
    let gauge =
        |share: u16, tone: Tone| format!("{} {:>6}", bar(look, share, tone), percent(share));
    let all = live.cpu.all;
    let load = told(&live.cpu.load, |load| {
        let load = load.map(|one| format!("{}.{:02}", one / 100, one % 100));
        format!("load {}", load.join(" "))
    });
    line("CPU", format!("{}  {load}", gauge(all, busy(all))));
    line("Each thread", cores_line(look, &live.cpu.cores));
    let memory = &live.memory;
    let used = share(memory.used, memory.total);
    let mut words = sizes(memory.used, memory.total);
    if let Some(cached) = memory.cached.value() {
        words += &format!(", {} cached", bytes(*cached));
    }
    words += match memory.pressure.value() {
        Some(Pressure::Warning) => ", under pressure",
        Some(Pressure::Critical) => ", under high pressure",
        _ => "",
    };
    line("Memory", format!("{}  {words}", gauge(used, busy(used))));
    for place in &live.swap.places {
        let used = share(place.used, place.total);
        let name = place.kind.words();
        let name = format!("{}{}", name[..1].to_uppercase(), &name[1..]);
        let sizes = sizes(place.used, place.total);
        line(&name, format!("{}  {sizes}", gauge(used, Tone::Title)));
    }
    if live.swap.places.is_empty() {
        line("Swap", "none".into());
    }
    for disk in &live.disks {
        let used = share(disk.used, disk.used + disk.available);
        let kind = match disk.kind {
            DiskKind::Ssd => ", SSD",
            DiskKind::Hdd => ", hard disk",
            DiskKind::Unknown => "",
        };
        let mut words = format!(
            "{}, {} free, {}{kind}",
            clean(&disk.place),
            bytes(disk.available),
            clean(&disk.file_system)
        );
        if let Some(purgeable) = disk.purgeable.value().filter(|bytes| **bytes > 0) {
            words += &format!(", {} can be freed by the system", bytes(*purgeable));
        }
        line("Disk", format!("{}  {words}", gauge(used, busy(used))));
    }
    let speed = |speed: &Speed, read: &str, written: &str| {
        let (one, other) = (bytes(speed.read), bytes(speed.written));
        format!("{one}/s {read}, {other}/s {written}")
    };
    line(
        "Disk speed",
        told(&live.disk_speed, |it| speed(it, "read", "written")),
    );
    for net in live.nets.iter().filter(|net| net.is_real) {
        let words = speed(&net.speed, "received", "sent");
        line("Network", format!("{}: {words}", clean(&net.name)));
    }
    line("Heat", told(&live.heat, |all| heat(all)));
    line(
        "Battery",
        told(&live.battery, |battery| {
            let state = match battery.state {
                Charging::Charging => ", charging",
                Charging::Discharging => ", not plugged in",
                Charging::Full => ", full",
                Charging::Idle => ", plugged in",
                Charging::Unknown => "",
            };
            let health = battery.health.value();
            let health =
                health.map(|health| format!(", holds {} of what it did", percent(*health)));
            percent(battery.charge) + state + &health.unwrap_or_default()
        }),
    );
    text += "\n";
    text += &processes(look, live);
    text.trim_end().to_owned()
}

fn cores_line(look: &Look, cores: &[u16]) -> String {
    const STEPS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
    let steps = cores
        .iter()
        .map(|core| STEPS[usize::from(*core / 126).min(7)]);
    look.paint(Tone::Title, &steps.collect::<String>())
}

/// The hottest one says the most. The page and the window show all.
fn heat(all: &[Heat]) -> String {
    let degrees = |heat: i32| format!("{} °C", (heat + 5) / 10);
    let Some(hottest) = all.iter().max_by_key(|heat| heat.now) else {
        return String::new();
    };
    let limit = hottest.high.or(hottest.critical);
    let limit = limit.map(|limit| format!(", hot from {}", degrees(limit)));
    format!(
        "{} at {}{}",
        degrees(hottest.now),
        clean(&hottest.name),
        limit.unwrap_or_default()
    )
}

fn processes(look: &Look, live: &Live) -> String {
    let mut text = String::new();
    if let Some(agents) = live.agents.value().filter(|agents| !agents.is_empty()) {
        let rows: Vec<_> = agents
            .iter()
            .map(|agent| {
                vec![
                    cell(Tone::Agent, agent.agent.as_str()),
                    percent(agent.cpu).into(),
                    bytes(agent.memory).into(),
                    agent.processes.to_string().into(),
                ]
            })
            .collect();
        let columns = [
            column("AGENT"),
            column("CPU"),
            column("MEMORY"),
            column("PROCESSES"),
        ];
        text += &table(look, &columns, &rows);
        text.push('\n');
    }
    let Known::Is(processes) = &live.processes else {
        return text + &format!("Processes: {}", told(&live.processes, |_| String::new()));
    };
    let rows: Vec<_> = processes
        .iter()
        .take(PROCESSES)
        .map(|process| {
            let agent = process.agent.as_ref().map_or("", Label::as_str);
            vec![
                clean(&process.name).into(),
                percent(process.cpu).into(),
                bytes(process.memory).into(),
                cell(Tone::Agent, agent),
            ]
        })
        .collect();
    let columns = [
        column("PROCESS"),
        column("CPU"),
        column("MEMORY"),
        column("AGENT").optional(1),
    ];
    text + &table(look, &columns, &rows)
}

pub fn warnings(look: &Look, limits: &WarningLimits, now: &[Warning]) -> String {
    let mut text = String::new();
    for warning in now {
        let about = clean(&warning.about);
        let words = match warning.kind {
            WarningKind::DiskFull => format!("The disk {about} is almost full"),
            WarningKind::TooHot => format!("Too hot at {about}"),
            WarningKind::MemoryShort => "Almost no memory left".into(),
            WarningKind::Other => "Something is wrong".into(),
        };
        let since = look.time(warning.since);
        text += &look.paint(Tone::Bad, &format!("! {words}, since {since}."));
        text.push('\n');
    }
    if now.is_empty() {
        text += "Nothing to warn about.\n";
    }
    let below = |share: u16, words: &str| match share {
        0 => "off".into(),
        share => format!("if less than {} {words}", percent(share)),
    };
    let disk = match limits.disk {
        0 => "off".into(),
        share => format!(
            "{}, and less than {}",
            below(share, "is free"),
            bytes(limits.disk_bytes)
        ),
    };
    let heat = if limits.heat {
        "if a part is as hot as it may be"
    } else {
        "off"
    };
    text += &format!(
        "\nThis machine warns you once:\n  Disk    {disk}\n  Memory  {}\n  Heat    {heat}",
        below(limits.memory, "is free")
    );
    text
}
