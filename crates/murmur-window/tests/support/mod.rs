//! A small daemon with realistic data. It is used by the tests and examples and
//! never touches anything outside its socket.
#![allow(dead_code)]

pub mod cards;
pub mod data;
pub mod herdr;
pub mod inbox;
pub mod look;
#[path = "../../../murmur-web/tests/common/managed.rs"]
pub mod managed;
pub mod past;
pub mod people;
pub mod reading;
pub mod real;
pub mod sending;
pub mod stage;
pub mod talks;
pub mod twins;
pub mod work;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, atomic::AtomicUsize, atomic::Ordering},
    time::Duration,
};

use murmur_client::{Lines, Listener, Stream};
use murmur_core::{Policy, PolicySource, Resolved};
use murmur_proto::{
    Activity, Attachment, ChangeAsk, EntryId, Failure, Item, Reply, Request, Scope, Sender, Status,
    TeamInfo,
};
use tokio::sync::{broadcast, oneshot};

pub struct State {
    pub status: Status,
    /// Newest first.
    pub history: Vec<Item>,
    pub pin: Option<String>,
    /// Fails every action with this, to show errors.
    pub refuse: Option<Failure>,
    /// Requests other than `Status` and `History`, in the order they came.
    pub seen: Vec<Request>,
    /// Other rooms by their ID, each with a state of its own.
    pub elsewhere: Vec<(String, State)>,
    /// Answers of agents that the Human has read.
    pub read: Vec<EntryId>,
    /// What the agents did.
    pub work: work::Work,
}

/// Runs until it is dropped.
pub struct Fake {
    pub state: Arc<Mutex<State>>,
    pub requests: Arc<AtomicUsize>,
    activity: broadcast::Sender<Activity>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Fake {
    pub fn start(socket: PathBuf, state: State) -> Self {
        Self::share(socket, Arc::new(Mutex::new(state)))
    }

    /// Continues with the state of an earlier one, like a restarted daemon.
    pub fn share(socket: PathBuf, state: Arc<Mutex<State>>) -> Self {
        let (activity, _) = broadcast::channel(256);
        let (stop, stopped) = oneshot::channel();
        let (ready, started) = std::sync::mpsc::channel();
        let requests = Arc::new(AtomicUsize::new(0));
        let server = Server {
            state: state.clone(),
            activity: activity.clone(),
            requests: requests.clone(),
        };
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let mut listener = Listener::bind(&socket).await.unwrap();
                ready.send(()).unwrap();
                let accept = async {
                    loop {
                        let stream = listener.accept().await.unwrap();
                        tokio::spawn(server.clone().serve(Lines::new(stream)));
                    }
                };
                tokio::select! { () = accept => {}, _ = stopped => {} }
            });
        });
        started.recv().unwrap();
        Self {
            state,
            requests,
            activity,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    pub fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state.lock().unwrap());
        self.tell(Activity::StatusChanged);
        self.tell(Activity::HistoryChanged);
    }

    pub fn tell(&self, activity: Activity) {
        let _ = self.activity.send(activity);
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Clone)]
struct Server {
    state: Arc<Mutex<State>>,
    activity: broadcast::Sender<Activity>,
    requests: Arc<AtomicUsize>,
}

impl Server {
    /// Until there is something new, if the request says so.
    async fn wait(&self, request: &Request, place: &Option<String>) {
        let Request::Work(ask) = request else { return };
        let seen = |state: &mut State| state.at(place).seen.push(request.clone());
        seen(&mut self.state.lock().unwrap());
        let end = tokio::time::Instant::now() + Duration::from_millis(ask.wait_ms.into());
        while tokio::time::Instant::now() < end {
            if !work::is_waiting(&self.state.lock().unwrap().at(place).work, request) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    async fn serve(self, mut lines: Lines<Stream>) {
        let mut unlocked = false;
        let mut place = None;
        while let Ok(Some(request)) = lines.read::<Request>().await {
            self.requests.fetch_add(1, Ordering::Relaxed);
            if request == Request::Subscribe {
                let mut activity = self.activity.subscribe();
                while let Ok(activity) = activity.recv().await {
                    if lines.write(&Reply::Activity(activity)).await.is_err() {
                        return;
                    }
                }
                return;
            }
            self.wait(&request, &place).await;
            let reply = {
                let mut state = self.state.lock().unwrap();
                match &request {
                    Request::Select { room } => state.select(room, &mut place),
                    Request::AcceptInvitation { .. } => state.join(&request, &mut place),
                    // About all rooms, and asked again after each change.
                    Request::Inbox => inbox::list(&state),
                    _ => state.at(&place).answer(&request, &mut unlocked),
                }
            };
            tokio::time::sleep(Duration::from_millis(1)).await;
            if lines.write(&reply).await.is_err() {
                return;
            }
            let reads = matches!(
                request,
                Request::Status
                    | Request::History { .. }
                    | Request::Inbox
                    | Request::Select { .. }
                    | Request::Work(_)
                    | Request::Block(_)
            );
            if !reads {
                let _ = self.activity.send(Activity::StatusChanged);
                let _ = self.activity.send(Activity::HistoryChanged);
            }
        }
    }
}

fn failure(code: &str, message: &str, why: &str, fix: &str) -> Reply {
    Reply::Failed(data::failure(code, message, why, fix))
}

impl State {
    fn answer(&mut self, request: &Request, unlocked: &mut bool) -> Reply {
        match request {
            Request::Status => return Reply::Status(self.status.clone()),
            Request::History {
                before,
                limit,
                with,
            } => {
                let older = |item: &&Item| {
                    before.is_none_or(|time| item.timestamp < time)
                        && with.as_ref().is_none_or(|with| talks::is_with(item, with))
                };
                let items = self.history.iter().filter(older);
                return Reply::Items {
                    items: items.take(usize::from(*limit)).cloned().collect(),
                };
            }
            // Noted before it waited.
            Request::Work(_) => {}
            _ => self.seen.push(request.clone()),
        }
        if let Request::Unlock { pin } = request {
            *unlocked = self.pin.as_ref() == Some(&pin.0);
            return if *unlocked {
                Reply::Done
            } else {
                failure(
                    "control.wrong_pin",
                    "the PIN is wrong",
                    "it does not match the one set for this room",
                    "try again; after five wrong attempts you have to wait a minute",
                )
            };
        }
        if self.pin.is_some() && !*unlocked && protected(request) {
            return failure(
                "control.locked",
                "this action needs your PIN",
                "a PIN protects actions that only the Human may take",
                "run the command in a terminal, or use the window or your phone",
            );
        }
        if self.pin.is_none() && frees(request) {
            return failure(
                "change.needs_pin",
                "this needs a PIN first",
                "any program could allow it",
                "set one",
            );
        }
        if let Some(failure) = &self.refuse {
            return Reply::Failed(failure.clone());
        }
        self.apply(request)
    }

    fn apply(&mut self, request: &Request) -> Reply {
        match request {
            Request::SetPin { new, .. } => {
                self.pin = new.as_ref().map(|pin| pin.0.clone());
                self.status.pin_set = self.pin.is_some();
            }
            Request::Send {
                to,
                text,
                files,
                reply_to,
                ..
            } => {
                let questions = &mut self.status.questions;
                questions.retain(|item| Some(item.id) != *reply_to);
                return self.send(to, text, files.len());
            }
            Request::MarkRead { answers } => self.read.extend(answers),
            Request::Decide { message, .. } => {
                self.status.approvals.retain(|item| item.id != *message);
            }
            Request::SetPolicy {
                scope: Scope::Agent(address),
                policy,
            } => {
                for machine in self.status.machines.iter_mut().filter(|m| m.online) {
                    let here = machine.name == address.machine;
                    for agent in &mut machine.agents {
                        if here && agent.name == address.agent {
                            agent.policy =
                                policy.map_or(Policy::resolve(None, None), |policy| Resolved {
                                    policy,
                                    source: PolicySource::Agent,
                                });
                        }
                    }
                }
            }
            Request::RenameMachine { machine, name } => {
                for known in &mut self.status.machines {
                    if known.name == *machine {
                        known.name = name.clone();
                    }
                }
            }
            Request::SetTeam {
                team,
                agent,
                member,
            } => self.set_team(team, agent, *member),
            Request::SaveFile { folder, .. } => {
                return Reply::Saved {
                    path: folder.join("trace-2.json"),
                };
            }
            Request::Preview { .. } => {
                return Reply::Preview {
                    picture: Some(data::picture()),
                };
            }
            Request::Work(ask) => return work::page(&self.work, ask),
            Request::Block(ask) => return work::block(&self.work, ask),
            Request::Storage => return Reply::Storage(data::storage()),
            Request::Nets => return Reply::Nets(data::nets()),
            Request::ChangeNets { password, .. } if password.0 != data::PASSWORD => {
                return Reply::Failed(Failure {
                    code: "pair.rejected".into(),
                    message: "that is not the password".into(),
                    why: "it differs".into(),
                    fix: "try again".into(),
                });
            }
            Request::Invite { password, .. } => return people::invited(password.as_ref()),
            Request::SetWeb { enabled } => {
                self.status.web = enabled.then(|| "https://desk.tail1234.ts.net:8443".into());
            }
            Request::PairPhone => {
                return Reply::PairCode {
                    url: "https://desk.tail1234.ts.net:8443/pair#k7Qm2xW9vT4pLr8s".into(),
                    expires: data::now() + 119_500,
                };
            }
            _ => {
                if let Some(reply) = managed::answer(request, &mut self.status) {
                    return reply;
                }
                cards::answer(request, &mut self.status);
            }
        }
        Reply::Done
    }

    fn set_team(&mut self, name: &murmur_core::Label, agent: &murmur_core::Address, member: bool) {
        let teams = &mut self.status.teams;
        if !teams.iter().any(|team| team.name == *name) {
            teams.push(TeamInfo {
                name: name.clone(),
                members: vec![],
                settings: None,
            });
        }
        for team in teams.iter_mut().filter(|team| team.name == *name) {
            team.members.retain(|known| known != agent);
            if member {
                team.members.push(agent.clone());
            }
        }
        teams.retain(|team| !team.members.is_empty());
    }
}

/// What a room without a PIN refuses.
fn frees(request: &Request) -> bool {
    matches!(
        request,
        Request::SetPolicy {
            policy: Some(Policy::Auto),
            ..
        } | Request::Change(ChangeAsk::Answer { allow: true, .. })
    )
}

fn protected(request: &Request) -> bool {
    matches!(
        request,
        Request::Send {
            from: Sender::User,
            ..
        } | Request::Decide { allow: true, .. }
            | Request::SetPolicy { .. }
            | Request::RemoveMachine { .. }
            | Request::ChangePassword { .. }
            | Request::SetWeb { .. }
            | Request::PairPhone
            | Request::RevokePhone { .. }
            | Request::SetPin { .. }
            | Request::Work(_)
            | Request::Block(_)
            | Request::Change(ChangeAsk::Answer { allow: true, .. })
            | Request::CreateRoom { .. }
            | Request::Leave
    ) || cards::protected(request)
}

pub fn attachment(name: &str) -> Attachment {
    data::file(name, 1_000)
}
