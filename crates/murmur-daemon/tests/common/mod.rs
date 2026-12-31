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

use murmur_client::{Client, ClientError};
use murmur_daemon::{
    Checker, Config, DaemonError, Network, Starter, Timing, Updater, VERSION, run,
};
use murmur_proto::{Item, Reply, Request, Secret, Status};
use murmur_tailnet::Client as Tailscale;
use tempfile::TempDir;
use tokio::{sync::oneshot, task::JoinHandle, time::timeout};

pub const PASSWORD: &str = "correct horse battery";

/// Shows that it is the Human who sets the first PIN.
pub fn password() -> Option<Secret> {
    Some(Secret(PASSWORD.into()))
}
pub mod browser;
#[cfg(unix)]
pub mod claude;
pub mod https;
pub mod inbox;
pub mod liar;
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
        let config = Config {
            folder: self.folder.path().join("data"),
            socket: self.socket(),
            network: match &self.tailscale {
                Some(client) => Network::FixedNet(self.addresses.clone(), client.clone()),
                None => Network::Fixed(self.addresses.clone()),
            },
            updater: Some(updater),
            find_tools: self.tools.clone(),
            find_claude: self.starter.as_ref().map(|starter| starter.find.clone()),
            starter: self.starter.clone(),
            terminal: self.terminal.clone(),
            timing: self.timing,
            version: self.version.clone(),
            news: self.news.clone(),
            program: self.program.clone(),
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

    pub async fn ask(&self, request: Request) -> Result<Reply, ClientError> {
        let mut client = self.client().await;
        let Ok(reply) = timeout(PATIENCE, client.request(&request)).await else {
            show_stacks();
            panic!("no reply to {request:?}");
        };
        reply
    }

    /// A client that showed the PIN.
    pub async fn unlocked(&self, pin: &str) -> Client {
        let mut client = self.client().await;
        let pin = Secret(pin.into());
        client.request(&Request::Unlock { pin }).await.unwrap();
        client
    }

    pub async fn set_pin(&self, current: Option<&str>, new: Option<&str>) {
        let secret = |pin: &str| Secret(pin.into());
        let request = Request::SetPin {
            current: current.map(secret),
            new: new.map(secret),
            password: password(),
        };
        self.ask(request).await.unwrap();
    }

    /// Makes changes that let more pass, which needs a PIN. Afterwards there is none
    /// again, here and on the `others`. For the machine that made the room, since
    /// another one may not know its password yet.
    pub async fn loosen(&self, others: &[&Self], changes: &[Request]) {
        const PIN: &str = "8642";
        self.set_pin(None, Some(PIN)).await;
        for other in others {
            other.until("the PIN", |status| status.pin_set).await;
        }
        let mut client = self.unlocked(PIN).await;
        for change in changes {
            client.request(change).await.unwrap();
        }
        self.set_pin(Some(PIN), None).await;
        for other in others {
            other.until("no PIN", |status| !status.pin_set).await;
        }
    }

    /// Fails with the daemon's error code.
    pub async fn code(&self, request: Request) -> String {
        self.ask(request).await.unwrap_err().failure().code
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
        let search = async {
            loop {
                let status = self.status().await;
                if done(&status) {
                    return status;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        match timeout(PATIENCE, search).await {
            Ok(status) => status,
            Err(_) => panic!("never happened: {what}; {:#?}", self.status().await),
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
