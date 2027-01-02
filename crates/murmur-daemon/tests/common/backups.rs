//! Backups of real daemons, and what has to be the same after one comes back.

use std::{
    collections::BTreeSet,
    net::SocketAddr,
    path::{Path, PathBuf},
    time::Duration,
};

use murmur_core::{Label, Recipient};
use murmur_proto::{
    BackupAsk, BackupMade, BackupReply, BackupState, FirstPin, LoginAsk, LoginReply, Reply,
    Request, RestoreHow, RestorePreview, Restored, RoomAsk, RoomPatch, Secret, Sender, Status,
};
use tokio::time::timeout;

use super::{Addresses, Machine, PASSWORD, PATIENCE};

/// Of each backup in the tests.
pub const SECRET: &str = "a horse of its own";

pub fn label(name: &str) -> Label {
    name.parse().unwrap()
}

pub fn secret(text: &str) -> Secret {
    Secret(text.into())
}

impl Machine {
    pub async fn backup(&self, ask: BackupAsk) -> Result<BackupReply, String> {
        match self.ask(Request::Backup(ask)).await {
            Ok(Reply::Backup(reply)) => Ok(reply),
            Ok(other) => panic!("unexpected {other:?}"),
            Err(error) => Err(error.failure().code),
        }
    }

    /// Where a backup of this machine goes, outside of the data of murmur.
    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.path().join(format!("{name}.murmur-backup"))
    }

    pub async fn save(&self, name: &str, files: bool) -> BackupMade {
        let ask = BackupAsk::Make {
            file: Some(self.file(name)),
            secret: secret(SECRET),
            files,
            password: secret(PASSWORD),
        };
        match self.backup(ask).await {
            Ok(BackupReply::Made(made)) => made,
            other => panic!("no backup: {other:?}"),
        }
    }

    pub async fn look_into(&self, file: &Path, password: &str) -> Result<RestorePreview, String> {
        let ask = BackupAsk::Look {
            file: file.into(),
            secret: secret(password),
        };
        match self.backup(ask).await? {
            BackupReply::Preview(preview) => Ok(preview),
            other => panic!("unexpected {other:?}"),
        }
    }

    pub async fn bring_back(
        &self,
        file: &Path,
        name: &str,
        how: RestoreHow,
    ) -> Result<Restored, String> {
        let has_password = self.status().await.login.is_some_and(|it| it.has_password);
        let ask = BackupAsk::Restore {
            file: file.into(),
            secret: secret(SECRET),
            machine: label(name),
            how,
            password: has_password.then(|| secret(PASSWORD)),
        };
        match self.backup(ask).await? {
            BackupReply::Restored(restored) => Ok(restored),
            other => panic!("unexpected {other:?}"),
        }
    }

    pub async fn backups(&self) -> BackupState {
        match self.backup(BackupAsk::Show).await {
            Ok(BackupReply::State(state)) => state,
            other => panic!("unexpected {other:?}"),
        }
    }

    /// As `until`, while murmur opens everything again and ends each connection.
    pub async fn until_again(&self, what: &str, done: impl Fn(&Status) -> bool) -> Status {
        let last = std::sync::Mutex::new(String::new());
        let search = async {
            loop {
                let said = match murmur_client::Client::connect(&self.socket()).await {
                    Ok(mut client) => client.request(&Request::Status).await,
                    Err(error) => Err(error),
                };
                match said {
                    Ok(Reply::Status(status)) if done(&status) => return status,
                    said => *last.lock().unwrap() = format!("{said:?}"),
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let found = timeout(PATIENCE, search).await;
        found.unwrap_or_else(|_| panic!("never happened: {what}; {}", last.lock().unwrap()))
    }

    pub async fn logs_in(&self) {
        let ask = LoginAsk::In {
            password: secret(PASSWORD),
            once: false,
        };
        // It can open everything once more, for example when its machines come together.
        for _ in 0..50 {
            match self.ask(Request::Login(ask.clone())).await {
                Err(murmur_client::ClientError::Disconnected) => {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                said => {
                    said.unwrap();
                    return;
                }
            }
        }
        panic!("it goes away again and again");
    }

    /// Until the room is open in which the purpose is this one.
    pub async fn until_back(&self, kept: &Kept) -> Status {
        let status = self.until_again("the room is back", |status| {
            status.settings.purpose.text == kept.purpose
        });
        let status = status.await;
        self.logs_in().await;
        status
    }
}

pub fn alone(lost: &[&str]) -> RestoreHow {
    RestoreHow::Alone {
        lost: lost.iter().map(|name| label(name)).collect(),
    }
}

pub fn through(address: SocketAddr, password: &str) -> RestoreHow {
    RestoreHow::Through {
        through: address,
        password: secret(password),
    }
}

/// What the Human has, without the machines and agents, which differ afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub rooms: BTreeSet<String>,
    pub purpose: String,
    pub rules: String,
    pub pin_set: bool,
    /// Only those that the test wrote.
    pub texts: BTreeSet<String>,
}

pub async fn kept(machine: &Machine) -> Kept {
    let status = machine.status().await;
    let history = Request::History {
        before: None,
        limit: 200,
        with: None,
    };
    let Reply::Items { items } = machine.ask(history).await.unwrap() else {
        panic!("no history");
    };
    // The text is the same wherever it stands in an item.
    let all = format!("{items:?}");
    let texts = (0..200)
        .map(words)
        .filter(|words| all.contains(words))
        .collect();
    Kept {
        rooms: status
            .rooms
            .iter()
            .map(|room| room.name.to_string())
            .collect(),
        purpose: status.settings.purpose.text.clone(),
        rules: status.settings.rules.text.clone(),
        pin_set: status.pin_set,
        texts,
    }
}

/// The message with this number.
pub fn words(number: u32) -> String {
    format!("message number {number} of the test.")
}

pub async fn writes(machine: &Machine, to: &str, number: u32) {
    let request = Request::Send {
        from: Sender::User,
        to: Recipient::Agent(to.parse().unwrap()),
        text: words(number),
        files: Vec::new(),
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: false,
    };
    machine.ask(request).await.unwrap();
}

pub async fn wants(machine: &Machine, purpose: &str) {
    let change = Request::Room(RoomAsk::Change {
        from: Sender::User,
        patch: RoomPatch {
            purpose: Some(purpose.into()),
            rules: Some(format!("Rules for: {purpose}")),
            ..RoomPatch::default()
        },
    });
    machine.ask(change).await.unwrap();
}

/// An agent in a folder that is there, or in one that is not.
pub async fn agent(machine: &Machine, claude: &str, folder: &Path) {
    let request = Request::EnableAgent {
        claude_session: claude.into(),
        name: None,
        title: Some(claude.into()),
        folder: folder.into(),
        switch: false,
    };
    machine.ask(request).await.unwrap();
}

pub const NAMES: [&str; 6] = ["alpha", "beta", "gamma", "delta", "epsilon", "zeta"];

/// That many machines of one Human in one room, all online, which know each other. The
/// room has a purpose, an agent and a message.
pub async fn household(count: usize) -> Vec<Machine> {
    let addresses = Addresses::default();
    let first = Machine::start(&addresses).await;
    first.create(NAMES[0]).await;
    let mut all = vec![first];
    for name in &NAMES[1..count] {
        let next = Machine::start(&addresses).await;
        next.join(name, PASSWORD).await.unwrap();
        all.push(next);
    }
    for machine in &all {
        let is_whole = |status: &Status| {
            let own = status.login.as_ref().map(|login| &login.machines);
            super::all_online(count)(status) && own.is_some_and(|own| own.len() == count)
        };
        // A machine that could not come into the group of another tries again in a minute.
        let limit = super::PATIENCE * 3;
        let together = machine.until_within(limit, "all of them together", is_whole);
        together.await;
    }
    let here = all[0].folder.path().to_owned();
    agent(&all[0], "api", &here).await;
    agent(&all[0], "ghost", Path::new("/not/on/this/computer")).await;
    wants(&all[0], "Sell books").await;
    writes(&all[0], "api@alpha", 1).await;
    for machine in &all {
        let text = |status: &Status| status.settings.purpose.text == "Sell books";
        machine.until("the purpose", text).await;
    }
    all
}

pub async fn another_room(machine: &Machine, name: &str, own: &str) {
    let request = Request::CreateRoom {
        room: label(name),
        machine: label(own),
        password: None,
        another: true,
        pin: FirstPin::None,
    };
    machine.ask(request).await.unwrap();
}

/// A machine of the Human that answers, and its address.
pub async fn found(machine: &Machine) -> SocketAddr {
    let reply = machine.ask(Request::Login(LoginAsk::Find)).await.unwrap();
    let Reply::Login(LoginReply::Found { humans, .. }) = reply else {
        panic!("unexpected {reply:?}");
    };
    humans.first().expect("nobody answers").address
}

pub fn names(status: &Status) -> BTreeSet<String> {
    let all = status.machines.iter();
    all.map(|machine| machine.name.to_string()).collect()
}
