//! Whole daemons that talk to each other over loopback, with stand-ins for Claude
//! and for Plane.
#![allow(clippy::unwrap_used, clippy::panic)]

mod false_plane;
mod flow;
mod gate;
mod groups;
mod in_plane;
mod levels;
mod one_account;
mod pace;
mod page;
mod picture;
mod plan;
mod plane;
mod program;
mod proof;
mod refused;
mod rewritten;
mod shop;
mod stuck;
mod whole;
mod words;

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_client::{Client, ClientError, place::Place};
use murmur_core::Policy;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    AgentRoles, Author, Change, Event, Item, LoginAsk, NamedAct, PlaneId, ProjectRef, Refused,
    Reply, Request, RoomPatch, Scope, Secret, Sender, Status, TaskAct, TaskAsk, TaskDraft,
    TaskInfo, TaskState, TurnEnd, WorkRole,
};
use tempfile::TempDir;
use tokio::{sync::oneshot, task::JoinHandle, time::timeout};

use self::{
    false_plane::FalsePlane,
    shop::{change, project, shop},
};
use crate::{
    Config, DaemonError, Network, Timing,
    hub::{Hub, now},
    serve::run_shown,
};

const PATIENCE: Duration = Duration::from_secs(60);
const PASSWORD: &str = "correct horse battery";
/// Nothing happens by the clock, unless a test wants it.
const LONG: Duration = Duration::from_secs(3_600);

type Addresses = Arc<Mutex<Vec<SocketAddr>>>;

struct Machine {
    folder: TempDir,
    /// Where its clients sit from now on.
    place: Arc<Mutex<Place>>,
    hub: Arc<Hub>,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<Result<(), DaemonError>>>,
}

fn timing() -> Timing {
    Timing {
        look: Duration::from_millis(100),
        missing: LONG,
        own_net: Duration::ZERO,
        give_back: LONG,
        silent: LONG,
        task_news: Duration::ZERO,
        ..Timing::default()
    }
}

impl Machine {
    async fn start(addresses: &Addresses, timing: Timing) -> Self {
        Self::on(
            tempfile::tempdir().unwrap(),
            addresses,
            timing,
            crate::VERSION,
        )
        .await
    }

    /// The same machine again, after `stop`.
    async fn resume(self, addresses: &Addresses, timing: Timing) -> Self {
        self.resume_as(addresses, timing, crate::VERSION).await
    }

    /// With another version of murmur.
    async fn resume_as(self, addresses: &Addresses, timing: Timing, version: &str) -> Self {
        assert!(self.stop.is_none(), "it still runs");
        Self::on(self.folder, addresses, timing, version).await
    }

    async fn on(folder: TempDir, addresses: &Addresses, timing: Timing, version: &str) -> Self {
        let place = Arc::new(Mutex::new(Place::Terminal("tests".into())));
        let at = place.clone();
        let config = Config {
            find_place: Some(Arc::new(move |_| at.lock().unwrap().clone())),
            folder: folder.path().join("data"),
            socket: socket(&folder),
            network: Network::Fixed(addresses.clone()),
            updater: None,
            starter: None,
            terminal: None,
            find_claude: None,
            find_tools: None,
            timing,
            version: version.into(),
            news: None,
            program: None,
            speaker: None,
        };
        let (stop, stopped) = oneshot::channel::<()>();
        let (show, shown) = oneshot::channel();
        let show = Mutex::new(Some(show));
        let task = tokio::spawn(async move {
            let tell = |house: &Arc<crate::house::House>| {
                if let Some(show) = show.lock().unwrap().take() {
                    _ = show.send(house.first().hub.clone());
                }
            };
            run_shown(config, tell, async { _ = stopped.await }).await
        });
        let hub = timeout(PATIENCE, shown).await.unwrap().unwrap();
        let machine = Self {
            folder,
            hub,
            place,
            stop: Some(stop),
            task: Some(task),
        };
        // Then it is on the network as well.
        machine.status().await;
        machine
    }

    async fn stop(&mut self) {
        _ = self.stop.take().unwrap().send(());
        let ended = timeout(PATIENCE, self.task.take().unwrap()).await;
        ended.unwrap().unwrap().unwrap();
    }

    async fn ask(&self, request: Request) -> Result<Reply, ClientError> {
        let mut client = Client::connect(&socket(&self.folder)).await?;
        let reply = timeout(PATIENCE, client.request(&request)).await;
        let reply = reply.unwrap_or_else(|_| panic!("no reply to {request:?}"))?;
        // To choose or bring a password logs nobody in.
        if matches!(request, Request::CreateRoom { .. } | Request::Join { .. }) {
            let password = Secret(PASSWORD.into());
            let once = false;
            let log_in = Request::Login(LoginAsk::In { password, once });
            client.request(&log_in).await?;
        }
        Ok(reply)
    }

    async fn status(&self) -> Status {
        match self.ask(Request::Status).await.unwrap() {
            Reply::Status(status) => status,
            other => panic!("{other:?}"),
        }
    }

    async fn until(&self, what: &str, done: impl Fn(&Status) -> bool) -> Status {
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
            Err(_) => {
                let status = self.status().await;
                let (tasks, plane) = (status.tasks, status.plane);
                let log = std::fs::read_to_string(self.folder.path().join("data/log/log.jsonl"));
                panic!("never happened: {what}; {tasks:#?}\n{plane:#?}\n{log:?}")
            }
        }
    }

    async fn until_task(&self, state: TaskState) -> TaskInfo {
        let status = self.until(state.word(), |status| {
            status.tasks.iter().any(|task| task.state == state)
        });
        let tasks = status.await.tasks;
        tasks.into_iter().find(|task| task.state == state).unwrap()
    }

    async fn enable(&self, session: &str, name: &str) {
        let request = Request::EnableAgent {
            claude_session: session.into(),
            name: Some(name.parse().unwrap()),
            title: None,
            folder: "/work".into(),
            switch: false,
        };
        self.ask(request).await.unwrap();
    }

    /// What the Human allowed here. How they do that is tested in `changes`.
    fn policy(&self, name: &str, policy: Policy) {
        let scope = Scope::Machine(name.parse().unwrap());
        let set = |engine: &mut Engine| engine.set_policy(&scope, Some(policy), now());
        self.hub.update(set).unwrap();
    }

    async fn act(&self, from: Sender, act: NamedAct) -> Result<Reply, ClientError> {
        let sure = false;
        self.ask(Request::Task(TaskAsk::Act { from, act, sure }))
            .await
    }

    /// The texts that a hook gets which waits for them, as one does while its
    /// Claude is idle.
    async fn woken(&self, session: &str) -> String {
        let claude_session = session.into();
        texts(self.ask(Request::Wait { claude_session }).await.unwrap())
    }

    /// The same at the next turn.
    async fn turn(&self, session: &str) -> String {
        let claude_session = session.into();
        texts(self.ask(Request::Receive { claude_session }).await.unwrap())
    }

    async fn works(&self, session: &str, working: bool) {
        self.reports(session, working, None).await;
    }

    async fn reports(&self, session: &str, working: bool, end: Option<TurnEnd>) {
        let request = Request::Turn {
            claude_session: session.into(),
            working,
            by_user: false,
            activity: None,
            title: None,
            answer: None,
            end,
        };
        self.ask(request).await.unwrap();
    }

    async fn ends(&self, session: &str) {
        let claude_session = session.into();
        self.ask(Request::AgentOffline { claude_session })
            .await
            .unwrap();
    }
}

fn socket(folder: &TempDir) -> std::path::PathBuf {
    if cfg!(windows) {
        let name = folder.path().file_name().unwrap().to_string_lossy();
        return format!(r"\\.\pipe\murmur-tasks-{name}").into();
    }
    folder.path().join("daemon.sock")
}

fn texts(reply: Reply) -> String {
    let Reply::Items { items } = reply else {
        panic!("{reply:?}");
    };
    let text = |item: &Item| match &item.event {
        Event::Message(message) => message.text.clone(),
        other => panic!("{other:?}"),
    };
    items.iter().map(text).collect::<Vec<_>>().join("\n---\n")
}

fn agent(name: &str) -> Sender {
    Sender::Agent(name.parse().unwrap())
}

fn new(title: &str) -> NamedAct {
    TaskAct::New {
        team: None,
        project: None,
        draft: TaskDraft {
            title: title.into(),
            why: "Many give up.".into(),
            done_when: "A card is charged.".into(),
            not: String::new(),
        },
        module: None,
        later: false,
    }
}

fn give(task: &str) -> NamedAct {
    TaskAct::Give {
        task: task.into(),
        to: "api@beta".parse().unwrap(),
        note: "Use the test shop.".into(),
    }
}

fn proof(key: &str) -> NamedAct {
    TaskAct::Proof {
        task: key.into(),
        tried: vec!["I paid with a card, and the order was paid.".into()],
        points: Vec::new(),
        text: None,
    }
}

fn finish(task: &str) -> NamedAct {
    TaskAct::Finish {
        task: task.into(),
        result: "Cards work.".into(),
        checked: "Paid with one.".into(),
    }
}

/// The lead makes a task. Returns its key in Plane, once it is there.
async fn made(a: &Machine, title: &str) -> String {
    // The first list of Plane may still be on its way.
    let has_plane = |active: &mut crate::hub::Active| Ok(active.engine.plane().is_some());
    let connected = async {
        while !a.hub.with::<_, DaemonError>(has_plane).unwrap() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(PATIENCE, connected).await.expect("no Plane");
    let made = a.act(agent("one"), new(title)).await.unwrap();
    assert!(matches!(made, Reply::Task(_)), "{made:?}");
    let is_it = |task: &TaskInfo| task.title == title && task.key.starts_with("SHOP-");
    let status = a
        .until("it is in Plane", |s| s.tasks.iter().any(is_it))
        .await;
    status.tasks.into_iter().find(is_it).unwrap().key
}

/// `api` has begun a task.
async fn begun(a: &Machine, b: &Machine) -> String {
    let key = made(a, "Customers can pay by card").await;
    b.until("it is known", |s| {
        s.tasks.iter().any(|task| task.key == key)
    })
    .await;
    a.act(agent("one"), give(&key)).await.unwrap();
    let told = b.woken("s-api").await;
    assert!(told.contains(&key), "{told}");
    b.works("s-api", true).await;
    a.until_task(TaskState::InWork).await;
    key
}
