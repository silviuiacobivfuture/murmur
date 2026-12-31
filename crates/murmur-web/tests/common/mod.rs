//! A fake daemon that behaves like the real one towards its clients, and the
//! pieces needed to run the page against it.
#![allow(dead_code)]

pub mod afar;
pub mod board;
pub mod cards;
pub mod chat;
pub mod crowd;
pub mod data;
mod guard;
pub mod guided;
pub mod http;
pub mod inbox;
pub mod machines;
pub mod managed;
pub mod map;
pub mod nets;
pub mod own;
pub mod people;
pub mod permits;
mod phones;
pub mod router;
pub mod starts;
pub mod steering;
pub mod twins;
pub mod work;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use murmur_client::{Lines, Listener, Stream};
use murmur_core::{Address, PolicySource, Resolved};
use murmur_proto::{
    Activity, DefaultsAsk, Delivery, EntryId, Failure, Reply, Request, Scope, Secret, Sent, Status,
    Storage,
};
use murmur_web::{Book, Config, Https, Phones, Server};
pub use phones::Memory;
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
    /// The other rooms of this machine, by their ID.
    pub elsewhere: Vec<(String, World)>,
    pub work: work::Work,
    /// The password and the PIN that new rooms can take.
    pub defaults: (Option<Secret>, Option<Secret>),
    pub router: router::Router,
    pub starting: starts::Starting,
}

pub struct Daemon {
    pub world: Arc<Mutex<World>>,
    /// With the room it is about, where `None` is the first one.
    pub activity: broadcast::Sender<(Option<String>, Activity)>,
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
        let _ = self.activity.send((None, activity));
    }

    pub fn asked(&self) -> Vec<Request> {
        self.world.lock().unwrap().asked.clone()
    }
}

async fn client(
    stream: Stream,
    world: Arc<Mutex<World>>,
    activity: broadcast::Sender<(Option<String>, Activity)>,
) {
    let mut lines = Lines::new(stream);
    let (mut unlocked, mut place) = (false, None);
    while let Ok(Some(request)) = lines.read::<Request>().await {
        if request == Request::Subscribe {
            let mut updates = activity.subscribe();
            while let Ok((room, update)) = updates.recv().await {
                if room != place {
                    continue;
                }
                if lines.write(&Reply::Activity(update)).await.is_err() {
                    return;
                }
            }
            return;
        }
        let reply = {
            let mut world = world.lock().unwrap();
            match people::enter(&request, &mut world, &mut place) {
                Some(reply) => {
                    unlocked = false;
                    reply
                }
                None if request == Request::Inbox => inbox::list(&world),
                None => {
                    let is_first = place.is_none();
                    guard::guard(&request, world.at(&place), is_first, &mut unlocked)
                }
            }
        };
        let changes = guard::changes(&request);
        if lines.write(&reply).await.is_err() {
            return;
        }
        if changes {
            let _ = activity.send((place.clone(), Activity::StatusChanged));
            let _ = activity.send((place.clone(), Activity::HistoryChanged));
        }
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
        Request::History {
            before,
            limit,
            with,
        } => {
            let items = world.history.iter();
            let older = items
                .filter(|item| before.is_none_or(|before| item.timestamp < before))
                .filter(|item| with.as_ref().is_none_or(|with| work::is_with(item, with)));
            return Reply::Items {
                items: older.take((*limit).into()).cloned().collect(),
            };
        }
        Request::Login(ask) => {
            world.asked.push(request.clone());
            return own::answer(ask, &mut world.status, nets::PASSWORD);
        }
        Request::Defaults(ask) => {
            if *ask != DefaultsAsk::Show {
                world.asked.push(request.clone());
            }
            return people::defaults(&mut world.defaults, ask);
        }
        Request::Route(ask) => {
            world.asked.push(request.clone());
            return router::answer(&mut world.router, ask);
        }
        Request::Control(_)
        | Request::Start(_)
        | Request::Subagents(_)
        | Request::Context(_)
        | Request::Ssh(_) => {
            world.asked.push(request.clone());
            return starts::answer(&mut world.starting, &mut world.status, request);
        }
        Request::Find(ask) => return board::found::find(&world.status, world.history.iter(), ask),
        Request::Storage => return Reply::Storage(world.storage),
        Request::Nets => return Reply::Nets(nets::nets()),
        Request::Work(ask) => return work::page(&world.work, ask),
        Request::Machine(ask) => return machines::about(&mut world.starting.open.gauges, ask),
        Request::Block(ask) => return work::block(&world.work, ask),
        Request::Send { files, .. } | Request::CopyFiles { files } => {
            world.asked.push(request.clone());
            if let Some(reply) = take(world, files) {
                return reply;
            }
        }
        _ => world.asked.push(request.clone()),
    }
    if let Some(reply) = chat::answer(request, world) {
        return reply;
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
        Request::RenameMachine { machine, name } => {
            if status.machines.iter().any(|m| m.name == *name) {
                return Reply::Failed(Failure {
                    code: "machine.name_taken".into(),
                    message: format!("another machine is already called {name}"),
                    why: "names must differ within a room".into(),
                    fix: "choose another name".into(),
                });
            }
            for found in status.machines.iter_mut().filter(|m| m.name == *machine) {
                found.name = name.clone();
            }
        }
        Request::SetPopups { popups } => status.popups = *popups,
        Request::SetFastSending { enabled } => status.fast_sending = *enabled,
        Request::SetLead { agent } => status.lead = Some(agent.clone()),
        Request::Update { .. } | Request::Task(_) | Request::Plane(_) | Request::Updates(_) => {
            return board::answer(status, request);
        }
        Request::ForgetPaste => status.paste = None,
        Request::DismissAgent { agent } => {
            if online(status, &agent.machine) {
                let machine = status.machines.iter_mut().find(|m| m.name == agent.machine);
                machine.unwrap().agents.retain(|a| a.name != agent.agent);
            }
        }
        Request::Send { to, .. } => {
            let to: Vec<Address> = match to {
                murmur_core::Recipient::Agent(address) => vec![address.clone()],
                murmur_core::Recipient::Group(name) => {
                    let agents = status.settings.agents.iter();
                    let is_in = |work: &&murmur_proto::Work| {
                        let own = work.project.as_deref().map(murmur_proto::group_of);
                        name.as_str() == murmur_core::EVERYBODY
                            || own.as_deref() == Some(name.as_str())
                    };
                    agents
                        .filter(is_in)
                        .map(|work| work.agent.clone())
                        .collect()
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
        Request::SaveFile { hash, folder, .. } => {
            let (name, content) = data::file(hash);
            let path = folder.join(name);
            std::fs::write(&path, content).unwrap();
            return Reply::Saved { path };
        }
        Request::RemoveMachine { machine } => status.machines.retain(|m| m.name != *machine),
        Request::RevokePhone { phone } => status.phones.retain(|other| other != phone),
        Request::SetWeb { enabled } => {
            status.web = enabled.then(|| "http://station.example.ts.net:47801/".into());
        }
        Request::PairPhone => return people::code(),
        Request::SetPin { new, .. } | Request::ResetPin { new, .. } => {
            status.pin_set = new.is_some();
            world.pin = new.as_ref().map(|pin| pin.0.clone());
        }
        Request::SetLimits { limits } => world.storage.limits = *limits,
        Request::SetFileLimits { limits } => world.storage.files = *limits,
        Request::Preview { hash, .. } => return chat::preview(hash),
        Request::AskRole { .. }
        | Request::AnswerRole { .. }
        | Request::CancelRole { .. }
        | Request::SetMainOrder { .. }
        | Request::StartLead { .. }
        | Request::WaitForLead
        | Request::AllowStart { .. }
        | Request::AnswerDialog { .. } => cards::answer(request, status),
        Request::Arrange(murmur_proto::ArrangeAsk::SetGuide { hidden, skipped }) => {
            if let Some(guide) = &mut status.guide {
                (guide.hidden, guide.skipped) = (*hidden, skipped.clone());
            }
        }
        Request::RestartAgent { .. } | Request::ContinuePaste | Request::MarkRead { .. } => {}
        Request::ChangeNets { .. } | Request::CopyFiles { .. } => {}
        Request::PhonePasses { .. } => return people::passes(),
        other => {
            return managed::answer(other, status).unwrap_or_else(|| people::answer(other, status));
        }
    }
    Reply::Done
}

/// A server on a free local port.
pub struct Setup {
    pub daemon: Daemon,
    pub server: Server,
    pub phones: Arc<Phones>,
    pub store: Memory,
    /// Host and port, as in the Host header.
    pub host: String,
    pub folder: tempfile::TempDir,
    pub https: Https,
}

pub async fn setup(port: u16) -> Setup {
    setup_with(port, None).await
}

/// `book`: what the log would know about phones.
pub async fn setup_with(port: u16, book: Option<Arc<dyn Book>>) -> Setup {
    let folder = tempfile::tempdir().unwrap();
    let daemon = Daemon::start(folder.path().join("daemon.sock")).await;
    let (store, https) = (Memory::default(), Https::default());
    let phones = Phones::open(Box::new(store.clone())).unwrap();
    let config = Config {
        listen: ([127, 0, 0, 1], port).into(),
        names: vec!["station.example.ts.net".into()],
        daemon: daemon.socket.clone(),
        downloads: folder.path().join("downloads"),
        pass: Some(Secret(guard::PASS.into())),
        book,
        https: https.clone(),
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
        https,
    }
}
