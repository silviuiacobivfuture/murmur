//! Real daemons on this computer, talking over loopback.

// Each test file uses only some of this.
#![allow(dead_code)]

use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use murmur_client::{Client, ClientError, place::Place};
use murmur_daemon::{
    Checker, Config, DaemonError, Network, Starter, Timing, Updater, VERSION, run,
};
use murmur_proto::{Item, Reply, Request, Secret, Status};
use murmur_tailnet::Client as Tailscale;
use tempfile::TempDir;
use tokio::{sync::oneshot, task::JoinHandle, time::timeout};

pub const PASSWORD: &str = "correct horse battery";
/// Of somebody who was invited.
pub const GUESTS: &str = "guest horse battery";

/// Shows that it is the Human who sets the first PIN.
pub fn password() -> Option<Secret> {
    Some(Secret(PASSWORD.into()))
}
pub mod asking;
pub mod backups;
pub mod browser;
#[cfg(unix)]
pub mod claude;
pub mod ears;
pub mod https;
pub mod inbox;
pub mod liar;
pub mod near;
pub mod pages;
pub mod phone;
pub mod raw;
#[cfg(unix)]
pub mod sshd;
pub mod thief;
pub mod wire;

/// Longer than the 30 seconds that a machine may wait between two attempts.
pub const PATIENCE: Duration = Duration::from_secs(60);

pub type Addresses = Arc<Mutex<Vec<SocketAddr>>>;

type Running = (oneshot::Sender<()>, JoinHandle<Result<(), DaemonError>>);

pub struct Machine {
    pub folder: TempDir,
    pub addresses: Addresses,
    /// How often it was made to install an update.
    pub updates: Arc<AtomicU32>,
    /// Tells which net this is, if the test is about nets.
    tailscale: Option<Tailscale>,
    /// Tests that wait for the daemon to act by itself make this shorter.
    pub timing: Timing,
    /// Only tests that start a Claude have a stand-in for it.
    pub starter: Option<Starter>,
    /// Only tests of terminals have a stand-in for the murmur that begins one.
    pub terminal: Option<PathBuf>,
    pub tools: Option<murmur_daemon::FindTools>,
    /// Which murmur it runs.
    pub version: String,
    /// Only tests about new versions have a stand-in for the releases.
    pub news: Option<Checker>,
    /// Only tests about its part have a stand-in for the program.
    pub program: Option<murmur_daemon::Program>,
    /// Only tests about sounds have a stand-in for the player.
    pub speaker: Option<murmur_daemon::Speaker>,
    /// Where its clients sit: in one terminal, except in tests about that.
    pub place: Arc<Mutex<Place>>,
    /// Not at all, since most tests want to see where a PIN is asked for.
    pub pin_kept: Duration,
    /// Whether `raw` looks at its place in the group of the Human's machines, and not at
    /// its first room.
    pub as_own: bool,
    /// The machines of several people, and whose this is, if the test is about that.
    near: Option<(near::Near, String)>,
    running: Option<Running>,
}

impl Machine {
    pub async fn start(addresses: &Addresses) -> Self {
        Self::begin(addresses, |_| None).await
    }

    /// As `start`, but with other waiting times.
    pub async fn start_timed(addresses: &Addresses, timing: Timing) -> Self {
        let mut machine = Self::start(addresses).await;
        machine.stop().await;
        machine.timing = timing;
        machine.resume().await;
        machine
    }

    /// `install` puts a stand-in for the Tailscale client in the folder.
    pub async fn start_on(addresses: &Addresses, install: fn(&Path) -> Tailscale) -> Self {
        Self::begin(addresses, |folder| Some(install(folder))).await
    }

    async fn begin(
        addresses: &Addresses,
        install: impl FnOnce(&Path) -> Option<Tailscale>,
    ) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let mut machine = Self {
            tailscale: install(folder.path()),
            folder,
            addresses: addresses.clone(),
            updates: Arc::default(),
            timing: Timing::default(),
            starter: None,
            terminal: None,
            tools: None,
            version: VERSION.into(),
            news: None,
            program: None,
            speaker: None,
            place: Arc::new(Mutex::new(Place::Terminal("tests".into()))),
            pin_kept: Duration::ZERO,
            as_own: false,
            near: None,
            running: None,
        };
        machine.resume().await;
        machine
    }

    pub fn socket(&self) -> PathBuf {
        let folder = self.folder.path();
        if cfg!(windows) {
            // A pipe is in no folder, so its name has to differ instead.
            let name = folder.file_name().unwrap().to_string_lossy();
            return format!(r"\\.\pipe\murmur-test-{name}").into();
        }
        folder.join("daemon.sock")
    }

    pub async fn resume(&mut self) {
        let (stop, stopped) = oneshot::channel();
        let updates = self.updates.clone();
        let updater: Updater = Arc::new(move || {
            updates.fetch_add(1, Ordering::Relaxed);
            Ok(())
        });
        let place = self.place.clone();
        let config = Config {
            find_place: Some(Arc::new(move |_| place.lock().unwrap().clone())),
            folder: self.folder.path().join("data"),
            socket: self.socket(),
            network: match (&self.tailscale, &self.near) {
                (_, Some((near, account))) => Network::Near(near.clone(), account.clone()),
                (Some(client), _) => Network::FixedNet(self.addresses.clone(), client.clone()),
                _ => Network::Fixed(self.addresses.clone()),
            },
            updater: Some(updater),
            find_tools: self.tools.clone(),
            find_claude: self.starter.as_ref().map(|starter| starter.find.clone()),
            starter: self.starter.clone(),
            terminal: self.terminal.clone(),
            timing: Timing {
                pin_kept: self.pin_kept,
                ..self.timing
            },
            version: self.version.clone(),
            news: self.news.clone(),
            program: self.program.clone(),
            speaker: self.speaker.clone(),
        };
        let task = tokio::spawn(run(config, async {
            let _ = stopped.await;
        }));
        self.running = Some((stop, task));
        for _ in 0..1000 {
            // An answer means that it is on the network as well. Before that,
            // the next machine could take the first place in `addresses`.
            if let Ok(mut client) = Client::connect(&self.socket()).await
                && client.request(&Request::Status).await.is_ok()
            {
                return;
            }
            if self.running.as_ref().unwrap().1.is_finished() {
                let (_, task) = self.running.take().unwrap();
                panic!("the daemon ended: {:?}", task.await);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the daemon did not start");
    }

    pub async fn stop(&mut self) {
        let (stop, task) = self.running.take().unwrap();
        let _ = stop.send(());
        timeout(PATIENCE, task)
            .await
            .expect("the daemon did not stop")
            .unwrap()
            .unwrap();
    }

    pub async fn client(&self) -> Client {
        Client::connect(&self.socket()).await.unwrap()
    }

    pub async fn status(&self) -> Status {
        // Moving to another net and leaving a room end the connections of
        // that moment. Every screen connects again, and so does this. After a
        // crash that does not help.
        for _ in 0..3 {
            match self.ask(Request::Status).await {
                Ok(Reply::Status(status)) => return status,
                Err(ClientError::Disconnected) => {}
                other => panic!("unexpected {other:?}"),
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the daemon ends every connection");
    }

    pub async fn until(&self, what: &str, done: impl Fn(&Status) -> bool) -> Status {
        self.until_within(PATIENCE, what, done).await
    }

    pub async fn until_within(
        &self,
        limit: Duration,
        what: &str,
        done: impl Fn(&Status) -> bool,
    ) -> Status {
        let search = async {
            loop {
                let status = self.status().await;
                if done(&status) {
                    return status;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        match timeout(limit, search).await {
            Ok(status) => status,
            Err(_) => {
                let log = self.folder.path().join("data/log/log.jsonl");
                let log = std::fs::read_to_string(log).unwrap_or_default();
                let last = log.len().saturating_sub(6000);
                let log = log.get(last..).unwrap_or(&log);
                panic!("never happened: {what}; {:#?}\n{log}", self.status().await)
            }
        }
    }

    pub async fn create(&self, name: &str) {
        let request = Request::CreateRoom {
            room: "home".parse().unwrap(),
            machine: name.parse().unwrap(),
            password: Some(Secret(PASSWORD.into())),
            another: false,
            pin: murmur_proto::FirstPin::None,
        };
        self.ask(request).await.unwrap();
    }

    pub async fn join(&self, name: &str, password: &str) -> Result<Reply, ClientError> {
        let Reply::Rooms { rooms, .. } = self.ask(Request::FindRooms).await.unwrap() else {
            panic!("no rooms");
        };
        let through = rooms.first().expect("no room found").address;
        self.join_at(through, name, password).await
    }

    /// Waits until the daemon has restarted after leaving.
    pub async fn until_left(&self) {
        let left = async {
            // Its connections end while it leaves.
            loop {
                if let Ok(Reply::Status(status)) = self.ask(Request::Status).await
                    && status.room.is_none()
                {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        timeout(PATIENCE, left).await.expect("still in the room");
    }

    pub async fn join_at(
        &self,
        through: SocketAddr,
        name: &str,
        password: &str,
    ) -> Result<Reply, ClientError> {
        self.ask(Request::Join {
            through,
            machine: name.parse().unwrap(),
            password: Secret(password.into()),
            room: None,
            another: false,
        })
        .await
    }

    pub async fn enable(&self, claude: &str, title: &str) {
        self.ask(Request::EnableAgent {
            claude_session: claude.into(),
            name: None,
            title: Some(title.into()),
            folder: "/work".into(),
            switch: false,
        })
        .await
        .unwrap();
    }

    pub async fn receive(&self, claude: &str) -> Vec<Item> {
        items(
            self.ask(Request::Receive {
                claude_session: claude.into(),
            })
            .await
            .unwrap(),
        )
    }
}

pub fn items(reply: Reply) -> Vec<Item> {
    match reply {
        Reply::Items { items } => items,
        other => panic!("unexpected {other:?}"),
    }
}

/// `alpha`, which created the room, and `beta`, which joined it.
pub async fn pair() -> (Machine, Machine) {
    let addresses = Addresses::default();
    let (a, b) = (
        Machine::start(&addresses).await,
        Machine::start(&addresses).await,
    );
    a.create("alpha").await;
    b.join("beta", PASSWORD).await.unwrap();
    for machine in [&a, &b] {
        machine.until("both online", all_online(2)).await;
    }
    (a, b)
}

/// The one on `a` leads, and the one on `b` never did, so murmur has nothing to tell it.
pub async fn enable_both(a: &Machine, b: &Machine) {
    a.enable("sa", "One").await;
    b.until("the lead", |s| s.lead.is_some()).await;
    b.enable("sb", "Two").await;
}

pub fn all_online(count: usize) -> impl Fn(&Status) -> bool {
    move |status| status.machines.len() == count && status.machines.iter().all(|m| m.online)
}

/// Prints what every thread is doing, if the environment names a debugger.
/// A daemon that stops answering can only be explained while it does so.
fn show_stacks() {
    let Ok(debugger) = std::env::var("MURMUR_TEST_DEBUGGER") else {
        return;
    };
    let command = format!(
        "{debugger} -p {} -batch -ex 'thread apply all backtrace 40'",
        std::process::id()
    );
    let shown = std::process::Command::new("sh")
        .args(["-c", &command])
        .status();
    eprintln!("stacks: {shown:?}");
}
