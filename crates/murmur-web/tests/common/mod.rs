//! A fake daemon that behaves like the real one towards its clients, and the
//! pieces needed to run the page against it.
#![allow(dead_code)]

pub mod data;
pub mod http;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use murmur_client::{Lines, Listener, Stream};
use murmur_core::{Address, PolicySource, Resolved};
use murmur_proto::{Activity, Delivery, EntryId, Failure, Reply, Request, Scope, Sent, Status};
use murmur_web::{Config, Phone, PhoneStore, Phones, Server};
use tokio::{sync::broadcast, task::JoinHandle};

pub struct World {
    pub status: Status,
    pub history: Vec<murmur_proto::Item>,
    /// Every request except status, history and subscribe.
    pub asked: Vec<Request>,
}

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
        let reply = answer(&request, &mut world.lock().unwrap());
        let changes = !matches!(
            request,
            Request::Status | Request::History { .. } | Request::SaveFile { .. }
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
        other => panic!("the page must never ask for {other:?}"),
    }
    Reply::Done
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
        pass: None,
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
