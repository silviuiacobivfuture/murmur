//! Whole daemons that talk to each other over loopback, with stand-ins for Claude
//! and for Plane.
#![allow(clippy::unwrap_used, clippy::panic)]

mod false_plane;
mod flow;
mod stuck;

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_client::{Client, ClientError};
use murmur_core::{Label, Policy};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    Author, Change, Event, Item, MemberRoles, NamedAct, PlaneId, Refused, Reply, Request, Scope,
    Secret, Sender, Status, TaskAct, TaskAsk, TaskDraft, TaskInfo, TaskState, TeamPatch, TeamRole,
};
use tempfile::TempDir;
use tokio::{sync::oneshot, task::JoinHandle, time::timeout};

use self::false_plane::FalsePlane;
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
        news: Duration::ZERO,
        ..Timing::default()
    }
}

impl Machine {
    async fn start(addresses: &Addresses, timing: Timing) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let config = Config {
            folder: folder.path().join("data"),
            socket: socket(&folder),
            network: Network::Fixed(addresses.clone()),
            updater: None,
            starter: None,
            timing,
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
        reply.unwrap_or_else(|_| panic!("no reply to {request:?}"))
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
            Err(_) => panic!("never happened: {what}; {:#?}", self.status().await.tasks),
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

    async fn policy(&self, name: &str, policy: Policy) {
        let request = Request::SetPolicy {
            scope: Scope::Machine(name.parse().unwrap()),
            policy: Some(policy),
        };
        self.ask(request).await.unwrap();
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
        let request = Request::Turn {
            claude_session: session.into(),
            working,
            by_user: false,
            activity: None,
            title: None,
            answer: None,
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

fn project() -> PlaneId {
    PlaneId("11111111-0000-4000-8000-000000000001".into())
}

fn team() -> Label {
    "shop".parse().unwrap()
}

/// What the Human changes in the team by themselves.
fn change(machine: &Machine, change: Change) {
    let answer = |engine: &mut Engine| {
        let id = match engine.ask_change(Author::Human, change, "because", now()) {
            // Such as the role that everybody has at first.
            Err(EngineError::Refused(Refused::ChangeNothing)) => return Ok(()),
            id => id?,
        };
        let shown = engine.change_asked(id)?;
        let seen = engine.outcome(&shown)?.seen;
        engine.answer_change(id, true, &seen, now())
    };
    machine.hub.update(answer).unwrap();
}

/// The team `shop` with these members, a project, and tasks on.
fn set_team(machine: &Machine, members: &[(&str, &[TeamRole])]) {
    for (agent, roles) in members {
        let address = agent.parse().unwrap();
        let agent = |engine: &mut Engine| super::give::agent_ref(engine, &address);
        let agent = machine.hub.update(agent).unwrap();
        let member = Change::Member {
            team: team(),
            agent: agent.clone(),
            member: true,
            settings: vec![],
        };
        change(machine, member);
        let roles = roles.to_vec();
        let patch = TeamPatch {
            roles: vec![MemberRoles { agent, roles }],
            ..TeamPatch::default()
        };
        change(
            machine,
            Change::Team {
                team: team(),
                patch,
            },
        );
    }
    let project = Change::Project {
        team: team(),
        project: project(),
        key: "SHOP".into(),
        on: true,
        review: None,
    };
    change(machine, project);
    let on = true;
    change(machine, Change::Tasks { team: team(), on });
}

/// `one` on alpha leads, `api` on beta works and `eye` there reviews. Messages
/// arrive without a question.
async fn shop(timing: Timing) -> (Machine, Machine, FalsePlane) {
    let addresses = Addresses::default();
    let a = Machine::start(&addresses, timing).await;
    let b = Machine::start(&addresses, timing).await;
    let password = || Secret(PASSWORD.into());
    let create = Request::CreateRoom {
        room: "home".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: password(),
        another: false,
    };
    a.ask(create).await.unwrap();
    let Reply::Rooms { rooms, .. } = b.ask(Request::FindRooms).await.unwrap() else {
        panic!("no rooms");
    };
    let join = Request::Join {
        through: rooms[0].address,
        machine: "beta".parse().unwrap(),
        password: password(),
        room: None,
        another: false,
    };
    b.ask(join).await.unwrap();
    a.enable("s-one", "one").await;
    b.until("the lead", |status| status.lead.is_some()).await;
    b.enable("s-api", "api").await;
    b.enable("s-eye", "eye").await;
    a.until("all agents", |status| {
        let agents = status.machines.iter().map(|machine| machine.agents.len());
        agents.sum::<usize>() == 3
    })
    .await;
    a.policy("alpha", Policy::Auto).await;
    b.policy("beta", Policy::Auto).await;
    let plane = FalsePlane::start(&a, &b);
    let members: [(&str, &[TeamRole]); 3] = [
        ("one@alpha", &[]),
        ("api@beta", &[TeamRole::Worker]),
        ("eye@beta", &[TeamRole::Reviewer]),
    ];
    set_team(&a, &members);
    let has_tasks = |status: &Status| {
        let mut teams = status.teams.iter();
        teams.any(|team| team.settings.as_ref().is_some_and(|of| of.tasks))
    };
    b.until("the team", has_tasks).await;
    (a, b, plane)
}

fn agent(name: &str) -> Sender {
    Sender::Agent(name.parse().unwrap())
}

fn new(title: &str) -> NamedAct {
    TaskAct::New {
        team: "shop".parse().unwrap(),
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

fn finish(task: &str) -> NamedAct {
    TaskAct::Finish {
        task: task.into(),
        result: "Cards work.".into(),
        checked: "Paid with one.".into(),
    }
}

/// The lead makes a task. Returns its key in Plane, once it is there.
async fn made(a: &Machine, title: &str) -> String {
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
