//! Step 1 of setup after a no, or without a person: murmur changes nothing. It says what
//! to do, waits, and goes on. What it does after a yes is in network.rs.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::{fs, time::Duration};

use common::{ACCEPTED, Start, World, daemon, status};
use murmur_cli::Host;

const HEAD: &str = "https://head.example";

fn world(start: Start) -> World {
    let mut world = World::new();
    world.network(start, ACCEPTED);
    world
}

async fn setup(world: &mut World, more: &[&str]) -> u8 {
    let line = [
        &["setup", "--create", "home", "--password-stdin", "--no-pin"],
        more,
    ]
    .concat();
    world.stdin("long password\n");
    let mut enrolled = false;
    let reply = move |request: &murmur_proto::Request| match request {
        murmur_proto::Request::CreateRoom { .. } => {
            enrolled = true;
            murmur_proto::Reply::Done
        }
        murmur_proto::Request::Status if enrolled => murmur_proto::Reply::Status(status()),
        murmur_proto::Request::Status => murmur_proto::Reply::Status(common::empty()),
        _ => murmur_proto::Reply::Done,
    };
    world.run(&line, reply).await
}

/// Neither the client nor the system was asked to change anything.
fn assert_untouched(world: &World) {
    assert_eq!(world.calls(), [""; 0]);
    for word in ["sudo", "pacman", "tailscaled", "tailscale up", "login"] {
        assert!(!world.log().contains(word), "{word}: {}", world.log());
    }
}

#[tokio::test]
async fn setup_says_what_is_missing_waits_for_it_and_goes_on() {
    type Act = fn(std::path::PathBuf);
    let connect: Act = |folder| fs::write(folder.join("state"), "Running").unwrap();
    let install: Act = |folder| {
        fs::write(folder.join("state"), "Running").unwrap();
        fs::rename(folder.join("prepared"), folder.join("client")).unwrap();
    };
    // Enter is a no as well. For a login, the server comes first.
    for (start, act, answers, says, command, state) in [
        (
            Start::Missing,
            install,
            &["n", "n"][..],
            "Tailscale is not installed on this machine",
            "sudo pacman -S tailscale && sudo systemctl enable --now tailscaled",
            "no_tailscale",
        ),
        (
            Start::State("down"),
            connect,
            &["", "n"],
            "Tailscale does not answer on this machine",
            "sudo systemctl enable --now tailscaled",
            "tailscale_down",
        ),
        (
            Start::State("NeedsLogin"),
            connect,
            &["1", "", "n"],
            "Tailscale is not signed in on this machine",
            "sudo tailscale login",
            "signed_out",
        ),
        (
            Start::State("Stopped"),
            connect,
            &["n", "n"],
            "Tailscale is turned off on this machine",
            "sudo tailscale up",
            "tailscale_off",
        ),
        (
            Start::State("NeedsMachineAuth"),
            connect,
            &["n"],
            "The net did not let this machine in yet",
            "Ask the administrator",
            "waits_for_net",
        ),
    ] {
        let mut world = world(start);
        world.env.net_patience = Duration::from_secs(20);
        world.person(answers);
        world.meanwhile(act);
        let code = setup(&mut world, &[]).await;
        let shown = world.shown();
        assert_eq!(code, 0, "{shown}");
        for text in [says, command, "goes on by itself", "on the net"] {
            assert!(shown.contains(text), "{text}: {shown}");
        }
        assert_eq!(world.met()[..2], [state, "on_net"], "{shown}");
        assert_eq!(world.changes().len(), 1);
        assert_untouched(&world);
    }
}

#[tokio::test]
async fn it_does_not_wait_forever_and_says_how_to_go_on() {
    let mut world = world(Start::State("NeedsLogin"));
    world.env.net_patience = Duration::ZERO;
    world.person(&["1", "n"]);
    assert_eq!(setup(&mut world, &[]).await, 1);
    let shown = world.shown();
    assert!(shown.contains("does not wait any longer"), "{shown}");
    assert!(shown.contains("setup.requirements"), "{shown}");
    assert!(world.changes().is_empty());
    assert_untouched(&world);
}

#[tokio::test]
async fn without_a_person_the_checks_say_what_to_do() {
    for (start, command) in [
        (Start::Missing, "sudo pacman -S tailscale"),
        (Start::State("NeedsLogin"), "sudo tailscale login"),
        (Start::State("Stopped"), "sudo tailscale up"),
    ] {
        for more in [&["--yes"][..], &["--yes", "--json"], &[]] {
            let mut world = world(start);
            assert_eq!(setup(&mut world, more).await, 1);
            assert!(world.shown().contains(command), "{}", world.shown());
            assert!(world.changes().is_empty());
            assert_untouched(&world);
        }
    }
}

#[tokio::test]
async fn a_system_that_cannot_run_murmur_is_told_so_first() {
    let mut world = world(Start::Missing);
    world.person(&[]);
    world.env.host = Host::new("linux", "arm", "ID=arch", false);
    assert_eq!(world.alone(&["setup"]).await, 1);
    assert!(!world.shown().contains("goes on by itself"));
}

#[tokio::test]
async fn a_connected_machine_gets_no_question_about_its_net() {
    let mut world = world(Start::State("Running"));
    world.person(&["n"]);
    assert_eq!(setup(&mut world, &[]).await, 0, "{}", world.shown());
    let prompts = world.prompts.lock().unwrap().join("|");
    assert!(!prompts.contains("network"), "{prompts}");
    assert!(world.shown().contains("This machine is on the net."));
    assert_untouched(&world);
}

#[tokio::test]
async fn without_the_internet_it_goes_on_and_says_what_cannot_be_found() {
    let mut world = world(Start::State("Running"));
    let offline = common::CONNECTED.replace("\"Online\":true", "\"Online\":false");
    fs::write(world.folder.path().join("connected"), offline).unwrap();
    world.person(&["n"]);
    assert_eq!(setup(&mut world, &[]).await, 0, "{}", world.shown());
    let shown = world.shown();
    assert_eq!(shown.matches("the net does not reach it now").count(), 2);
    assert!(shown.contains("cannot be found"), "{shown}");
    assert_eq!(world.met()[0], "no_internet");
}

/// Others may need the net of now, so murmur does not leave it without a yes.
#[tokio::test]
async fn another_net_is_named_and_not_left_without_a_yes() {
    let server = ["--login-server", HEAD];
    let mut world = world(Start::State("Running"));
    assert_eq!(setup(&mut world, &server).await, 1);
    let shown = world.shown();
    for text in [
        "This machine is on another net",
        "on Tailscale's own servers",
        "sudo tailscale login --login-server=https://head.example",
        "such as SSH",
    ] {
        assert!(shown.contains(text), "{text}: {shown}");
    }
    assert!(world.changes().is_empty());
    assert_untouched(&world);

    // At a terminal it offers that. After a no, it waits for the change.
    let mut world = self::world(Start::State("Running"));
    world.internet(HEAD, "");
    world.env.net_patience = Duration::from_secs(20);
    world.person(&["n", "n", "n"]);
    world.meanwhile(|folder| fs::write(folder.join("server"), HEAD).unwrap());
    assert_eq!(setup(&mut world, &server).await, 0, "{}", world.shown());
    assert_eq!(world.met()[..2], ["other_net", "on_net"]);
    assert_eq!(world.calls(), [""; 0]);

    // The net of now under its old address is no other one.
    let mut world = self::world(Start::State("Running"));
    let own = ["--login-server", "https://login.tailscale.com"];
    assert_eq!(setup(&mut world, &own).await, 0, "{}", world.shown());
}

#[tokio::test]
async fn an_address_that_is_none_is_refused_before_anything_else() {
    for server in [
        "https://head.example/path",
        "https://ana:hunter2@head.example",
        "head.example; rm -rf x",
    ] {
        let mut world = world(Start::State("NeedsLogin"));
        assert_ne!(setup(&mut world, &["--login-server", server]).await, 0);
        let shown = world.shown();
        assert!(shown.contains("setup.server_address"), "{shown}");
        assert!(!shown.contains("hunter2") && !shown.contains("rm -rf"));
        assert!(world.changes().is_empty());
    }
    let mut world = world(Start::State("NeedsLogin"));
    world.env.net_patience = Duration::ZERO;
    world.person(&["n"]);
    setup(&mut world, &["--login-server", "http://head.example"]).await;
    assert!(world.shown().contains("not encrypted"), "{}", world.shown());
}

/// `--yes` is no typed yes to an installation.
#[tokio::test]
async fn doctor_names_the_command_and_does_not_run_it() {
    let mut world = world(Start::Missing);
    let line = ["doctor", "--fix", "--yes"];
    world.run(&line, daemon(status(), vec![])).await;
    assert!(world.shown().contains("sudo pacman -S tailscale"));
    assert!(world.shown().contains("needs your own answers"));
    assert_untouched(&world);
}
