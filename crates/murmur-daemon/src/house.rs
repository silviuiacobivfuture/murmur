//! The rooms that this machine is in. Each has a hub of its own: with its own
//! key, history, files, PIN and connections. They share the port, the local
//! socket, the web page, and what is known about running Claude instances.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::Ordering},
    time::Duration,
};

use murmur_core::{Label, MachineId};
use murmur_net::{Members, Port};
use murmur_proto::{Activity, Request, RoomInfo};
use tokio::{
    sync::{Mutex as AsyncMutex, MutexGuard, Notify, Semaphore},
    task::{JoinSet, block_in_place},
    time::timeout,
};

use crate::{
    DaemonError, FindClaude, Starter, Timing, changes,
    clipboard::Pastes,
    dial, dialogs,
    fleet::Fleet,
    guard, guide,
    hub::{Hub, Net, lock, now},
    inbox, machine, main_role, nets,
    news::{self, Checker},
    phones, plane, presence,
    profile::Profile,
    route,
    serve::Config,
    start, takeover, tasks, trust, upkeep, web, work,
};

/// Where all rooms but the first are kept, one folder for each. The
/// name is from when they were called sessions, see `profile`.
const FURTHER: &str = "sessions";
const CLOSE_TIMEOUT: Duration = Duration::from_millis(250);

/// One room, or the place for the first one.
pub(crate) struct Room {
    pub(crate) hub: Arc<Hub>,
    pub(crate) net: Net,
    /// The first one is in the data folder itself, as in versions that knew
    /// only one.
    pub(crate) is_first: bool,
}

pub(crate) struct House {
    pub(crate) folder: PathBuf,
    pub(crate) socket: PathBuf,
    pub(crate) network: crate::Network,
    fleet: Arc<Fleet>,
    pub(crate) port: Arc<Port>,
    /// The first one is always there, even without a room.
    rooms: Mutex<Vec<Arc<Room>>>,
    /// Held while entering another room, so that two attempts cannot mix.
    entering: AsyncMutex<()>,
    /// Held while the default password or PIN is used or changed.
    pub(crate) defaults: AsyncMutex<()>,
    /// One place for each Claude that chooses who gets a message.
    pub(crate) routing: Semaphore,
    pub(crate) pastes: Pastes,
    pub(crate) timing: Timing,
    /// `None` where murmur cannot start a Claude.
    pub(crate) starter: Option<Starter>,
    pub(crate) find_claude: Option<FindClaude>,
    pub(crate) find_tools: Option<guide::FindTools>,
    /// `None` where nobody can look for a new version.
    pub(crate) news: Option<Checker>,
    pub(crate) main_role: main_role::State,
    /// The room that has the page, see `web::room`.
    pub(crate) page: web::Kept,
    pub(crate) takeover: takeover::State,
    pub(crate) dialogs: dialogs::State,
    /// The network changed, so everything on it must be opened again.
    pub(crate) reopen: Notify,
    tasks: Mutex<JoinSet<()>>,
}

/// Lets the endpoint ask about membership.
struct Membership(std::sync::Weak<Hub>);

impl Members for Membership {
    fn contains(&self, machine: &MachineId) -> bool {
        self.0.upgrade().is_some_and(|hub| hub.trusts(*machine))
    }
}

impl House {
    pub(crate) async fn open(config: &Config) -> Result<Arc<Self>, DaemonError> {
        let port = Port::bind(config.network.listen_address())?;
        config.network.bound(port.local_address()?);
        let house = Arc::new(Self {
            folder: config.folder.clone(),
            socket: config.socket.clone(),
            network: config.network.clone(),
            fleet: Arc::new(Fleet::new(config.updater.clone(), config.version.clone())),
            port,
            rooms: Mutex::default(),
            entering: AsyncMutex::default(),
            defaults: AsyncMutex::default(),
            routing: Semaphore::new(route::AT_ONCE),
            pastes: Pastes::open(Profile::open(&config.folder)?),
            timing: config.timing,
            starter: config.starter.clone(),
            find_claude: config.find_claude.clone(),
            find_tools: config.find_tools.clone(),
            news: config.news.clone(),
            main_role: main_role::State::default(),
            page: web::Kept::default(),
            takeover: takeover::State::default(),
            dialogs: dialogs::State::default(),
            reopen: Notify::new(),
            tasks: Mutex::default(),
        });
        house.fleet.news.load(&Profile::open(&config.folder)?);
        house.open_room(&config.folder, true).await?;
        for folder in block_in_place(|| house.folders())? {
            // One damaged room must not keep the others from working.
            if let Err(error) = house.open_room(&folder, false).await {
                house.first().hub.problem(&error);
            }
        }
        house.page.restore(&house);
        upkeep::apply_sending(&house)?;
        house.spawn(main_role::run(house.clone()));
        house.spawn(takeover::run(house.clone()));
        house.spawn(start::run(house.clone()));
        house.spawn(changes::run(house.clone()));
        house.spawn(presence::run(house.clone()));
        house.spawn(dialogs::run(house.clone()));
        house.spawn(phones::run(house.clone()));
        house.spawn(trust::run(house.clone()));
        house.spawn(tasks::run(house.clone()));
        house.spawn(news::run(house.clone()));
        house.spawn(guide::run(house.clone()));
        house.spawn(plane::run(house.clone()));
        house.spawn(machine::run(house.clone()));
        house.spawn(work::follow(house.clone()));
        Ok(house)
    }

    /// The folders of further rooms in the order they were entered. Deletes
    /// what is left of those that were never complete.
    fn folders(&self) -> Result<Vec<PathBuf>, DaemonError> {
        let all = self.folder.join(FURTHER);
        if !all.try_exists()? {
            return Ok(Vec::new());
        }
        let mut folders = Vec::new();
        for entry in std::fs::read_dir(all)? {
            let folder = entry?.path();
            let profile = Profile::open(&folder)?;
            profile.finish_erasing()?;
            if profile.enrolment().is_ok_and(|found| found.is_none()) {
                std::fs::remove_dir_all(&folder)?;
            } else {
                folders.push(folder);
            }
        }
        folders.sort();
        Ok(folders)
    }

    async fn open_room(&self, folder: &Path, is_first: bool) -> Result<Arc<Room>, DaemonError> {
        let profile = Profile::open(folder)?;
        let hub = Hub::open(
            profile,
            self.network.clone(),
            self.socket.clone(),
            self.fleet.clone(),
        )?;
        let members = Arc::new(Membership(Arc::downgrade(&hub)));
        let net = Arc::new(self.port.open(hub.key.clone(), members));
        net.serve(hub.room_id().as_ref());
        let room = Arc::new(Room {
            hub: hub.clone(),
            net: net.clone(),
            is_first,
        });
        {
            let mut rooms = lock(&self.rooms);
            match rooms.first_mut() {
                // In one step, since there must always be a first one.
                Some(first) if is_first => *first = room.clone(),
                _ => rooms.push(room.clone()),
            }
        }
        nets::refresh(&hub).await;
        hub.spawn(dial::connector(hub.clone(), net));
        hub.spawn(dial::watch_sleep(hub.clone()));
        hub.spawn(upkeep::run(hub.clone()));
        Ok(room)
    }

    /// What belongs to the machine and to no room.
    pub(crate) fn profile(&self) -> Result<Profile, DaemonError> {
        Profile::open(&self.folder)
    }

    pub(crate) fn rooms(&self) -> Vec<Arc<Room>> {
        lock(&self.rooms).clone()
    }

    /// The one in the data folder itself. See also `web::room`.
    pub(crate) fn first(&self) -> Arc<Room> {
        lock(&self.rooms)[0].clone()
    }

    /// For those who do not say which room they mean.
    pub(crate) fn usual(&self) -> Arc<Room> {
        let rooms = self.rooms();
        let is_used = |room: &&Arc<Room>| {
            room.hub.is_in_room() && !room.hub.is_leaving.load(Ordering::Relaxed)
        };
        let used = rooms.iter().find(is_used);
        used.unwrap_or(&rooms[0]).clone()
    }

    /// For what concerns the machine, whichever room a screen shows.
    pub(crate) fn tell_all(&self, activity: &Activity) {
        for room in self.rooms() {
            room.hub.tell(activity.clone());
        }
    }

    pub(crate) fn room_of(&self, endpoint: u64) -> Option<Arc<Room>> {
        let mut rooms = self.rooms().into_iter();
        rooms.find(|room| room.net.number() == endpoint)
    }

    /// The room that a Claude instance takes part in. It can only be one.
    pub(crate) fn room_with(&self, claude_session: &str) -> Option<Arc<Room>> {
        let is_here = |room: &Arc<Room>| {
            let found = room
                .hub
                .with(|active| active.engine.address(claude_session));
            found.is_ok()
        };
        self.rooms().into_iter().find(is_here)
    }

    /// Finds a room by its name, or by the beginning of its ID.
    pub(crate) fn find(&self, typed: &str) -> Result<Arc<Room>, DaemonError> {
        let all: Vec<_> = self
            .rooms()
            .into_iter()
            .filter_map(|room| Some((room.hub.room()?, room)))
            .collect();
        let named = all.iter().filter(|((_, name), _)| name.as_str() == typed);
        let mut found: Vec<_> = named.collect();
        if found.is_empty() && typed.len() >= 4 {
            let typed = typed.to_lowercase();
            let by_id = all
                .iter()
                .filter(|((id, _), _)| hex(id).starts_with(&typed));
            found = by_id.collect();
        }
        match found.as_slice() {
            [] => Err(DaemonError::UnknownRoom(typed.into())),
            [(_, room)] => Ok(room.clone()),
            _ => Err(DaemonError::AmbiguousRoom(typed.into())),
        }
    }

    /// Every room, for display. `current` is the one that is being shown.
    pub(crate) fn room_infos(&self, current: &Hub) -> Vec<RoomInfo> {
        let page = web::room(self);
        let info = |room: Arc<Room>| {
            let hub = &room.hub;
            let links = lock(&hub.links).len();
            let info = hub.with(|active| {
                let engine = &active.engine;
                let agents = engine.agents().into_iter().map(|agent| agent.name);
                let is_own = !engine.is_foreign_room();
                Ok::<_, DaemonError>(RoomInfo {
                    id: hex(&active.enrolment.room),
                    name: active.room_name(),
                    owner: engine.human_name(None),
                    is_own,
                    is_shown: std::ptr::eq(Arc::as_ptr(hub), current),
                    has_page: Arc::ptr_eq(hub, &page.hub),
                    machines: engine.machines().len(),
                    online: links + 1,
                    waiting: inbox::waiting(self, hub, active),
                    agents: agents.collect(),
                    pin_set: Some(guard::stored_pin(engine)?.1.is_some()),
                    is_ready: is_own.then(|| engine.lacks().is_empty()),
                })
            });
            info.ok()
        };
        self.rooms().into_iter().filter_map(info).collect()
    }

    /// Runs `enter` in an empty place, and removes the place again if
    /// that fails. `another` says that the Human wants more than one room.
    pub(crate) async fn enter<F: Future<Output = Result<(), DaemonError>>>(
        &self,
        another: bool,
        enter: impl FnOnce(Arc<Room>, Vec<([u8; 16], Label)>) -> F,
    ) -> Result<Arc<Room>, DaemonError> {
        let _entering: MutexGuard<'_, ()> = self.entering.lock().await;
        let rooms = self.rooms();
        let known: Vec<_> = rooms.iter().filter_map(|room| room.hub.room()).collect();
        if !known.is_empty() && !another {
            return Err(DaemonError::AlreadyInRoom);
        }
        let room = match rooms[0].hub.is_in_room() {
            false => rooms[0].clone(),
            // Its name keeps them in order.
            true => {
                let folder = self.folder.join(FURTHER).join(format!("{:013}", now()));
                self.open_room(&folder, false).await?
            }
        };
        let entered = enter(room.clone(), known).await;
        if let Err(error) = entered {
            // The first one stays, and so does one that is only slow to begin.
            if !room.is_first && !room.hub.is_in_room() {
                self.close_room(&room).await?;
            }
            return Err(error);
        }
        // Every screen lists the rooms.
        self.tell_all(&Activity::StatusChanged);
        Ok(room)
    }

    /// Leaves a room for good, and deletes what is kept of it.
    pub(crate) async fn close_room(&self, room: &Arc<Room>) -> Result<(), DaemonError> {
        lock(&self.rooms).retain(|other| !Arc::ptr_eq(other, room) || other.is_first);
        room.net.serve(None);
        self.shut(room).await;
        block_in_place(|| room.hub.profile.erase())?;
        if room.is_first {
            // If this fails, the old one stays, which does nothing any more.
            self.open_room(&self.folder, true).await?;
        } else {
            block_in_place(|| room.hub.profile.remove())?;
        }
        self.tell_all(&Activity::StatusChanged);
        Ok(())
    }

    /// Ends everything that a room does. Its peers are told at once.
    async fn shut(&self, room: &Room) {
        let mut tasks = room.hub.close();
        tasks.shutdown().await;
        web::stop(&room.hub).await;
        for link in lock(&room.hub.links).values() {
            link.peer.connection.close(0_u32.into(), b"");
        }
        room.hub.deactivate();
    }

    pub(crate) async fn close(&self) {
        let mut tasks = std::mem::take(&mut *lock(&self.tasks));
        tasks.shutdown().await;
        for room in self.rooms() {
            self.shut(&room).await;
        }
        // Half-open connections would hold this up for seconds, and nothing
        // depends on them.
        let _ = timeout(CLOSE_TIMEOUT, self.port.close()).await;
    }

    pub(crate) fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        let mut tasks = lock(&self.tasks);
        while tasks.try_join_next().is_some() {}
        tasks.spawn(task);
    }
}

/// The Claude instance that a request is about, if it is about one.
pub(crate) fn instance(request: &Request) -> Option<&str> {
    match request {
        Request::EnableAgent { claude_session, .. }
        | Request::DisableAgent { claude_session }
        | Request::FindAgent { claude_session }
        | Request::AgentOffline { claude_session }
        | Request::AskUser { claude_session, .. }
        | Request::Turn { claude_session, .. }
        | Request::Subagent { claude_session, .. }
        | Request::Launched { claude_session, .. }
        | Request::Receive { claude_session }
        | Request::Wait { claude_session }
        | Request::Handover { claude_session, .. }
        | Request::OpenDialog { claude_session, .. }
        | Request::DialogDone { claude_session, .. }
        | Request::Transcript { claude_session, .. } => Some(claude_session),
        Request::Subagents(ask) => ask.claude_session(),
        _ => None,
    }
}

pub(crate) fn hex(id: &[u8; 16]) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}
