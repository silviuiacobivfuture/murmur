//! `murmur machines show`, `disk` and `warnings`.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::World;
use murmur_proto::{
    DiskAsk, MachineAsk, MachineReply, MachineTopic, Reply, Request, WarningLimits,
};
use serde_json::json;

fn part(name: &str, size: u64, parts: &[serde_json::Value]) -> serde_json::Value {
    json!({
        "name": name, "size": size, "files": 3, "is_file": false, "kind": null,
        "unreadable": false, "parts": parts, "more": false,
    })
}

fn specs() -> MachineReply {
    let missing = json!({"missing": "not_told"});
    let specs = json!({
        "family": "linux", "system": {"is": "Arch Linux"}, "version": missing,
        "kernel": {"is": "6.1"}, "architecture": "x86_64", "model": {"is": "Model\u{1b}[31m 5"},
        "cpu": {"is": "Fast CPU"}, "cores": {"is": 4}, "threads": 8, "memory": 16_000_000_000_u64,
        "gpus": missing, "disks": [], "started": missing, "has_battery": false,
    });
    MachineReply::Specs(serde_json::from_value(specs).unwrap())
}

fn live() -> MachineReply {
    let missing = json!({"missing": "not_on_this_system"});
    let live = json!({
        "number": 1, "at": 5, "over_ms": 2000,
        "cpu": {"all": 815, "cores": [0, 1000], "load": {"is": [105, 20, 300]}, "megahertz": missing},
        "memory": {"total": 16_000_000_000_u64, "used": 4_000_000_000_u64,
            "available": 12_000_000_000_u64, "cached": missing, "pressure": missing,
            "stalled": missing},
        "swap": {"kind": "zram", "places": [
            {"kind": "zram", "total": 4_000_000_000_u64, "used": 1_000_000_000}]},
        "disks": [], "disk_speed": missing, "nets": [], "heat": {"missing": "needs_rights"},
        "battery": missing, "gpus": missing, "processes": {"missing": "needs_pin"},
        "agents": {"is": [{"agent": "web", "cpu": 1200, "memory": 500_000_000, "processes": 3}]},
    });
    MachineReply::Live(serde_json::from_value(live).unwrap())
}

fn scan() -> MachineReply {
    let whole = part("/", 600, &[part("home", 500, &[part("ann", 400, &[])])]);
    let scan = json!({
        "running": null, "places": ["/"],
        "found": {"place": "/", "at": 5, "took_ms": 9, "measure": "on_disk", "used": 1000,
            "part": whole, "unreadable": 2, "unreadable_places": ["/root"], "groups": []},
    });
    MachineReply::Disk(serde_json::from_value(scan).unwrap())
}

fn answer(request: &Request) -> Reply {
    let Request::Machine(ask) = request else {
        return Reply::Done;
    };
    Reply::Machine(match &ask.about {
        MachineTopic::Specs => specs(),
        MachineTopic::Live { .. } => live(),
        MachineTopic::SetWarnings(limits) => MachineReply::Warnings {
            limits: limits.clone(),
            now: Vec::new(),
        },
        MachineTopic::Warnings => MachineReply::Warnings {
            limits: WarningLimits::default(),
            now: Vec::new(),
        },
        _ => scan(),
    })
}

async fn shown(line: &[&str]) -> (String, Vec<Request>) {
    let mut world = World::new();
    let code = world.run(line, answer).await;
    assert_eq!(code, 0, "{}", world.err.text());
    (world.out.text(), world.changes())
}

#[tokio::test]
async fn a_machine_is_shown_with_reasons_for_what_is_missing() {
    let (text, asked) = shown(&["machines", "show", "laptop"]).await;
    for part in [
        "laptop",
        "Fast CPU, 4 cores, 8 threads",
        "81.5%",
        "load 1.05 0.20 3.00",
        "4.0 GB of 16.0 GB",
        "Zram",
        "not available: only an administrator can read it",
        "Processes: not available: the room needs a PIN for this",
        "120%",
    ] {
        assert!(text.contains(part), "{part} is not in:\n{text}");
    }
    assert!(!text.contains('\u{1b}'), "{text}");
    let to_laptop = |request: &Request| {
        matches!(request, Request::Machine(MachineAsk { machine: Some(name), .. })
            if name.as_str() == "laptop")
    };
    assert!(asked.iter().any(to_laptop), "{asked:?}");
    let (json, _) = shown(&["--json", "machines", "show"]).await;
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["live"]["cpu"]["all"], 815);
}

#[tokio::test]
async fn a_disk_is_scanned_only_when_that_is_asked() {
    let is_scan = |request: &Request| {
        matches!(
            request,
            Request::Machine(MachineAsk {
                about: MachineTopic::Disk(DiskAsk::Scan { .. }),
                ..
            })
        )
    };
    let (text, asked) = shown(&["machines", "disk", "/home"]).await;
    for part in ["home", "ann", "not found by murmur", "40%", "/root"] {
        assert!(text.contains(part), "{part} is not in:\n{text}");
    }
    assert!(!asked.iter().any(is_scan), "{asked:?}");
    let (_, asked) = shown(&["machines", "disk", "laptop", "/home", "--again"]).await;
    assert!(asked.iter().any(is_scan), "{asked:?}");
}

#[tokio::test]
async fn only_the_limits_that_were_named_change() {
    let (text, asked) = shown(&["machines", "warnings", "--disk", "5%", "--heat", "off"]).await;
    let set = MachineTopic::SetWarnings(WarningLimits {
        disk: 50,
        heat: false,
        ..WarningLimits::default()
    });
    let set = Request::Machine(MachineAsk {
        machine: None,
        about: set,
    });
    assert!(asked.contains(&set), "{asked:?}");
    assert!(text.contains("if less than 5% is free"), "{text}");
    let mut world = World::new();
    let wrong = ["machines", "warnings", "--disk", "0"];
    assert_ne!(world.run(&wrong, answer).await, 0);
}
