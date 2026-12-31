//! Who is logged in, with real processes: the Human in a terminal, a Claude in the same
//! one, and what it leaves behind. Claude is a script that only has its name.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod sealed;

use std::{fs, os::unix::fs::PermissionsExt};

use sealed::{Home, PROGRAM, Running, wait_for};

const PASSWORD: &str = "correct horse battery";

/// Runs a script in a terminal that belongs to nobody who runs these tests: they can be
/// below a real Claude, and then everything would be. It types the password when murmur
/// asks for it.
const TERMINAL: &str = r#"
import os, pty, select, sys, time
if os.fork():
    sys.exit()
os.setsid()
if os.fork():
    os._exit(0)
pid, terminal = pty.fork()
if pid == 0:
    os.execvp("sh", ["sh", sys.argv[1]])
seen, end = b"", time.time() + 100
with open(sys.argv[2], "wb", 0) as shown:
    while time.time() < end:
        if not select.select([terminal], [], [], 1)[0]:
            continue
        try:
            data = os.read(terminal, 4096)
        except OSError:
            break
        if not data:
            break
        shown.write(data)
        seen += data
        if b"Murmur password: " in seen or b"It is not shown" in seen:
            seen = b""
            time.sleep(0.2)
            os.write(terminal, sys.argv[3].encode() + b"\r")
"#;

/// Starts its arguments apart from everything: no parent, no terminal, and none of the
/// variables. With `pty` first, in a terminal of its own.
const APART: &str = r#"
import os, pty, sys
if os.fork():
    sys.exit()
os.setsid()
if os.fork():
    os._exit(0)
how, words = sys.argv[1], sys.argv[2:]
kept = {key: value for key, value in os.environ.items() if "CLAUDE" not in key}
if how == "pty":
    pid, terminal = pty.fork()
    if pid:
        try:
            while os.read(terminal, 4096):
                pass
        except OSError:
            pass
        os._exit(0)
os.execvpe(words[0], words, kept)
"#;

struct Desk {
    home: Home,
    daemon: Option<Running>,
}

impl Desk {
    fn new() -> Self {
        let home = Home::new();
        let write = |name: &str, text: String| {
            let path = home.path(name);
            fs::write(&path, text).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        // It runs what it is told, as a Claude does with its tools.
        write("bin/claude", "#!/bin/sh\nCLAUDECODE=1 sh \"$@\"\n".into());
        fs::write(home.path("apart.py"), APART).unwrap();
        fs::write(home.path("terminal.py"), TERMINAL).unwrap();
        // What it says about the place, and whether it can do what the Human does.
        write(
            "look",
            format!(
                "#!/bin/sh\n'{PROGRAM}' status --json </dev/null >\"$1.status\" 2>&1\n\
                 '{PROGRAM}' web disable --json </dev/null >\"$1.said\" 2>&1\n\
                 mv \"$1.said\" \"$1\"\n"
            ),
        );
        let daemon = Some(home.daemon());
        Self { home, daemon }
    }

    /// Ends the daemon as a crash does, and starts it again.
    fn restart(&mut self) {
        self.daemon = None;
        self.daemon = Some(self.home.serve());
    }

    /// Runs the lines in a terminal of their own.
    fn terminal(&self, name: &str, lines: &str) {
        let path = |name: &str| self.home.path(name).to_str().unwrap().to_owned();
        let script = path(&format!("{name}.sh"));
        fs::write(&script, format!("cd \"$HOME\"\n{lines}")).unwrap();
        let driver = path("terminal.py");
        let shown = path(&format!("{name}.shown"));
        let mut python = self
            .home
            .seal("python3", &[&driver, &script, &shown, PASSWORD]);
        assert!(python.status().unwrap().success());
    }

    /// Whether murmur takes this place for the one of the Human, and what came of
    /// a change that only they can make.
    fn seen(&self, name: &str) -> (bool, bool, String) {
        wait_for(
            &format!(
                "{name} never ended: {}",
                fs::read_to_string(self.home.path("one.shown")).unwrap_or_default()
            ),
            || self.home.path(name).exists(),
        );
        let read = |name: &str| fs::read_to_string(self.home.path(name)).unwrap();
        let status = read(&format!("{name}.status"));
        let status: serde_json::Value = serde_json::from_str(&status).expect(&status);
        let login = &status["login"];
        (
            login["logged_in"].as_bool().unwrap_or(false),
            login["is_agent"].as_bool().unwrap_or(false),
            read(name),
        )
    }
}

#[test]
fn an_agent_never_has_the_login_of_the_terminal_it_runs_in() {
    let mut desk = Desk::new();
    desk.terminal(
        "one",
        &format!(
            "./look before\n\
             '{PROGRAM}' login\n\
             ./look after\n\
             claude look below\n\
             claude apart.sh\n\
             (./look orphan &)\n\
             until [ -e restarted ]; do sleep 0.1; done\n\
             ./look later\n\
             '{PROGRAM}' logout\n\
             ./look out\n"
        ),
    );
    // Without the variables, without its terminal, and in one of its own.
    let apart = "env -i PATH=\"$PATH\" HOME=\"$HOME\" XDG_DATA_HOME=\"$XDG_DATA_HOME\" \
                 MURMUR_SOCKET=\"$MURMUR_SOCKET\" sh look bare\n\
                 python3 apart.py none ./look detached\n\
                 python3 apart.py pty ./look own\n";
    fs::write(desk.home.path("apart.sh"), apart).unwrap();

    let refused = |name: &str, code: &str, is_agent: bool| {
        let (logged_in, agent, said) = desk.seen(name);
        assert!(!logged_in, "{name}");
        assert_eq!(agent, is_agent, "{name}");
        assert!(said.contains(code), "{name}: {said}");
    };
    refused("before", "login.needed", false);
    let (logged_in, _, said) = desk.seen("after");
    assert!(logged_in && !said.contains("error"), "{said}");
    refused("below", "login.agent", true);
    refused("bare", "login.agent", true);
    for left in ["detached", "orphan"] {
        refused(left, "login.needed", false);
    }
    // What gave it the terminal still has the variables, where the system shows them.
    let is_agent = cfg!(target_os = "linux");
    let code = ["login.needed", "login.agent"][usize::from(is_agent)];
    refused("own", code, is_agent);

    // The login is of the terminal, and not of one run of the daemon.
    desk.restart();
    fs::write(desk.home.path("restarted"), "").unwrap();
    let (logged_in, _, said) = desk.seen("later");
    assert!(logged_in && !said.contains("error"), "{said}");
    let (logged_in, _, said) = desk.seen("out");
    assert!(!logged_in && said.contains("login.needed"), "{said}");
}
