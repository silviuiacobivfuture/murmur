//! A fake daemon, person and system. Nothing here touches the real ones.
#![allow(dead_code, unused_imports)]

mod connecting;
mod data;
mod tailnet;
pub mod texts;
mod work;

pub use connecting::*;
pub use data::*;
pub use tailnet::*;
pub use work::*;

use std::{
    collections::VecDeque,
    ffi::OsString,
    io::{self, Cursor, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use jiff::tz::TimeZone;
use murmur_cli::{Ask, Env, Host, Manager, Ran, Service, System, Talk, run_with};
use murmur_client::{Lines, Listener};
use murmur_proto::{
    ContextAsk, DefaultsAsk, LoginAsk, LoginInfo, LoginReply, Reply, Request, RouteAsk,
};
use tempfile::TempDir;

#[derive(Clone, Default)]
pub struct Buffer(Arc<Mutex<Vec<u8>>>);

impl Buffer {
    pub fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Answers questions from a list. `None` is Ctrl+C.
pub struct Person(VecDeque<Option<String>>, Arc<Mutex<Vec<String>>>);

impl Person {
    fn answer(&mut self, prompt: &str) -> io::Result<Option<String>> {
        self.1.lock().unwrap().push(prompt.to_owned());
        Ok(self
            .0
            .pop_front()
            .unwrap_or_else(|| panic!("unexpected question: {prompt}")))
    }
}

impl Ask for Person {
    fn line(&mut self, prompt: &str) -> io::Result<Option<String>> {
        assert!(
            !prompt.contains("assword:") && !prompt.contains("PIN:"),
            "a password would be visible"
        );
        self.answer(prompt)
    }
    fn secret(&mut self, prompt: &str) -> io::Result<Option<String>> {
        self.answer(prompt)
    }
}

type Answers = Box<dyn FnMut(&str) -> io::Result<Ran> + Send>;

/// Records commands and answers them from a function.
pub struct FakeSystem {
    pub log: Arc<Mutex<Vec<String>>>,
    pub answers: Answers,
    pub holders: Vec<u32>,
}

impl System for FakeSystem {
    fn run(&mut self, program: &str, args: &[&str]) -> io::Result<Ran> {
        let line = format!("{program} {}", args.join(" "));
        self.log.lock().unwrap().push(line.clone());
        (self.answers)(&line)
    }

    fn holders(&mut self) -> Vec<u32> {
        self.holders.clone()
    }
}

pub fn ran(success: bool, stdout: &str) -> io::Result<Ran> {
    Ok(Ran {
        success,
        stdout: stdout.into(),
        stderr: if success {
            String::new()
        } else {
            "it broke".into()
        },
    })
}

/// A healthy Arch Linux desktop.
pub fn healthy(line: &str) -> io::Result<Ran> {
    match line {
        "claude --version" => ran(true, "2.1.357 (Claude Code)\n"),
        l if l.contains("debug prefs") => ran(true, r#"{"ShieldsUp":false}"#),
        l if l.starts_with("systemctl --user show") => ran(
            true,
            "ActiveState=active\nSubState=running\nUnitFileState=enabled\nNRestarts=0\n",
        ),
        l if l.starts_with("busctl") => ran(true, "org.freedesktop.Notifications 1 dunst\n"),
        _ => ran(true, ""),
    }
}

pub struct World {
    pub folder: TempDir,
    pub env: Env,
    pub out: Buffer,
    pub err: Buffer,
    pub commands: Arc<Mutex<Vec<String>>>,
    pub prompts: Arc<Mutex<Vec<String>>>,
    pub requests: Arc<Mutex<Vec<Request>>>,
    /// What keeps the clipboard below the service, for the next `system`.
    pub holders: Vec<u32>,
}

impl World {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let (out, err) = (Buffer::default(), Buffer::default());
        let commands = Arc::default();
        let path = folder.path();
        let env = Env {
            socket: path.join("daemon.sock"),
            out: Box::new(out.clone()),
            err: Box::new(err.clone()),
            stdin: Box::new(io::empty()),
            ask: None,
            pin_terminal: None,
            out_color: false,
            err_color: false,
            shades: false,
            can_draw: false,
            width: None,
            json: false,
            room: None,
            on: None,
            is_piped: false,
            piped: None,
            sure: false,
            folder: path.to_owned(),
            hostname: "Desk.local".into(),
            inside_claude: false,
            typed_in: None,
            zone: TimeZone::UTC,
            now: || NOW,
            system: Box::new(FakeSystem {
                log: Arc::clone(&commands),
                answers: Box::new(healthy),
                holders: Vec::new(),
            }),
            service: Service {
                manager: Manager::Systemd,
                program: "/opt/murmur".into(),
                folder: path.join("service"),
                data: path.join("service-data"),
                user: r"PC\ana".into(),
            },
            tailnet: murmur_tailnet::Client::with_program(tailscale(path, CONNECTED)),
            tailscale: "tailscale".into(),
            sudo: path.join("no-sudo"),
            port: 0,
            data: path.join("data"),
            host: Host::new(
                "linux",
                "x86_64",
                "ID=arch\nPRETTY_NAME=\"Arch Linux\"",
                false,
            ),
            x11: true,
            wayland: false,
            claude: "claude".into(),
            editor: "false".into(),
            has_plugin: true,
            hotkeys: |_| None,
            program: None,
            more_follows: false,
            entered: None,
            start_timeout: Duration::from_secs(3),
            net_patience: Duration::from_secs(3),
            talk: Talk::default(),
        };
        Self {
            folder,
            env,
            out,
            err,
            commands,
            prompts: Arc::default(),
            requests: Arc::default(),
            holders: Vec::new(),
        }
    }

    pub fn person(&mut self, answers: &[&str]) {
        let answers = answers
            .iter()
            .map(|a| (*a != "^C").then(|| (*a).to_owned()));
        self.env.ask = Some(Box::new(Person(
            answers.collect(),
            Arc::clone(&self.prompts),
        )));
    }

    pub fn pins(&mut self, answers: &[&str]) {
        let answers = answers.iter().map(|a| Some((*a).to_owned())).collect();
        self.env.pin_terminal = Some(Box::new(Person(answers, Arc::clone(&self.prompts))));
    }

    pub fn stdin(&mut self, text: &str) {
        self.env.stdin = Box::new(Cursor::new(text.as_bytes().to_vec()));
    }

    pub fn system(&mut self, answers: impl FnMut(&str) -> io::Result<Ran> + Send + 'static) {
        self.env.system = Box::new(FakeSystem {
            log: Arc::clone(&self.commands),
            answers: Box::new(answers),
            holders: self.holders.clone(),
        });
    }

    /// Runs one command against a daemon that answers with `reply`.
    pub async fn run(
        &mut self,
        line: &[&str],
        reply: impl FnMut(&Request) -> Reply + Send + 'static,
    ) -> u8 {
        let listener = Listener::bind(&self.env.socket).await.unwrap();
        let daemon = tokio::spawn(serve(listener, Arc::clone(&self.requests), reply));
        let code = self.alone(line).await;
        daemon.abort();
        let _ = daemon.await;
        code
    }

    /// Runs one command with no daemon.
    pub async fn alone(&mut self, line: &[&str]) -> u8 {
        let args = ["murmur"].iter().chain(line).map(OsString::from);
        let code = run_with(args, Vec::new(), &mut self.env).await;
        if code != 0 {
            // Seen only if the test fails.
            println!("{line:?} ended with {code}: {}", self.err.text());
        }
        code
    }

    /// The requests that change something.
    pub fn changes(&self) -> Vec<Request> {
        let requests = self.requests.lock().unwrap();
        let reads = |r: &&Request| {
            !matches!(
                r,
                Request::Status
                    | Request::History { .. }
                    | Request::FindRooms
                    | Request::Nets
                    | Request::Inbox
                    | Request::People(murmur_proto::PeopleAsk::Wishes)
                    | Request::Context(ContextAsk::Show { .. } | ContextAsk::Proposals)
                    | Request::Login(
                        // It only says who sits there.
                        LoginAsk::In { .. }
                            | LoginAsk::Show
                            | LoginAsk::Find
                            | LoginAsk::Rooms
                            | LoginAsk::Nets
                            | LoginAsk::NetPreview { .. }
                    )
                    | Request::Defaults(DefaultsAsk::Show)
                    | Request::Plane(murmur_proto::PlaneAsk::Accounts)
                    | Request::Drive(
                        murmur_proto::DriveAsk::Look { .. }
                            | murmur_proto::DriveAsk::Room
                            | murmur_proto::DriveAsk::Parts { .. }
                            | murmur_proto::DriveAsk::Memory { .. }
                            | murmur_proto::DriveAsk::ReadServer { .. }
                    )
                    | Request::Route(RouteAsk::Find { .. } | RouteAsk::Show)
                    | Request::Share(
                        murmur_proto::ShareAsk::Show | murmur_proto::ShareAsk::Done { .. }
                    )
                    | Request::Arrange(murmur_proto::ArrangeAsk::FindClaudes)
            )
        };
        requests.iter().filter(reads).cloned().collect()
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.out.text())
            .unwrap_or_else(|e| panic!("{e}: {}", self.out.text()))
    }
}

pub async fn serve(
    mut listener: Listener,
    requests: Arc<Mutex<Vec<Request>>>,
    reply: impl FnMut(&Request) -> Reply + Send + 'static,
) {
    let reply = Arc::new(Mutex::new(reply));
    loop {
        let mut lines = Lines::new(listener.accept().await.unwrap());
        let (requests, reply) = (Arc::clone(&requests), Arc::clone(&reply));
        tokio::spawn(async move {
            while let Ok(Some(request)) = lines.read::<Request>().await {
                requests.lock().unwrap().push(request.clone());
                let answer = match (&request, (reply.lock().unwrap())(&request)) {
                    // Commands about an agent look first who is there.
                    (Request::Status, Reply::Done) => Reply::Status(data::status()),
                    // Nothing is kept, unless a test says so.
                    (Request::Defaults(DefaultsAsk::Show), Reply::Done) => Reply::Defaults {
                        password: false,
                        pin: false,
                    },
                    // Nobody was here before, and nobody is around.
                    (Request::Login(LoginAsk::Join { .. }), Reply::Done) => {
                        refuse("login.nobody_there")
                    }
                    (Request::Login(ask), Reply::Done) => Reply::Login(match ask {
                        LoginAsk::Find => LoginReply::Found {
                            humans: Vec::new(),
                            silent: Vec::new(),
                        },
                        LoginAsk::Rooms | LoginAsk::Enter { .. } => {
                            LoginReply::Rooms { rooms: Vec::new() }
                        }
                        _ => LoginReply::State(LoginInfo::default()),
                    }),
                    (_, answer) => answer,
                };
                if lines.write(&answer).await.is_err() {
                    return;
                }
            }
        });
    }
}

pub const CONNECTED: &str = r#"{"BackendState":"Running","Self":{"HostName":"hazel","OS":"linux",
    "UserID":1,"TailscaleIPs":["100.64.0.1"],"Online":true},"Peer":null}"#;

/// A stand-in for the `tailscale` command, which always prints `status`.
pub fn tailscale(folder: &Path, status: &str) -> PathBuf {
    let path = folder.join("fake-tailscale");
    script(&path, &format!("cat <<'END'\n{status}\nEND"));
    path
}

/// Writes a program. Another process does it: while this one has a file open
/// for writing, a program that another test starts would hold it open too.
pub fn script(path: &Path, body: &str) {
    let write = r#"printf '#!/bin/sh\n%s\n' "$2" > "$1" && chmod 700 "$1""#;
    let wrote = std::process::Command::new("sh")
        .args(["-c", write, "sh"])
        .args([path.as_os_str(), body.as_ref()])
        .status();
    assert!(wrote.unwrap().success());
}
