//! A room in which the machines are updated one after the other, with the real programs of
//! before: a 0.9 machine reaches them, updates them, and can stay alone for a while.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod sealed;

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::{fs::PermissionsExt, net::UnixStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use sealed::{Home, PROGRAM, Running, wait_for};
use serde_json::Value;

/// Programs of before listen on a fixed port at every address, so each machine needs a
/// network of its own. They exist only while this runs, and need no rights.
struct Net(Running);

impl Net {
    const AT: [&str; 2] = ["100.64.0.1", "100.64.0.2"];

    /// Runs the test named `test` again, as the first machine in a closed network.
    fn is_inside(test: &str) -> bool {
        if std::env::var_os("MURMUR_IN_NET").is_some() {
            return true;
        }
        let own = std::env::current_exe().unwrap();
        let mut again = Command::new("unshare");
        again.args(["--user", "--map-root-user", "--net"]);
        again.arg(own).args(["--exact", "--nocapture", test]);
        let ended = again.env("MURMUR_IN_NET", "1").status().unwrap();
        assert!(ended.success(), "see above");
        false
    }

    fn second() -> Self {
        let mut keeper = Command::new("unshare");
        keeper.args(["--net", "sleep", "3600"]);
        let net = Self(Running(keeper.spawn().unwrap()));
        let id = net.0.0.id();
        let own = fs::read_link("/proc/self/ns/net").unwrap();
        wait_for("the second network is not there", || {
            fs::read_link(format!("/proc/{id}/ns/net")).is_ok_and(|its| its != own)
        });
        let [one, two] = Self::AT;
        let inside =
            format!("ip link set lo up; ip addr add {two}/24 dev there; ip link set there up");
        let all = format!(
            "set -e; ip link set lo up; ip link add here type veth peer name there netns {id}; \
             ip addr add {one}/24 dev here; ip link set here up; \
             nsenter -t {id} -n sh -ec '{inside}'"
        );
        let made = Command::new("sh").args(["-c", &all]).status().unwrap();
        assert!(made.success());
        net
    }
}

struct Desk {
    home: Home,
    /// Whose network it is in, if it is not the one of this test.
    net: Option<u32>,
    program: PathBuf,
}

impl Desk {
    fn new(name: &str, at: [&str; 2], net: Option<u32>, program: &Path) -> Self {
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
            net,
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

    fn seal(&self, arguments: &[&str]) -> Command {
        let Some(net) = self.net else {
            return self.home.seal(&self.program, arguments);
        };
        let (net, program) = (net.to_string(), self.program.to_str().unwrap());
        let before = ["-t", &net, "-n", "--", program];
        self.home.seal("nsenter", &[&before, arguments].concat())
    }

    fn starts(&self) -> Running {
        let mut daemon = self.seal(&["daemon"]);
        let daemon = Running(daemon.stderr(Stdio::null()).spawn().unwrap());
        wait_for("the daemon did not start", || {
            self.says(&["status"]).is_some()
        });
        daemon
    }

    fn says(&self, arguments: &[&str]) -> Option<String> {
        let output = self.seal(arguments).output().unwrap();
        let said = String::from_utf8(output.stdout).unwrap();
        output.status.success().then_some(said)
    }

    fn human(&self, line: &str) {
        let arguments: Vec<_> = line.split(' ').collect();
        let mut command = self.seal(&arguments);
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
        return;
    }
    if !Net::is_inside("a_new_machine_updates_old_ones_and_can_stay_alone_for_a_while") {
        return;
    }
    let net = Net::second();
    let [one, two] = Net::AT;
    for old in released
        .split(':')
        .filter(|it| !it.is_empty())
        .map(Path::new)
    {
        let desk = Desk::new("desk", [one, two], None, old);
        let laptop = Desk::new("laptop", [two, one], Some(net.0.0.id()), old);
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

        // Both dialled, and for this long one of the two connections can replace the other.
        std::thread::sleep(Duration::from_secs(4));

        // What they tell each other about agents must stay as the old one reads it, or the
        // connection ends each time. News of the room itself waits for the same version.
        desk.enable("new");
        laptop.enable("old");
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(100));
            assert_eq!(desk.sees("laptop")["online"], true, "{old:?}");
            assert_eq!(laptop.sees("desk")["online"], true, "{old:?}");
        }
        assert!(laptop.sees_agent("desk", "api") && desk.sees_agent("laptop", "web"));

        // The order passes, and the old one tries. What it says comes back.
        desk.human("update --machine laptop --password-stdin");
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
        wait_for("the new agents are not known", || {
            desk.sees_agent("laptop", "old") && laptop.sees_agent("desk", "new")
        });
        let version = &laptop.status()["version"];
        assert_eq!(version, env!("CARGO_PKG_VERSION"));
    }
}
