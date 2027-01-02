//! A room in which the machines are updated one after the other, with the real programs of
//! before: a 0.9 machine reaches them, updates them, and can stay alone for a while.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod sealed;

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::UdpSocket,
    os::unix::{fs::PermissionsExt, net::UnixStream},
    path::{Path, PathBuf},
    process::Stdio,
};

use sealed::{Home, PROGRAM, Running, address, wait_for};
use serde_json::Value;

struct Desk {
    home: Home,
    program: PathBuf,
    port: String,
}

impl Desk {
    fn new(name: &str, at: [&str; 2], port: &str, program: &Path) -> Self {
        let home = Home::new();
        let node = |name: &str, at: &str| {
            format!(
                r#"{{"HostName":"{name}","OS":"linux","UserID":1,"Online":true,"TailscaleIPs":["{at}"]}}"#
            )
        };
        let status = format!(
            r#"{{"BackendState":"Running","Self":{},"Peer":{{"k":{}}}}}"#,
            node(name, at[0]),
            node("other", at[1])
        );
        let tailscale = home.path("bin/tailscale");
        fs::write(&tailscale, format!("#!/bin/sh\necho '{status}'\n")).unwrap();
        fs::set_permissions(&tailscale, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(home.path("password"), "correct horse battery\n").unwrap();
        let desk = Self {
            program: home.path("place/murmur"),
            port: port.into(),
            home,
        };
        fs::create_dir(desk.home.path("place")).unwrap();
        desk.install(program);
        desk
    }

    /// Beside a lock of cargo, so that an update that arrives says at once that it replaces
    /// nothing. It needs no network for that.
    fn install(&self, program: &Path) {
        let next = self.home.path("place/next");
        fs::copy(program, &next).unwrap();
        fs::set_permissions(&next, fs::Permissions::from_mode(0o755)).unwrap();
        fs::rename(next, &self.program).unwrap();
        fs::write(self.home.path("place/.cargo-lock"), "").unwrap();
    }

    fn starts(&self) -> Running {
        let mut daemon = self
            .home
            .seal(&self.program, &["daemon", "--port", &self.port]);
        let daemon = Running(daemon.stderr(Stdio::null()).spawn().unwrap());
        wait_for("the daemon did not start", || {
            self.says(&["status"]).is_some()
        });
        daemon
    }

    fn says(&self, arguments: &[&str]) -> Option<String> {
        let output = self.home.seal(&self.program, arguments).output().unwrap();
        let said = String::from_utf8(output.stdout).unwrap();
        output.status.success().then_some(said)
    }

    fn human(&self, line: &str) {
        let arguments: Vec<_> = line.split(' ').collect();
        let mut command = self.home.seal(&self.program, &arguments);
        command.stdin(fs::File::open(self.home.path("password")).unwrap());
        let output = command.output().unwrap();
        assert!(output.status.success(), "{line}: {output:?}");
    }

    /// As the hook of a Claude does it, in the words that every version knows.
    fn enable(&self, name: &str) {
        let socket = UnixStream::connect(self.home.path("run/daemon.sock")).unwrap();
        let line = format!(
            r#"{{"request":"enable_agent","claude_session":"{name}","name":"{name}","title":"{name}","folder":"/work","switch":false}}"#
        );
        writeln!(&socket, "{line}").unwrap();
        let mut reply = String::new();
        BufReader::new(&socket).read_line(&mut reply).unwrap();
        assert!(reply.contains("enabled"), "{reply}");
    }

    fn sees_agent(&self, machine: &str, agent: &str) -> bool {
        let agents = self.sees(machine)["agents"].as_array().cloned();
        let mut agents = agents.unwrap_or_default().into_iter();
        agents.any(|one| one["name"] == agent)
    }

    fn status(&self) -> Value {
        let said = self.says(&["status", "--json"]).unwrap_or_default();
        serde_json::from_str(&said).unwrap_or_default()
    }

    fn sees(&self, name: &str) -> Value {
        let machines = self.status()["machines"].as_array().cloned();
        let mut machines = machines.unwrap_or_default().into_iter();
        let found = machines.find(|machine| machine["name"] == name);
        found.unwrap_or_default()
    }
}

#[test]
fn a_new_machine_updates_old_ones_and_can_stay_alone_for_a_while() {
    let released = std::env::var("MURMUR_RELEASED").unwrap_or_default();
    if released.is_empty() {
        eprintln!("MURMUR_RELEASED names no older program, so this was not tested");
    }
    for old in released
        .split(':')
        .filter(|it| !it.is_empty())
        .map(Path::new)
    {
        let free = UdpSocket::bind("0.0.0.0:0").unwrap();
        let port = free.local_addr().unwrap().port().to_string();
        drop(free);
        let (one, two) = (address::own(), address::own());
        let desk = Desk::new("desk", [&one, &two], &port, old);
        let laptop = Desk::new("laptop", [&two, &one], &port, old);
        let first = desk.starts();
        let second = laptop.starts();
        let end = "--password-stdin --no-autostart --yes";
        desk.human(&format!(
            "setup --create home --machine desk --no-pin {end}"
        ));
        laptop.human(&format!("setup --join home --machine laptop {end}"));
        wait_for("they did not meet", || {
            desk.sees("laptop")["online"] == true
        });

        desk.enable("api");
        laptop.enable("web");
        wait_for("the agents are not known", || {
            desk.sees_agent("laptop", "web") && laptop.sees_agent("desk", "api")
        });

        // Only the desk gets the new version.
        drop(first);
        desk.install(PROGRAM.as_ref());
        let first = desk.starts();
        wait_for("they did not meet again", || {
            desk.sees("laptop")["online"] == true && laptop.sees("desk")["online"] == true
        });
        assert!(!desk.status()["versions"].is_null(), "{old:?}");

        // What the machines tell each other about agents must stay as the old one reads it.
        desk.enable("new");
        laptop.enable("old");
        wait_for("new agents are not known", || {
            desk.sees_agent("laptop", "old") && laptop.sees_agent("desk", "new")
        });
        assert!(laptop.sees_agent("desk", "api") && desk.sees_agent("laptop", "web"));

        // The order passes, and the old one tries. What it says comes back.
        let asked = desk.says(&["update", "--machine", "laptop"]);
        assert!(asked.is_some(), "{old:?}");
        wait_for("the order did not arrive", || {
            let update = &desk.sees("laptop")["facts"]["update"];
            update["failed"]["code"] == "update.build_folder"
        });
        assert_eq!(desk.sees("laptop")["online"], true, "the connection holds");

        // The laptop is off while the desk goes on alone, and then comes back as a new one.
        drop(second);
        wait_for("it is still there", || {
            desk.sees("laptop")["online"] == false
        });
        drop(first);
        let _first = desk.starts();
        laptop.install(PROGRAM.as_ref());
        let _second = laptop.starts();
        wait_for("the versions still differ", || {
            desk.sees("laptop")["online"] == true && desk.status()["versions"].is_null()
        });
        let version = &laptop.status()["version"];
        assert_eq!(version, env!("CARGO_PKG_VERSION"));
    }
}
