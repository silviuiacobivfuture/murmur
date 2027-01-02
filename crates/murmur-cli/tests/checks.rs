#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{fs, path::Path};

use common::{World, daemon, healthy, ran, status};
use murmur_cli::{Check, Claude, Desktop, Facts, Firewall, Host, Level, Port, explanation, judge};
use murmur_tailnet::{Node, Status, TailnetError};

fn good(host: Host) -> Facts {
    let this = Node {
        hostname: "desk".into(),
        dns_name: None,
        os: "linux".into(),
        owner: 1,
        addresses: vec!["100.64.0.1".parse().unwrap()],
        online: true,
        tags: Vec::new(),
        last_seen: None,
        direct: String::new(),
        relay: String::new(),
    };
    Facts {
        has_plugin: true,
        host,
        tailnet: Ok(Status {
            tailnet: String::new(),
            this,
            peers: Vec::new(),
            users: std::collections::HashMap::new(),
        }),
        shields_up: Some(false),
        port_number: 47800,
        port: Port::Free,
        data: "/data".into(),
        space: Ok(9_000_000_000),
        service: Ok(()),
        claude: Claude::Installed([2, 1, 348]),
        desktop: None,
        firewall: None,
    }
}

fn arch() -> Host {
    Host::new("linux", "x86_64", "ID=arch", false)
}

fn get<'a>(checks: &'a [Check], code: &str) -> &'a Check {
    let found = checks.iter().find(|check| check.code == Some(code));
    found.unwrap_or_else(|| panic!("no {code} in {checks:?}"))
}

#[test]
fn a_good_machine_has_nothing_to_report() {
    let mut facts = good(arch());
    facts.desktop = Some(Desktop {
        x11: true,
        wayland: false,
        notifications: Some(true),
    });
    let checks = judge(&facts);
    assert!(
        checks.iter().all(|check| check.level == Level::Ok),
        "{checks:?}"
    );
}

#[test]
fn install_commands_match_each_system() {
    let linux = |release: &str| Host::new("linux", "aarch64", release, false);
    let script = "curl -fsSL https://tailscale.com/install.sh | sh";
    let claude_script = "curl -fsSL https://claude.ai/install.sh | bash";
    for (host, tailscale, claude) in [
        (linux("ID=ubuntu\nID_LIKE=debian"), script, claude_script),
        (linux("ID=\"fedora\""), script, claude_script),
        (linux("ID=void"), script, claude_script),
        (
            linux("ID=manjaro\nID_LIKE=arch"),
            "sudo pacman -S tailscale",
            claude_script,
        ),
        (
            Host::new("macos", "aarch64", "", true),
            "brew install --cask tailscale-app",
            "brew install --cask claude-code",
        ),
        (
            Host::new("macos", "aarch64", "", false),
            "https://tailscale.com/download/mac",
            claude_script,
        ),
        (
            Host::new("windows", "x86_64", "", false),
            "winget install --id Tailscale.Tailscale -e",
            "winget install --id Anthropic.ClaudeCode -e",
        ),
    ] {
        let facts = Facts {
            tailnet: Err(TailnetError::NotInstalled),
            claude: Claude::Missing,
            ..good(host.clone())
        };
        let checks = judge(&facts);
        let missing = get(&checks, "tailnet.not_installed");
        assert!(missing.blocks());
        assert!(
            missing.fix.as_ref().unwrap().contains(tailscale),
            "{host:?}"
        );
        let optional = get(&checks, "claude.missing");
        assert!(!optional.blocks() && optional.lost.is_some());
        assert_eq!(optional.fix.as_deref(), Some(claude));
    }
}

#[test]
fn required_items_block_and_optional_ones_do_not() {
    type Change = fn(&mut Facts);
    let cases: [(&str, bool, Change); 17] = [
        ("system.unsupported", true, |f| {
            f.host = Host::new("linux", "arm", "", false)
        }),
        ("system.unsupported", true, |f| {
            f.host = Host::new("freebsd", "x86_64", "", false)
        }),
        ("tailnet.service_down", true, |f| {
            f.tailnet = Err(TailnetError::ServiceDown("x".into()));
        }),
        ("tailnet.not_connected", true, |f| {
            f.tailnet = Err(TailnetError::NotConnected("Stopped".into()));
        }),
        ("tailnet.shields_up", true, |f| f.shields_up = Some(true)),
        ("tailnet.shields_unknown", false, |f| f.shields_up = None),
        ("system.firewall", false, |f| {
            f.firewall = Some(Firewall::MayBlock)
        }),
        ("system.firewall", false, |f| {
            f.firewall = Some(Firewall::BlocksAll)
        }),
        ("system.port_taken", true, |f| f.port = Port::Taken),
        ("system.port_blocked", true, |f| {
            f.port = Port::Unusable("denied".into())
        }),
        ("system.folder_blocked", true, |f| {
            f.space = Err("denied".into())
        }),
        ("system.low_space", true, |f| f.space = Ok(10_000)),
        ("service.unsupported", false, |f| {
            f.service = Err("no systemd".into())
        }),
        ("claude.outdated", false, |f| {
            f.claude = Claude::Installed([2, 1, 347])
        }),
        ("claude.no_plugin", false, |f| f.has_plugin = false),
        ("claude.unreadable", false, |f| {
            f.claude = Claude::Unreadable
        }),
        ("desktop.no_display", false, |f| {
            f.desktop = Some(Desktop {
                x11: false,
                wayland: false,
                notifications: None,
            });
        }),
    ];
    for (code, blocks, change) in cases {
        let mut facts = good(arch());
        change(&mut facts);
        let checks = judge(&facts);
        let check = get(&checks, code);
        assert_eq!(check.blocks(), blocks, "{code}");
        assert!(check.fix.is_some(), "{code} has no fix");
        assert_eq!(check.lost.is_some(), !blocks, "{code}");
    }
}

#[tokio::test]
async fn doctor_checks_every_layer() {
    let mut world = World::new();
    // The service file on disk is the one this version writes.
    world.alone(&["service", "enable"]).await;
    let code = world
        .run(&["doctor", "--json"], daemon(status(), vec![]))
        .await;
    assert_eq!(code, 0, "{}", world.out.text());
    // The first command printed one line.
    let text = world.out.text();
    let json: serde_json::Value = serde_json::from_str(text.split_once('\n').unwrap().1).unwrap();
    let checks = json["checks"].as_array().unwrap();
    let names: Vec<_> = checks.iter().map(|c| c["name"].as_str().unwrap()).collect();
    for name in [
        "Tailscale",
        "Incoming",
        "Daemon",
        "Autostart",
        "Room",
        "Machines",
    ] {
        assert!(names.contains(&name), "{names:?}");
    }
    let peers = checks.iter().find(|c| c["name"] == "Machines").unwrap();
    assert_eq!(peers["level"], "warning");
    assert!(peers["found"].as_str().unwrap().contains("laptop"));
}

#[tokio::test]
async fn doctor_reports_a_stopped_daemon_as_a_problem() {
    let mut world = World::new();
    assert_eq!(world.alone(&["doctor"]).await, 1);
    let text = world.out.text();
    assert!(text.contains("✗ problem  Daemon"), "{text}");
    assert!(text.contains("1 problem and"), "{text}");
    let commands = world.commands.lock().unwrap().join("\n");
    assert!(!commands.contains("enable") && !commands.contains("set "));
}

#[tokio::test]
async fn fixing_asks_before_each_change() {
    let shields_up = |line: &str| match line {
        l if l.contains("debug prefs") => ran(true, r#"{"ShieldsUp":true}"#),
        l if l.starts_with("systemctl --user show") => {
            ran(true, "ActiveState=active\nUnitFileState=disabled\n")
        }
        other => healthy(other),
    };
    let mut world = World::new();
    world.system(shields_up);
    assert_eq!(
        world
            .run(&["doctor", "--fix"], daemon(status(), vec![]))
            .await,
        2
    );

    world.person(&["y", "n"]);
    world
        .run(&["doctor", "--fix"], daemon(status(), vec![]))
        .await;
    let commands = world.commands.lock().unwrap().join("\n");
    assert!(commands.contains("tailscale set --shields-up=false"));
    assert!(!commands.contains("enable --now"), "{commands}");
    assert_eq!(world.prompts.lock().unwrap().len(), 2);
}

/// What looks like a code in the sources and is none: file names, and what older
/// machines call some codes.
const NOT_CODES: [&str; 19] = [
    "claude.ai",
    "main.not_in_room",
    "nxplayer.bin",
    "org.alacritty",
    "org.tabby",
    "passing.lock",
    "past.new",
    "claude.js",
    "log.jsonl",
    "kern.bootsessionuuid",
    "murmur.invalid",
    "murmur.mobileconfig",
    "internal.key_check",
    "kern.memorystatus_vm_pressure_level",
    "pyvenv.cfg",
    "murmur.daemon",
    "main.not_in_session",
    "orchestrator.away",
    "ui.no_session",
];
const FILE_ENDINGS: [&str; 18] = [
    "sock", "service", "db", "json", "txt", "exe", "conf", "d", "xml", "log", "key", "cmd", "rs",
    "plist", "pdf", "jpg", "dll", "md",
];

fn sources(folder: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("tests.rs") {
            let text = fs::read_to_string(&path).unwrap();
            found.push(text.split("#[cfg(test)]").next().unwrap().to_owned());
        }
    }
}

#[test]
fn every_error_code_in_the_workspace_is_explained() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut texts = Vec::new();
    for entry in fs::read_dir(crates).unwrap() {
        let folder = entry.unwrap().path().join("src");
        if folder.is_dir() {
            sources(&folder, &mut texts);
        }
    }
    let is_part = |part: &str| {
        part.starts_with(|c: char| c.is_ascii_lowercase())
            && part
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    let mut codes = Vec::new();
    for text in &texts {
        // Quotes never nest here, so each piece may be a whole literal.
        for literal in text.split('"') {
            let Some((area, name)) = literal.split_once('.') else {
                continue;
            };
            if is_part(area)
                && is_part(name)
                && !FILE_ENDINGS.contains(&name)
                && !NOT_CODES.contains(&literal)
            {
                codes.push(literal);
            }
        }
    }
    codes.sort_unstable();
    codes.dedup();
    assert!(codes.len() > 80, "the search found too little: {codes:?}");
    let missing: Vec<_> = codes.iter().filter(|c| explanation(c).is_none()).collect();
    assert!(
        missing.is_empty(),
        "add these codes to crates/murmur-cli/src/explain, or to NOT_CODES: {missing:?}"
    );
}

#[tokio::test]
async fn codes_can_be_pasted_from_an_error() {
    for typed in [
        "tailnet.shields_up",
        "error[tailnet.shields_up]:",
        "TAILNET.SHIELDS_UP",
    ] {
        let mut world = World::new();
        assert_eq!(world.alone(&["explain", typed]).await, 0, "{typed}");
        assert!(world.out.text().contains("--shields-up=false"));
    }
    let mut world = World::new();
    assert_eq!(world.alone(&["explain", "no.such"]).await, 1);
    let codes = murmur_cli::explanations();
    assert!(
        codes.windows(2).all(|pair| pair[0].code < pair[1].code),
        "duplicate code"
    );
    assert!(codes.iter().all(|entry| !entry.steps.is_empty()));
}
