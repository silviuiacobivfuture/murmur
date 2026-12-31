//! What machines say about themselves, and terminals of them, made up. The numbers move, so
//! that a look at the page shows how that looks.

use murmur_core::Label;
use murmur_proto::*;

const GB: u64 = 1_000_000_000;

/// What the Human did with the machines.
#[derive(Default)]
pub struct Gauges {
    limits: WarningLimits,
    scan_began: Option<u64>,
    is_scanned: bool,
    forbidden: Vec<Label>,
    terminal: String,
}

/// What a machine with the present version says about itself.
pub fn present() -> Facts {
    Facts {
        version: env!("CARGO_PKG_VERSION").into(),
        ..Default::default()
    }
}

fn wave(at: u64, every: u64, from: u64, to: u64) -> u64 {
    let turn = (at % every) as f64 / every as f64 * std::f64::consts::TAU;
    let small = (at % (every / 7 + 1)) as f64 / (every / 7 + 1) as f64 * std::f64::consts::TAU;
    let share = 0.5 + 0.38 * turn.sin() + 0.12 * small.sin();
    from + ((to - from) as f64 * share) as u64
}

fn disk(place: &str, device: &str, total: u64, available: u64) -> Disk {
    Disk {
        place: place.into(),
        device: device.into(),
        file_system: "ext4".into(),
        kind: DiskKind::Ssd,
        removable: false,
        total,
        used: total - available,
        available,
        purgeable: Known::Missing(Missing::NotOnThisSystem),
    }
}

fn disks(name: &str) -> Vec<Disk> {
    match name {
        "build-box" => vec![
            disk("/", "/dev/nvme0n1p2", 500 * GB, 21 * GB),
            disk("/srv/builds", "/dev/sda1", 4000 * GB, 1900 * GB),
        ],
        _ => vec![disk("/", "/dev/nvme0n1p2", 1000 * GB, 412 * GB)],
    }
}

fn specs(name: &str) -> Specs {
    let is_mac = name == "laptop";
    let known = |text: &str| Known::Is(text.to_owned());
    Specs {
        family: if is_mac { Family::Macos } else { Family::Linux },
        system: known(if is_mac { "macOS" } else { "Arch Linux" }),
        version: known(if is_mac { "26.1" } else { "rolling" }),
        kernel: known(if is_mac { "25.1.0" } else { "6.18.2" }),
        architecture: if is_mac { "aarch64" } else { "x86_64" }.into(),
        model: Known::Missing(Missing::NotTold),
        cpu: known(if is_mac {
            "Apple M4"
        } else {
            "AMD Ryzen 9 9950X"
        }),
        cores: Known::Is(if is_mac { 10 } else { 16 }),
        threads: if is_mac { 10 } else { 32 },
        memory: 64 * GB,
        gpus: Known::Is(vec!["Radeon RX 9070".into()]),
        disks: disks(name),
        started: Known::Is(super::data::now() - 3 * 86_400_000),
        has_battery: is_mac,
    }
}

fn live(name: &str) -> Live {
    let at = super::data::now();
    let is_mac = name == "laptop";
    let busy = name == "build-box";
    let all = wave(at, 90_000, 80, if busy { 940 } else { 420 });
    let threads = if is_mac { 10 } else { 32 };
    let core = |n: u64| wave(at + n * 7_300, 60_000, 20, 1000) * (all + 200) / 1200;
    let net = |name: &str, is_real, to| NetLoad {
        name: name.into(),
        is_real,
        speed: Speed {
            read: wave(at, 40_000, 20_000, to),
            written: wave(at + 9_000, 50_000, 8_000, to / 3),
        },
    };
    let heat = |name: &str, now| Heat {
        name: name.into(),
        now,
        high: Some(950),
        critical: Some(1050),
    };
    let program = |id, name: &str, cpu, memory, agent: Option<&str>| Process {
        id,
        name: name.into(),
        cpu,
        memory,
        agent: agent.map(super::data::label),
    };
    let agents = match name {
        "station" => vec![("api-review", 212, 3), ("release-notes", 14, 1)],
        "build-box" => vec![("nightly", 612, 9)],
        _ => vec![("docs", 31, 2)],
    };
    Live {
        number: at / LIVE_EVERY_MILLIS,
        at,
        over_ms: LIVE_EVERY_MILLIS,
        cpu: Cpu {
            all: all as u16,
            cores: (0..threads).map(|n| core(n).min(1000) as u16).collect(),
            load: Known::Is([312, 280, 190]),
            megahertz: Known::Is(4350),
        },
        memory: Memory {
            total: 64 * GB,
            used: wave(at, 300_000, 21 * GB, 38 * GB),
            available: 64 * GB - wave(at, 300_000, 21 * GB, 38 * GB),
            cached: Known::Is(14 * GB),
            pressure: Known::Missing(Missing::NotOnThisSystem),
            stalled: Known::Is(2),
        },
        swap: Swap {
            kind: SwapKind::Swap,
            places: match is_mac {
                true => Vec::new(),
                false => vec![SwapPlace {
                    kind: SwapKind::Swap,
                    total: 16 * GB,
                    used: 2 * GB,
                }],
            },
        },
        disks: disks(name),
        disk_speed: Known::Is(Speed {
            read: wave(at, 30_000, 0, 90_000_000),
            written: wave(at + 4_000, 44_000, 0, 240_000_000),
        }),
        nets: vec![
            net("enp6s0", true, 9_000_000),
            net("tailscale0", false, 70_000),
        ],
        heat: match is_mac {
            true => Known::Missing(Missing::NotOnThisSystem),
            false => Known::Is(vec![
                heat("Processor", if busy { 968 } else { 612 }),
                heat("Disk nvme0", 447),
            ]),
        },
        battery: match is_mac {
            true => Known::Is(Battery {
                charge: 780,
                state: Charging::Discharging,
                health: Known::Is(940),
            }),
            false => Known::Missing(Missing::NotOnThisSystem),
        },
        gpus: Known::Missing(Missing::NotTold),
        processes: Known::Is(vec![
            program(4411, "rustc", 388, 2_900_000_000, Some(agents[0].0)),
            program(4502, "claude", 74, 640_000_000, Some(agents[0].0)),
            program(911, "firefox", 41, 3_100_000_000, None),
            program(733, "postgres", 12, 820_000_000, None),
        ]),
        agents: Known::Is(
            agents
                .into_iter()
                .map(|(agent, cpu, processes)| AgentLoad {
                    agent: super::data::label(agent),
                    cpu,
                    memory: u64::from(cpu) * 11_000_000,
                    processes,
                })
                .collect(),
        ),
    }
}

/// Of a day, with some hours in which the machine slept.
fn history(name: &str) -> Vec<Point> {
    let now = super::data::now();
    let busy = if name == "build-box" { 900 } else { 380 };
    let points = (1..MAX_POINTS as u64).rev();
    points
        .filter(|ago| !(610..790).contains(ago))
        .map(|ago| {
            let at = now - ago * POINT_EVERY_MILLIS;
            Point {
                at,
                cpu: wave(at, 21_000_000, 40, busy) as u16,
                memory: wave(at, 33_000_000, 300, 620) as u16,
                swap: wave(at, 80_000_000, 20, 130) as u16,
                heat: (name != "laptop").then(|| wave(at, 21_000_000, 420, busy + 80) as i32),
                net: Speed {
                    read: wave(at, 9_000_000, 10_000, 8_000_000),
                    written: wave(at, 7_000_000, 4_000, 2_600_000),
                },
                disk: Some(Speed {
                    read: wave(at, 5_000_000, 0, 60_000_000),
                    written: wave(at, 6_100_000, 0, 150_000_000),
                }),
                disk_full: if name == "build-box" { 958 } else { 588 },
            }
        })
        .collect()
}

type Tree = &'static [(&'static str, u64, Option<GroupKind>, &'static [(&'static str, u64)])];
const TREE: Tree = &[
    (
        "home",
        214,
        None,
        &[
            ("ann", 201),
            ("shared <b>& more</b>", 9),
            ("lost+found", 4),
        ],
    ),
    (
        "var",
        118,
        None,
        &[("lib", 88), ("cache", 17), ("log", 11), ("tmp", 2)],
    ),
    (
        "usr",
        41,
        Some(GroupKind::System),
        &[("lib", 27), ("share", 9), ("bin", 5)],
    ),
    (
        "opt",
        23,
        Some(GroupKind::System),
        &[("android", 16), ("cuda", 7)],
    ),
    ("srv", 12, None, &[("git", 12)]),
    ("swapfile", 8, None, &[]),
    ("boot", 1, Some(GroupKind::System), &[("initramfs.img", 1)]),
];

fn part(name: &str, size: u64, kind: Option<GroupKind>, parts: Vec<Part>) -> Part {
    Part {
        name: name.into(),
        size: size * GB,
        files: size * 1_311 + 1,
        is_file: matches!(name, "swapfile" | "initramfs.img"),
        kind,
        unreadable: name == "lost+found",
        more: !parts.is_empty(),
        parts,
    }
}

fn found(under: &[String]) -> Option<Found> {
    let inner = |inside: &[(&str, u64)]| {
        let parts = inside.iter().map(|(name, size)| Part {
            more: true,
            ..part(name, *size, None, Vec::new())
        });
        parts.collect::<Vec<_>>()
    };
    let all = TREE
        .iter()
        .map(|(name, size, kind, inside)| part(name, *size, *kind, inner(inside)));
    let shown = match under {
        [] => part("/", 421, None, all.collect()),
        [first, rest @ ..] => {
            let mut one = all.into_iter().find(|part| part.name == *first)?;
            for name in rest {
                one = one.parts.into_iter().find(|part| part.name == *name)?;
                let (large, small) = (one.size * 3 / 5, one.size / 4);
                let names = [
                    ("target", large, GroupKind::Builds),
                    ("Downloads", small, GroupKind::Downloads),
                ];
                one.parts = names
                    .map(|(name, size, kind)| Part {
                        size,
                        ..part(name, 1, Some(kind), Vec::new())
                    })
                    .into();
            }
            one
        }
    };
    let group = |kind, size: u64, count, largest: &str| Group {
        kind,
        size: size * GB,
        count,
        largest: vec![(largest.into(), size * GB / 2)],
    };
    Some(Found {
        place: "/".into(),
        at: super::data::now() - 420_000,
        took_ms: 74_000,
        measure: Measure::OnDisk,
        used: Some(479 * GB),
        part: shown,
        unreadable: 3,
        unreadable_places: vec!["/root".into(), "/var/lib/private".into()],
        groups: vec![
            group(GroupKind::Builds, 96, 14, "/home/ann/code/shop/target"),
            group(GroupKind::Containers, 61, 3, "/var/lib/docker"),
            group(
                GroupKind::Libraries,
                22,
                31,
                "/home/ann/code/web/node_modules",
            ),
            group(GroupKind::Trash, 6, 1, "/home/ann/.local/share/Trash"),
        ],
    })
}

fn scan(gauges: &mut Gauges, ask: &DiskAsk) -> MachineReply {
    let now = super::data::now();
    let mut under = &Vec::new();
    match ask {
        DiskAsk::Scan { .. } => gauges.scan_began = Some(now),
        DiskAsk::Stop => gauges.scan_began = None,
        DiskAsk::Show { under: asked, .. } => under = asked,
    }
    if gauges.scan_began.is_some_and(|began| now - began > 9_000) {
        (gauges.scan_began, gauges.is_scanned) = (None, true);
    }
    let running = gauges.scan_began.map(|since| Progress {
        place: "/".into(),
        since,
        files: (now - since) * 61,
        size: (now - since) * 52_000_000,
        of: Some(479 * GB),
    });
    MachineReply::Disk(DiskScan {
        running,
        places: Vec::new(),
        found: gauges.is_scanned.then(|| found(under)).flatten(),
    })
}

fn warnings(gauges: &Gauges, name: &str) -> MachineReply {
    let since = super::data::now() - 2_500_000;
    let warning = |kind, about: &str| Warning {
        kind,
        about: about.into(),
        since,
    };
    MachineReply::Warnings {
        limits: gauges.limits.clone(),
        now: match name {
            "build-box" => vec![
                warning(WarningKind::DiskFull, "/"),
                warning(WarningKind::TooHot, "Processor"),
            ],
            _ => Vec::new(),
        },
    }
}

pub fn about(gauges: &mut Gauges, ask: &MachineAsk) -> Reply {
    let name = ask.machine.as_ref().map_or("station", Label::as_str);
    if name == "tablet" {
        return failed("machine.outdated", "murmur on tablet is too old for this");
    }
    Reply::Machine(match &ask.about {
        MachineTopic::Specs => MachineReply::Specs(specs(name)),
        MachineTopic::Live { .. } => MachineReply::Live(live(name)),
        MachineTopic::History => MachineReply::History(history(name)),
        MachineTopic::Disk(ask) => scan(gauges, ask),
        MachineTopic::Warnings => warnings(gauges, name),
        MachineTopic::SetWarnings(limits) => {
            gauges.limits = limits.clone();
            warnings(gauges, name)
        }
    })
}

fn failed(code: &str, message: &str) -> Reply {
    Reply::Failed(Failure {
        code: code.into(),
        message: message.into(),
        why: "this is only a test".into(),
        fix: "nothing to do".into(),
    })
}

const HELLO: &str = "\x1b[1;32mann@build-box\x1b[0m:\x1b[1;34m~/code/shop\x1b[0m$ ls --color\r\n\
    \x1b[1;34mcrates\x1b[0m  \x1b[1;34mdocs\x1b[0m  Cargo.toml  \x1b[1;32mbuild.sh\x1b[0m  README.md\r\n\
    \x1b[1;32mann@build-box\x1b[0m:\x1b[1;34m~/code/shop\x1b[0m$ git status -sb\r\n\
    ## \x1b[32mnext\x1b[m...\x1b[31morigin/next\x1b[m\r\n \x1b[31mM\x1b[m crates/api/src/routes.rs\r\n\
    \x1b[1;32mann@build-box\x1b[0m:\x1b[1;34m~/code/shop\x1b[0m$ ";

pub fn ssh(gauges: &mut Gauges, ask: &SshAsk) -> Reply {
    match ask {
        SshAsk::Look { machine } => {
            let is_mac = machine.as_str() == "laptop";
            Reply::Ssh(SshInfo {
                machine: machine.clone(),
                address: None,
                user: "ann".into(),
                port: 22,
                host_keys: Vec::new(),
                server: (!is_mac).then(|| "OpenSSH_10.2".into()),
                system: if is_mac { "macos" } else { "linux" }.into(),
                allowed: !gauges.forbidden.contains(machine),
                is_paused: false,
                problem: None,
            })
        }
        SshAsk::Allow {
            machine, allowed, ..
        } => {
            gauges.forbidden.retain(|one| one != machine);
            if !allowed {
                gauges.forbidden.push(machine.clone());
            }
            Reply::Done
        }
        SshAsk::Terminal { act, .. } => Reply::Terminal(terminal(&mut gauges.terminal, act)),
        _ => Reply::Done,
    }
}

/// It writes back what is typed, as a shell does.
fn terminal(said: &mut String, act: &TerminalAsk) -> TerminalReply {
    match act {
        TerminalAsk::Open { .. } => {
            *said = HELLO.into();
            return TerminalReply::Opened {
                id: "t".repeat(32),
                user: "ann".into(),
            };
        }
        TerminalAsk::Read { after, .. } => {
            let from = (*after as usize).min(said.len());
            return TerminalReply::Said(TerminalSaid {
                text: said[from..].into(),
                next: said.len() as u64,
                ended: said.ends_with("exit\r\n$ "),
                locked: false,
            });
        }
        TerminalAsk::Write { text, .. } => *said += &text.replace('\r', "\r\n$ "),
        _ => {}
    }
    TerminalReply::Done
}
