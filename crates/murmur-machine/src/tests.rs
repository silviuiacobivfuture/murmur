//! Samples of three systems, and what this one says.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::{fs, time::Duration};

use murmur_proto::{Charging, Known, Missing, Pressure, SwapKind};

use crate::{
    Meter,
    disks::Mount,
    linux,
    load::{self, Raw},
    macos, specs, windows,
};

fn sample(files: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    root
}

#[test]
fn linux_memory_and_swap() {
    let root = sample(&[
        (
            "proc/meminfo",
            "MemTotal: 16000 kB\nBuffers: 100 kB\nCached: 5000 kB\nSwapCached: 7 kB\n\
             Shmem: 600 kB\nSReclaimable: 500 kB\n",
        ),
        (
            "proc/swaps",
            "Filename\tType\tSize\tUsed\tPriority\n/swap\\040file file 2000 500 -2\n\
             /dev/zram0 partition 1000 10 100\n",
        ),
        (
            "proc/pressure/memory",
            "some avg10=12.34 avg60=1.00 avg300=0.00 total=5\nfull avg10=0.00 avg60=0 avg300=0 total=1\n",
        ),
    ]);
    assert_eq!(linux::cached(root.path()), Some(5000 * 1024));
    assert_eq!(linux::stalled(root.path()), Some(123));
    let swap = linux::swap(root.path());
    let places: Vec<_> = swap
        .places
        .iter()
        .map(|one| (one.kind, one.total, one.used))
        .collect();
    let expected = [
        (SwapKind::Swap, 2000 * 1024, 500 * 1024),
        (SwapKind::Zram, 1000 * 1024, 10 * 1024),
    ];
    assert_eq!(places, expected);
    // A system without any of it says so, and not 0.
    let empty = sample(&[]);
    assert_eq!(linux::cached(empty.path()), None);
    assert_eq!(linux::stalled(empty.path()), None);
    assert!(linux::swap(empty.path()).places.is_empty());
}

#[test]
fn linux_heat_battery_disks_and_graphics() {
    let hwmon = "sys/class/hwmon/hwmon0";
    let cell = "sys/class/power_supply/BAT0";
    let mouse = "sys/class/power_supply/hidpp";
    let card = "sys/class/drm/card1";
    let file = |folder: &str, name: &str| format!("{folder}/{name}");
    let files = [
        (file(hwmon, "name"), "coretemp"),
        (file(hwmon, "temp1_input"), "68000"),
        (file(hwmon, "temp1_max"), "100000"),
        (file(hwmon, "temp1_crit"), "105000"),
        (file(hwmon, "temp1_label"), "Package id 0"),
        // Broken sensors say such things.
        (file(hwmon, "temp2_input"), "-273150"),
        (file(hwmon, "temp3_input"), "40000"),
        (file(hwmon, "temp3_crit"), "65261850"),
        (file(cell, "type"), "Battery"),
        (file(cell, "capacity"), "81"),
        (file(cell, "status"), "Discharging"),
        (file(cell, "energy_full"), "45000000"),
        (file(cell, "energy_full_design"), "60000000"),
        (file(mouse, "type"), "Battery"),
        (file(mouse, "scope"), "Device"),
        (file(mouse, "capacity"), "3"),
        ("sys/block/sda/device/model".into(), "x"),
        ("sys/block/sda/stat".into(), "5 0 100 1 6 0 200 1 0 1 1"),
        ("sys/block/dm-0/stat".into(), "5 0 900 1 6 0 900 1 0 1 1"),
        (file(card, "device/vendor"), "0x1002"),
        (file(card, "device/device"), "0x744c"),
        (file(card, "device/gpu_busy_percent"), "37"),
        ("sys/class/drm/card1-DP-1/device/vendor".into(), "0x1002"),
        (
            "usr/share/hwdata/pci.ids".into(),
            "1000  Other\n\t744c  Wrong\n1002  AMD/ATI\n\t744c  Navi 31 [Radeon RX 7900 XTX]\n",
        ),
    ];
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), *text))
        .collect();
    let root = sample(&files);
    let heat = linux::heat(root.path());
    assert_eq!(heat.len(), 2, "{heat:?}");
    assert_eq!(heat[0].name, "coretemp Package id 0");
    assert_eq!(
        (heat[0].now, heat[0].high, heat[0].critical),
        (680, Some(1000), Some(1050))
    );
    assert_eq!((heat[1].now, heat[1].critical), (400, None));
    let battery = linux::battery(root.path()).unwrap();
    assert_eq!(
        (battery.charge, battery.state),
        (810, Charging::Discharging)
    );
    assert_eq!(battery.health, Known::Is(750));
    assert_eq!(linux::disk_bytes(root.path()), Some((100 * 512, 200 * 512)));
    let gpus = linux::gpus(root.path());
    assert_eq!(gpus.len(), 1);
    assert_eq!(gpus[0].name, "AMD Radeon RX 7900 XTX");
    assert_eq!(gpus[0].busy, Known::Is(370));
    assert_eq!(gpus[0].memory, Known::Missing(Missing::NotTold));

    let empty = sample(&[("sys/class/thermal/thermal_zone0/temp", "51000")]);
    assert_eq!(linux::heat(empty.path())[0].now, 510);
    assert_eq!(linux::battery(empty.path()), None);
    assert_eq!(linux::disk_bytes(empty.path()), None);
}

#[test]
fn linux_mounts() {
    let text = "36 1 259:2 / / rw - ext4 /dev/nvme0n1p2 rw\n\
        37 36 0:25 / /home/ann/my\\040server rw shared:1 - fuse.sshfs ann@server:/ rw\n\
        38 36 0:26 / /net rw - nfs4 server:/ rw\n\
        39 36 7:1 / /snap/x ro - squashfs /dev/loop1 ro\n\
        40 36 8:1 /inner /data rw - btrfs /dev/sdb1 rw\n\
        41 36 0:5 / /proc rw - proc proc rw\n\
        42 36 0:44 / /tank/a rw - zfs tank/a rw\n";
    let mounts = Mount::all(text);
    assert_eq!(mounts.len(), 7);
    assert_eq!(mounts[1].place, "/home/ann/my server");
    let disks: Vec<_> = mounts.iter().filter(|mount| mount.is_disk()).collect();
    let names: Vec<_> = disks
        .iter()
        .map(|mount| (mount.place.as_str(), mount.disk()))
        .collect();
    let expected = [
        ("/", "/dev/nvme0n1p2"),
        ("/data", "/dev/sdb1"),
        ("/tank/a", "tank"),
    ];
    assert_eq!(names, expected);
}

#[test]
fn macos_says() {
    let text = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\n\
        Pages free:                               12345.\n\
        File-backed pages:                       200000.\n";
    assert_eq!(macos::cached(text), Some(200_000 * 16_384));
    assert_eq!(macos::cached(""), None);
    assert_eq!(macos::pressure("2\n"), Some(Pressure::Warning));
    assert_eq!(macos::pressure(""), None);
    let own_chip = "+-o AppleSmartBattery  <class AppleSmartBattery>\n    {\n\
        \x20     \"AppleRawMaxCapacity\" = 4500\n      \"CurrentCapacity\" = 83\n\
        \x20     \"MaxCapacity\" = 100\n      \"DesignCapacity\" = 5000\n\
        \x20     \"IsCharging\" = No\n      \"ExternalConnected\" = Yes\n\
        \x20     \"FullyCharged\" = No\n    }\n";
    let battery = macos::battery(own_chip).unwrap();
    assert_eq!((battery.charge, battery.state), (830, Charging::Idle));
    assert_eq!(battery.health, Known::Is(900));
    // A Mac mini says nothing at all.
    assert_eq!(macos::battery(""), None);
}

#[test]
fn windows_says() {
    let battery = windows::battery("\r\n64 1\r\n").unwrap();
    assert_eq!(
        (battery.charge, battery.state),
        (640, Charging::Discharging)
    );
    assert_eq!(windows::battery("100 3").unwrap().state, Charging::Full);
    assert_eq!(windows::battery("\r\n"), None);
}

#[test]
fn processes_belong_to_the_agent_that_started_them() {
    let raw = |id: u32, parent: Option<u32>, cpu: f32, memory: u64| Raw {
        id,
        parent,
        name: format!("p{id}"),
        cpu,
        memory,
    };
    let mut all = vec![
        raw(1, None, 0.0, 10),
        raw(10, Some(1), 5.0, 100),
        raw(11, Some(10), 20.0, 200),
        raw(12, Some(11), 1.0, 300),
        // Numbers can be used again, so this must end.
        raw(20, Some(21), 1.5, 5),
        raw(21, Some(20), 0.0, 5),
    ];
    all.extend((100..150).map(|id| raw(id, Some(1), 0.1, 1)));
    let agent: murmur_core::Label = "api".parse().unwrap();
    let (processes, agents) = load::sort(&all, &[(10, agent.clone())]);
    assert_eq!(agents.len(), 1);
    assert_eq!(
        (agents[0].cpu, agents[0].memory, agents[0].processes),
        (260, 600, 3)
    );
    assert_eq!(processes[0].id, 11);
    assert_eq!(processes[0].agent, Some(agent));
    assert!(
        processes
            .iter()
            .any(|one| one.id == 20 && one.agent.is_none())
    );
    assert!((10..=20).contains(&processes.len()), "{}", processes.len());
}

/// The same that `sysinfo` tells on macOS and Windows works here too.
#[cfg(target_os = "linux")]
#[test]
fn the_code_for_other_systems_runs() {
    let disks = crate::other::disks();
    for disk in &disks {
        assert!(disk.used + disk.available <= disk.total, "{disk:?}");
    }
    crate::other::heat();
    crate::other::Traffic::new().since();
}

#[test]
fn this_machine_is_measured() {
    let specs = specs();
    assert!(specs.threads > 0 && specs.memory > 0, "{specs:?}");
    let mut meter = Meter::default();
    meter.watch();
    std::thread::sleep(Duration::from_millis(400));
    let own = std::process::id();
    let live = meter.live(1, 2, &[(own, "me".parse().unwrap())]);
    assert_eq!(live.cpu.cores.len(), specs.threads as usize);
    assert!(live.memory.used <= live.memory.total);
    assert!(live.over_ms >= 400);
    assert_eq!(live.agents.value().unwrap()[0].agent.as_str(), "me");
    let (point, _) = meter.point(3);
    assert!(point.memory > 0 && point.cpu <= 1000, "{point:?}");
    meter.rest();
    let live = meter.live(2, 4, &[]);
    assert_eq!(live.processes, Known::Missing(Missing::Failed));
}

/// Compared with the numbers of the system itself.
#[cfg(target_os = "linux")]
#[test]
fn memory_is_what_the_system_says() {
    let text = fs::read_to_string("/proc/meminfo").unwrap();
    let field = |name: &str| {
        let line = text
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .unwrap();
        let number = line.split_whitespace().next().unwrap();
        number.parse::<u64>().unwrap() * 1024
    };
    let (_, reading) = Meter::default().point(1);
    assert_eq!(reading.memory.total, field("MemTotal:"));
    let free = field("MemAvailable:");
    assert!(reading.memory.available.abs_diff(free) < free / 5);
    let root = std::path::Path::new("/");
    if let Some((total, used, available)) = crate::disks::linux::space(root) {
        assert!(used + available <= total);
    }
}
