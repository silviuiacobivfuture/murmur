//! Installing Tailscale and choosing its network, with a made-up client.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{ACCEPTED, Start, World, daemon, status};
use murmur_cli::Host;

const HEAD: &str = "https://head.example";
const REFUSED: &str = "echo 'backend error: node not allowed' >&2; exit 1";

/// `doctor --fix` runs the same steps as setup, and then stops.
async fn fix(world: &mut World) -> u8 {
    let line = ["doctor", "--fix"];
    world.run(&line, daemon(status(), vec![])).await
}

fn world(start: Start, login: &str, answers: &[&str]) -> World {
    let mut world = World::new();
    world.network(start, login);
    world.internet(HEAD, "sudo pacman");
    world.person(answers);
    world
}

async fn setup(world: &mut World, more: &[&str]) -> u8 {
    let line = [&["setup", "--create", "home", "--password-stdin"], more].concat();
    world.stdin("long password\n");
    let mut enrolled = false;
    let reply = move |request: &murmur_proto::Request| match request {
        murmur_proto::Request::CreateSession { .. } => {
            enrolled = true;
            murmur_proto::Reply::Done
        }
        murmur_proto::Request::Status if enrolled => murmur_proto::Reply::Status(status()),
        murmur_proto::Request::Status => murmur_proto::Reply::Status(common::empty()),
        _ => murmur_proto::Reply::Done,
    };
    world.run(&line, reply).await
}

#[tokio::test]
async fn setup_installs_the_client_and_logs_in_to_tailscale() {
    // Install, network 1, no operator, the machine's name, no PIN.
    let answers = ["y", "1", "n", "", "n"];
    let mut world = world(Start::Missing, ACCEPTED, &answers);
    let code = setup(&mut world, &["--no-autostart"]).await;
    let shown = world.shown();
    assert_eq!(code, 0, "{shown}");
    let log = world.log();
    let install = log.find("sudo pacman -S --needed --noconfirm tailscale");
    let start = log.find("sudo systemctl enable --now tailscaled");
    assert!(install.is_some() && install < start, "{log}");
    assert_eq!(
        world.calls(),
        ["login --login-server=https://controlplane.tailscale.com --timeout=600s"]
    );
    for text in [
        "administrator rights",
        "sudo pacman -S --needed --noconfirm tailscale",
        "https://sign.example/a/123",
        "Recommended: 1",
    ] {
        assert!(shown.contains(text), "{text}: {shown}");
    }
    assert_eq!(world.changes().len(), 1);
}

#[tokio::test]
async fn a_private_server_is_asked_for_and_checked() {
    let answers = [
        "2",
        "https://ana:hunter2@head.example",
        "nowhere.example",
        "n",
        "other.example",
        "n",
        "http://head.example",
        "n",
        "Head.example/",
        "y",
    ];
    let mut world = world(Start::State("NeedsLogin"), ACCEPTED, &answers);
    fix(&mut world).await;
    let shown = world.shown();
    assert_eq!(
        world.calls(),
        ["login --login-server=https://head.example --timeout=600s --operator=ana"],
        "{shown}"
    );
    for text in [
        "setup.server_address",
        "Could not resolve host",
        "it is not such a server",
        "not encrypted",
        "the person who runs the server",
    ] {
        assert!(shown.contains(text), "{text}: {shown}");
    }
    assert!(!shown.contains("hunter2"));
    let all = std::fs::read_to_string(world.folder.path().join("calls")).unwrap();
    assert!(all.contains("sudo ") && all.contains("client login --login-server"));
}

#[tokio::test]
async fn a_declined_installation_changes_nothing() {
    for answer in ["n", "", "^C"] {
        let mut world = world(Start::Missing, ACCEPTED, &[answer]);
        let code = world.alone(&["setup"]).await;
        assert_eq!(code, if answer == "^C" { 130 } else { 1 });
        assert!(!world.log().contains("pacman"), "{}", world.log());
        assert!(world.shown().contains("sudo pacman -S tailscale"));
        assert!(world.calls().is_empty());
    }
}

#[tokio::test]
async fn a_failed_installation_says_which_step() {
    let mut world = world(Start::Missing, ACCEPTED, &["y"]);
    world.system(|line| match line {
        l if l.contains("pacman") => common::ran(false, ""),
        other => common::healthy(other),
    });
    assert_eq!(world.alone(&["setup"]).await, 1);
    let shown = world.shown();
    assert!(shown.contains("setup.install_failed"), "{shown}");
    assert!(shown.contains("--noconfirm tailscale` did not succeed"));

    // It says that it worked, but there is no client.
    let mut world = self::world(Start::Missing, ACCEPTED, &["y"]);
    world.internet(HEAD, "");
    assert_eq!(world.alone(&["setup"]).await, 1);
    assert!(world.shown().contains("still no `tailscale` command"));
}

#[tokio::test]
async fn a_system_that_cannot_run_murmur_gets_no_tailscale() {
    let mut world = world(Start::Missing, ACCEPTED, &[]);
    world.env.host = Host::new("linux", "arm", "ID=arch", false);
    assert_eq!(world.alone(&["setup"]).await, 1);
    // NixOS is set up in its own configuration.
    world.env.host = Host::new("linux", "x86_64", "ID=nixos", false);
    assert_eq!(world.alone(&["setup"]).await, 1);
    assert!(world.shown().contains("services.tailscale.enable"));
}

#[tokio::test]
async fn macos_and_windows_install_in_their_own_way() {
    // The Enter is for the app that macOS opens; no sudo for the login.
    let mut mac = world(Start::Missing, ACCEPTED, &["y", "", "1"]);
    mac.env.host = Host::new("macos", "aarch64", "", false);
    mac.internet(HEAD, "sudo installer -pkg");
    fix(&mut mac).await;
    let log = mac.log();
    assert!(log.contains("Tailscale-latest-macos.pkg"), "{log}");
    assert!(log.find("pkgutil") < log.find("sudo installer"));
    assert_eq!(mac.calls().len(), 1, "{}", mac.shown());

    // A package with another signature is never installed.
    let mut mac = world(Start::Missing, ACCEPTED, &["y"]);
    mac.env.host = Host::new("macos", "aarch64", "", false);
    mac.system(|line| match line {
        l if l.starts_with("pkgutil") => common::ran(true, "Status: signed by Someone (ABC)"),
        other => common::healthy(other),
    });
    fix(&mut mac).await;
    assert!(mac.shown().contains("not signed by Tailscale"));
    assert!(!mac.log().contains("sudo installer"));

    let mut windows = world(Start::Missing, ACCEPTED, &["y", "1"]);
    std::fs::write(windows.folder.path().join("state"), "NeedsLogin").unwrap();
    windows.env.host = Host::new("windows", "x86_64", "", false);
    windows.internet(HEAD, "winget install");
    fix(&mut windows).await;
    assert!(
        windows
            .log()
            .contains("winget install --id Tailscale.Tailscale -e")
    );
    assert!(!windows.log().contains("sudo"));
    assert_eq!(windows.calls().len(), 1, "{}", windows.shown());
}

#[tokio::test]
async fn nothing_is_installed_without_a_person() {
    for line in [&["setup"][..], &["setup", "--json", "--yes"]] {
        let mut world = world(Start::Missing, ACCEPTED, &[]);
        world.env.ask = None;
        assert_eq!(world.alone(line).await, 1);
        assert!(world.shown().contains("sudo pacman -S tailscale"));
        assert!(!world.log().contains("pacman"));
    }
    let mut world = world(Start::Missing, ACCEPTED, &[]);
    let line = ["doctor", "--fix", "--yes"];
    world.run(&line, daemon(status(), vec![])).await;
    assert!(world.shown().contains("needs your own answers"));
    assert!(!world.log().contains("pacman"));
}

#[tokio::test]
async fn an_option_names_the_network_without_a_terminal() {
    let state = || Start::State("NeedsLogin");
    let mut good = world(state(), ACCEPTED, &[]);
    good.env.ask = None;
    let code = setup(&mut good, &["--login-server", HEAD, "--yes"]).await;
    assert_eq!(code, 0, "{}", good.shown());
    assert_eq!(
        good.calls(),
        [format!("login --login-server={HEAD} --timeout=600s")]
    );
    assert!(good.shown().contains("https://sign.example/a/123"));

    for (server, code) in [
        ("http://head.example", "setup.server_address"),
        ("https://head.example/path", "setup.server_address"),
        ("https://nowhere.example", "setup.server_unreachable"),
    ] {
        let mut world = world(state(), ACCEPTED, &[]);
        world.env.ask = None;
        assert_ne!(setup(&mut world, &["--login-server", server]).await, 0);
        assert!(world.shown().contains(code), "{}", world.shown());
        assert!(world.calls().is_empty());
    }

    // Without it, setup only says what to do.
    let mut world = world(state(), ACCEPTED, &[]);
    world.env.ask = None;
    assert_eq!(setup(&mut world, &["--yes"]).await, 1);
    assert!(world.shown().contains("tailnet.not_connected") || world.shown().contains("login"));
    assert!(world.calls().is_empty());
}

#[tokio::test]
async fn a_connected_client_is_kept_unless_the_human_adds_a_network() {
    let state = || Start::State("Running");
    let mut kept = world(state(), ACCEPTED, &["", "", "n"]);
    assert_eq!(setup(&mut kept, &[]).await, 0, "{}", kept.shown());
    assert!(kept.shown().contains("on Tailscale's own servers"));
    assert!(kept.calls().is_empty());

    // No, private, its address, operator, the machine's name, and no PIN.
    let mut added = world(state(), ACCEPTED, &["n", "2", "head.example", "", "", "n"]);
    assert_eq!(setup(&mut added, &[]).await, 0, "{}", added.shown());
    assert_eq!(
        added.calls(),
        [format!(
            "login --login-server={HEAD} --timeout=600s --operator=ana"
        )]
    );
    assert!(added.shown().contains("SSH, remote desktops"));

    // The option for the network in use changes nothing; another needs a yes.
    let own = "https://login.tailscale.com";
    for (server, more, code, calls) in [
        (own, "--no-pin", 0, 0),
        (HEAD, "--no-pin", 2, 0),
        (HEAD, "--yes", 0, 1),
    ] {
        let mut world = world(state(), ACCEPTED, &[]);
        world.env.ask = None;
        let line = ["--login-server", server, more];
        assert_eq!(setup(&mut world, &line).await, code, "{}", world.shown());
        assert_eq!(world.calls().len(), calls);
    }
}

#[tokio::test]
async fn a_login_that_fails_goes_back_to_the_network_from_before() {
    let failing = [
        (REFUSED, "node not allowed", 1),
        (
            "echo 'timeout waiting for Tailscale' >&2; exit 1",
            "tailnet.login_timed_out",
            1,
        ),
        (
            "echo 'context canceled' >&2; exit 1",
            "cli.interrupted",
            130,
        ),
    ];
    for (login, says, code) in failing {
        let mut world = world(Start::State("Running"), login, &["n", "1", "n"]);
        assert_eq!(setup(&mut world, &[]).await, code, "{}", world.shown());
        assert_eq!(world.calls().last().unwrap(), "switch 0ld1");
        assert!(world.shown().contains(says), "{}", world.shown());
        assert_eq!(world.changes(), []);
    }
    // There is nothing to go back to.
    let mut world = world(Start::State("NeedsLogin"), REFUSED, &["1", "n"]);
    assert_eq!(setup(&mut world, &[]).await, 1);
    assert_eq!(world.calls().len(), 1);
}

#[tokio::test]
async fn a_client_that_is_off_is_turned_on() {
    let mut world = world(Start::State("Stopped"), ACCEPTED, &["y", "", "n"]);
    let up = world.folder.path().join("client").display().to_string();
    world.env.tailscale = up.clone();
    let folder = world.folder.path().to_owned();
    world.system(move |line| {
        if line.ends_with("client up") {
            std::fs::write(folder.join("state"), "Running")?;
        }
        common::healthy(line)
    });
    assert_eq!(setup(&mut world, &[]).await, 0, "{}", world.shown());
    assert!(world.log().contains(&format!("sudo {up} up")));

    let mut world = self::world(Start::State("NeedsMachineAuth"), ACCEPTED, &[]);
    assert_eq!(setup(&mut world, &[]).await, 1);
    assert!(
        world
            .shown()
            .contains("administrator to approve this machine")
    );
}
