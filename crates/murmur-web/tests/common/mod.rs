//! A fake daemon that behaves like the real one towards its clients, and the
//! pieces needed to run the page against it.
#![allow(dead_code)]

pub mod data;
pub mod http;
pub mod nets;
pub mod steering;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use murmur_client::{Lines, Listener, Stream};
use murmur_core::{Address, PolicySource, Resolved};
use murmur_proto::{
    Activity, Delivery, EntryId, Failure, Limits, Reply, Request, Scope, Secret, Sent, Status,
    Storage,
};
use murmur_web::{Config, Phone, PhoneStore, Phones, Server};
use tokio::{sync::broadcast, task::JoinHandle};

pub struct World {
    pub status: Status,
    pub history: Vec<murmur_proto::Item>,
    /// Every request except status, history, unlocking and subscribe.
    pub asked: Vec<Request>,
    pub pin: Option<String>,
    pub storage: Storage,
    /// Names and contents of files that were sent, as the daemon saw them.
    pub taken: Vec<(String, Vec<u8>)>,
    /// Answers everything that takes files with this.
    pub refuse: Option<Failure>,
}

/// What the real daemon gives its own page instead of the PIN.
const PASS: &str = "pass-of-the-page";

pub struct Daemon {
    pub world: Arc<Mutex<World>>,
    pub activity: broadcast::Sender<Activity>,
    pub socket: PathBuf,
    task: Option<JoinHandle<()>>,
}

impl Daemon {
    pub async fn start(socket: PathBuf) -> Self {
        let mut daemon = Self {
            world: Arc::new(Mutex::new(data::world())),
            activity: broadcast::Sender::new(256),
            socket,
            task: None,
        };
        daemon.resume().await;
        daemon
    }

    pub async fn resume(&mut self) {
        let mut listener = Listener::bind(&self.socket).await.unwrap();
        let (world, activity) = (self.world.clone(), self.activity.clone());
        self.task = Some(tokio::spawn(async move {
            let mut clients = tokio::task::JoinSet::new();
            while let Ok(stream) = listener.accept().await {
                clients.spawn(client(stream, world.clone(), activity.clone()));
            }
        }));
    }

    pub async fn pause(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
            let _ = task.await;
        }
    }

    pub fn tell(&self, activity: Activity) {
        let _ = self.activity.send(activity);
    }

    pub fn asked(&self) -> Vec<Request> {
        self.world.lock().unwrap().asked.clone()
    }
}

async fn client(stream: Stream, world: Arc<Mutex<World>>, activity: broadcast::Sender<Activity>) {
    let mut lines = Lines::new(stream);
    let mut unlocked = false;
    while let Ok(Some(request)) = lines.read::<Request>().await {
        if request == Request::Subscribe {
            let mut updates = activity.subscribe();
            while let Ok(update) = updates.recv().await {
                if lines.write(&Reply::Activity(update)).await.is_err() {
                    return;
                }
            }
            return;
        }
        let reply = guard(&request, &mut world.lock().unwrap(), &mut unlocked);
        let changes = !matches!(
            request,
            Request::Status
                | Request::History { .. }
                | Request::SaveFile { .. }
                | Request::Storage
                | Request::Nets
                | Request::Unlock { .. }
        );
        if lines.write(&reply).await.is_err() {
            return;
        }
        if changes {
            let _ = activity.send(Activity::StatusChanged);
            let _ = activity.send(Activity::HistoryChanged);
        }
    }
}

fn refused(code: &str, message: &str) -> Reply {
    Reply::Failed(Failure {
        code: code.into(),
        message: message.into(),
        why: "the session has a PIN".into(),
        fix: "enter it".into(),
    })
}

/// Asks for the PIN as the real daemon does.
fn guard(request: &Request, world: &mut World, unlocked: &mut bool) -> Reply {
    let is_pin = |given: &Option<Secret>| given.as_ref().map(|pin| &pin.0) == world.pin.as_ref();
    match request {
        Request::Unlock { pin } => {
            *unlocked = pin.0 == PASS || is_pin(&Some(pin.clone()));
            match *unlocked {
                true => Reply::Done,
                false => refused("control.wrong_pin", "that is not the PIN"),
            }
        }
        Request::SetPin { current, .. } if !is_pin(current) => {
            refused("control.wrong_pin", "that is not the PIN")
        }
        Request::Status
        | Request::History { .. }
        | Request::Storage
        | Request::Nets
        | Request::SaveFile { .. } => answer(request, world),
        // The daemon asks for the session password instead.
        Request::ChangeNets { password, .. } if password.0 != nets::PASSWORD => {
            refused("pair.rejected", "that is not the password")
        }
        Request::ChangeNets { .. } => answer(request, world),
        _ if world.pin.is_some() && !*unlocked => refused("control.locked", "this needs the PIN"),
        _ => answer(request, world),
    }
}

fn take(world: &mut World, files: &[PathBuf]) -> Option<Reply> {
    if let Some(failure) = &world.refuse {
        return Some(Reply::Failed(failure.clone()));
    }
    for file in files {
        let name = file.file_name().unwrap().to_str().unwrap().to_owned();
        world.taken.push((name, std::fs::read(file).unwrap()));
    }
    None
}

fn answer(request: &Request, world: &mut World) -> Reply {
    match request {
        Request::Status => return Reply::Status(world.status.clone()),
        Request::History { before, limit } => {
            let items = world.history.iter();
            let older = items.filter(|item| before.is_none_or(|before| item.timestamp < before));
            return Reply::Items {
                items: older.take((*limit).into()).cloned().collect(),
            };
        }
        Request::Storage => return Reply::Storage(world.storage),
        Request::Nets => return Reply::Nets(nets::nets()),
        Request::Send { files, .. } | Request::CopyFiles { files } => {
            world.asked.push(request.clone());
            if let Some(reply) = take(world, files) {
                return reply;
            }
        }
        _ => world.asked.push(request.clone()),
    }
    let status = &mut world.status;
    // An offline machine applies changes when it returns, so nothing changes.
    let online = |status: &Status, name: &murmur_core::Label| {
        status.machines.iter().any(|m| m.name == *name && m.online)
    };
    match request {
        Request::Decide { message, .. } => {
            if let Some(place) = status.approvals.iter().position(|item| item.id == *message) {
                let murmur_proto::Event::Message(inner) = &status.approvals[place].event else {
                    unreachable!()
                };
                let mut machines = status.machines.iter();
                if machines.any(|m| m.id == inner.machine && m.online) {
                    status.approvals.remove(place);
                }
            }
        }
        Request::SetPolicy { scope, policy } => {
            let machine = match scope {
                Scope::Machine(machine) => machine,
                Scope::Agent(address) => &address.machine,
            };
            if online(status, machine) {
                let machine = status.machines.iter_mut().find(|m| m.name == *machine);
                for agent in &mut machine.unwrap().agents {
                    let (applies, own) = match scope {
                        Scope::Machine(_) => (
                            agent.policy.source != PolicySource::Agent,
                            PolicySource::Machine,
                        ),
                        Scope::Agent(address) => (address.agent == agent.name, PolicySource::Agent),
                    };
                    if applies {
                        agent.policy = Resolved {
                            policy: policy.unwrap_or_default(),
                            source: policy.map_or(PolicySource::Default, |_| own),
                        };
                    }
                }
            }
        }
        Request::SetTeam {
            team,
            agent,
            member,
        } => data::set_team(status, team, agent, *member),
        Request::RenameMachine { machine, name } => {
            if status.machines.iter().any(|m| m.name == *name) {
                return Reply::Failed(Failure {
                    code: "machine.name_taken".into(),
                    message: format!("another machine is already called {name}"),
                    why: "names must differ within a session".into(),
                    fix: "choose another name".into(),
                });
            }
            for found in status.machines.iter_mut().filter(|m| m.name == *machine) {
                found.name = name.clone();
            }
        }
        Request::SetPopups { popups } => status.popups = *popups,
        Request::SetFastSending { enabled } => status.fast_sending = *enabled,
        Request::SetOrchestrator { agent } => status.orchestrator = Some(agent.clone()),
        Request::RestartAgent { .. } | Request::Update { .. } => {}
        Request::DismissAgent { agent } => {
            if online(status, &agent.machine) {
                let machine = status.machines.iter_mut().find(|m| m.name == agent.machine);
                machine.unwrap().agents.retain(|a| a.name != agent.agent);
            }
        }
        Request::Send { to, .. } => {
            let to: Vec<Address> = match to {
                murmur_core::Recipient::Agent(address) => vec![address.clone()],
                murmur_core::Recipient::Team(name) => {
                    let team = status.teams.iter().find(|team| team.name == *name);
                    team.unwrap().members.clone()
                }
            };
            let sent = |to: Address| Sent {
                id: EntryId {
                    author: data::id(1),
                    sequence: 9000,
                },
                state: if online(status, &to.machine) {
                    Delivery::Delivered
                } else {
                    Delivery::Queued
                },
                to,
            };
            return Reply::Sent {
                messages: to.into_iter().map(sent).collect(),
            };
        }
        Request::SaveFile { hash, folder } => {
            let (name, content) = data::file(hash);
            let path = folder.join(name);
            std::fs::write(&path, content).unwrap();
            return Reply::Saved { path };
        }
        Request::CopyFiles { .. } => {}
        Request::RemoveMachine { machine } => status.machines.retain(|m| m.name != *machine),
        Request::RevokePhone { phone } => status.phones.retain(|other| other != phone),
        Request::SetWeb { enabled } => {
            status.web = enabled.then(|| "http://station.example.ts.net:47801/".into());
        }
        Request::PairPhone => {
            return Reply::PairCode {
                url: format!("http://127.0.0.1:1/#pair={}", "7".repeat(32)),
                expires: data::now() + 300_000,
            };
        }
        Request::SetPin { new, .. } => {
            status.pin_set = new.is_some();
            world.pin = new.as_ref().map(|pin| pin.0.clone());
        }
        Request::SetLimits { limits } => world.storage.limits = *limits,
        Request::SetFileLimits { limits } => world.storage.files = *limits,
        Request::ChangeNets { .. } => {}
        Request::Preview { hash, .. } => {
            // Only what starts with this is a picture.
            let picture = (hash[0] == 7).then(data::picture);
            return Reply::Preview { picture };
        }
        other => panic!("the page must never ask for {other:?}"),
    }
    Reply::Done
}

pub fn storage() -> Storage {
    Storage {
        kept: 1_204,
        bytes: 3_400_000,
        disk_free: 212_000_000_000,
        disk_total: 512_000_000_000,
        limits: Limits {
            messages: Some(1_000),
            clips: Some(500),
            bytes: Some(1_000_000_000),
        },
        received: 2_300_000_000,
        files: murmur_proto::FileLimits::default(),
    }
}

#[derive(Default, Clone)]
pub struct Memory(pub Arc<Mutex<Vec<Phone>>>);

impl PhoneStore for Memory {
    fn load(&self) -> Result<Vec<Phone>, String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn save(&self, phones: &[Phone]) -> Result<(), String> {
        *self.0.lock().unwrap() = phones.to_vec();
        Ok(())
    }
}

/// A server on a free local port, with its own daemon and folder.
pub struct Setup {
    pub daemon: Daemon,
    pub server: Server,
    pub phones: Arc<Phones>,
    pub store: Memory,
    /// Host and port, as in the Host header.
    pub host: String,
    pub folder: tempfile::TempDir,
}

pub async fn setup(port: u16) -> Setup {
    let folder = tempfile::tempdir().unwrap();
    let daemon = Daemon::start(folder.path().join("daemon.sock")).await;
    let store = Memory::default();
    let phones = Phones::open(Box::new(store.clone())).unwrap();
    let config = Config {
        listen: ([127, 0, 0, 1], port).into(),
        names: vec!["station.example.ts.net".into()],
        daemon: daemon.socket.clone(),
        downloads: folder.path().join("downloads"),
        pass: Some(Secret(PASS.into())),
    };
    let server = Server::start(config, phones.clone()).await.unwrap();
    let host = server.url()[7..].trim_end_matches('/').to_owned();
    Setup {
        daemon,
        server,
        phones,
        store,
        host,
        folder,
    }
}
