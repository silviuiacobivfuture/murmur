//! The rooms that this machine is in. Each has a hub of its own: with its own
//! key, history, files, PIN and connections. They share the port, the local
//! socket, the web page, and what is known about running Claude instances.

mod list;
mod members;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::Ordering},
    time::Duration,
};

use murmur_core::Label;
use murmur_net::Port;
use murmur_proto::Activity;
use tokio::{
    sync::{Mutex as AsyncMutex, MutexGuard, Notify, Semaphore},
    task::{JoinSet, block_in_place},
    time::timeout,
};

pub(crate) use crate::profile::hex;
use crate::{
    DaemonError, FindClaude, Starter, Timing, around, changes,
    clipboard::Pastes,
    contexts, control, dial, dialogs,
    fleet::Fleet,
    guide,
    hub::{Hub, Net, lock, now},
    human, limits,
    log::{self, Journal},
    login::Logins,
    machine, nets,
    news::{self, Checker},
    own::{self, Own},
    page, phones, plane, presence,
    profile::Profile,
    route, router,
    serve::Config,
    sounds, start, tasks, trust, upkeep, vitals, web, work,
};

/// Where all rooms but the first are kept, one folder for each. The
/// name is from when they were called sessions, see `profile`.
pub(crate) const FURTHER: &str = "sessions";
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
    pub(crate) program: control::Runner,
    /// Keys of murmur from a machine that shows this one in a stream.
    pub(crate) keys: control::Keys,
    /// Held while another network is begun.
    pub(crate) trying: AsyncMutex<()>,
    pub(crate) find_claude: Option<FindClaude>,
    pub(crate) find_tools: Option<guide::FindTools>,
    pub(crate) found: Mutex<guide::Around>,
    /// `None` where nobody can look for a new version.
    pub(crate) news: Option<Checker>,
    pub(crate) page_state: page::State,
    /// The room whose PIN protects the page, see `web::room`.
    pub(crate) page: web::Kept,
    pub(crate) dialogs: dialogs::State,
    /// The network changed, so everything on it must be opened again.
    pub(crate) reopen: Notify,
    /// The machines of the Human and their password, beside all rooms.
    pub(crate) own: Own,
    /// Where the Human is logged in.
    pub(crate) login: Logins,
    pub(crate) sounds: sounds::State,
    pub(crate) around: around::State,
    tasks: Mutex<JoinSet<()>>,
}

impl House {
    pub(crate) async fn open(
        config: &Config,
        port: Arc<Port>,
        journal: Journal,
    ) -> Result<Arc<Self>, DaemonError> {
        config.network.bound(port.local_address()?);
        let house = Arc::new(Self {
            folder: config.folder.clone(),
            socket: config.socket.clone(),
            network: config.network.clone(),
            fleet: Arc::new(Fleet::new(
                config.updater.clone(),
                config.version.clone(),
                config.find_claude.clone(),
                journal,
            )),
            port,
            rooms: Mutex::default(),
            entering: AsyncMutex::default(),
            defaults: AsyncMutex::default(),
            routing: Semaphore::new(route::AT_ONCE),
            pastes: Pastes::open(Profile::open(&config.folder)?),
            timing: config.timing,
            starter: config.starter.clone(),
            program: control::Runner::new(config.program.clone()),
            keys: control::Keys::default(),
            trying: AsyncMutex::default(),
            find_claude: config.find_claude.clone(),
            find_tools: config.find_tools.clone(),
            found: Mutex::default(),
            news: config.news.clone(),
            page_state: page::State::default(),
            page: web::Kept::default(),
            dialogs: dialogs::State::default(),
            reopen: Notify::new(),
            own: Own::default(),
            login: Logins::new(config.find_place.clone()),
            sounds: sounds::State::new(config.speaker.clone()),
            around: around::State::default(),
            tasks: Mutex::default(),
        });
        house.fleet.belongs_to(&house);
        house.fleet.load(&Profile::open(&config.folder)?);
        house.fleet.ssh.open(&house.network, &house.folder);
        house.fleet.ssh.offer_terminals(config);
        house.open_room(&config.folder, true).await?;
        for folder in block_in_place(|| house.folders())? {
            // One damaged room must not keep the others from working.
            if let Err(error) = house.open_room(&folder, false).await {
                house.first().hub.problem(&error);
            }
        }
        house.page.restore(&house);
        own::open(&house).await?;
        upkeep::apply_sending(&house)?;
        house.spawn(page::run(house.clone()));
        house.spawn(start::run(house.clone()));
        house.spawn(router::run(house.clone()));
        house.spawn(changes::run(house.clone()));
        house.spawn(presence::run(house.clone()));
        house.spawn(dialogs::run(house.clone()));
        house.spawn(phones::run(house.clone()));
        house.spawn(trust::run(house.clone()));
        house.spawn(tasks::run(house.clone()));
        house.spawn(news::run(house.clone()));
        house.spawn(guide::run(house.clone()));
        house.spawn(guide::watch(house.clone()));
        house.spawn(plane::run(house.clone()));
        house.spawn(contexts::spread::run(house.clone()));
        house.spawn(control::run_trial(house.clone()));
        house.spawn(control::run_later(house.clone()));
        house.spawn(machine::run(house.clone()));
        house.spawn(work::follow(house.clone()));
        house.spawn(own::run(house.clone()));
        house.spawn(sounds::run(house.clone()));
        house.spawn(log::run(house.clone()));
        house.spawn(vitals::run(house.clone()));
        house.spawn(human::follow_borrowed(house.clone()));
        house.spawn(around::run(house.clone()));
        house.spawn(limits::run(house.clone()));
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
        let room = self.build(folder, is_first, false)?;
        {
            let mut rooms = lock(&self.rooms);
            match rooms.first_mut() {
                // In one step, since there must always be a first one.
                Some(first) if is_first => *first = room.clone(),
                _ => rooms.push(room.clone()),
            }
        }
        begin(&room).await;
        Ok(room)
    }

    /// The group of the own machines, which is in no list of rooms.
    pub(crate) async fn open_own(&self, folder: &Path) -> Result<Arc<Room>, DaemonError> {
        let place = self.build(folder, false, true)?;
        begin(&place).await;
        Ok(place)
    }

    fn build(
        &self,
        folder: &Path,
        is_first: bool,
        is_hidden: bool,
    ) -> Result<Arc<Room>, DaemonError> {
        let profile = Profile::open(folder)?;
        let hub = Hub::open(
            profile,
            self.network.clone(),
            self.socket.clone(),
            self.fleet.clone(),
        )?;
        let members = Arc::new(members::Membership(Arc::downgrade(&hub)));
        let net = Arc::new(match is_hidden {
            true => self.port.open_hidden(hub.key.clone(), members),
            false => self.port.open(hub.key.clone(), members),
        });
        net.serve(hub.room_id().as_ref());
        Ok(Arc::new(Room { hub, net, is_first }))
    }

    pub(crate) fn shared(&self) -> Result<Arc<Self>, DaemonError> {
        let closing = || murmur_engine::EngineError::Internal.into();
        self.fleet.house().ok_or_else(closing)
    }

    /// What belongs to the machine and to no room.
    pub(crate) fn profile(&self) -> Result<Profile, DaemonError> {
        Profile::open(&self.folder)
    }

    pub(crate) fn rooms(&self) -> Vec<Arc<Room>> {
        lock(&self.rooms).clone()
    }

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
        let mut rooms = self.rooms().into_iter().chain(self.own.places());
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
        self.rooms_and_group().into_iter().find(is_here)
    }

    /// The password that was typed for a room is not compared with that of the room yet.
    pub(crate) fn is_entering(&self) -> bool {
        self.entering.try_lock().is_err()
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
        start::forget_folders(self)?;
        self.tell_all(&Activity::StatusChanged);
        Ok(())
    }

    /// Leaves a group of own machines for another one.
    pub(crate) async fn close_own(&self, place: &Arc<Room>) -> Result<(), DaemonError> {
        place.net.serve(None);
        self.shut(place).await;
        block_in_place(|| {
            place.hub.profile.erase()?;
            place.hub.profile.remove()
        })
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
        self.fleet.ssh.close();
        let mut tasks = std::mem::take(&mut *lock(&self.tasks));
        tasks.shutdown().await;
        for room in self.rooms().into_iter().chain(self.own.places()) {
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

/// Lets it look for its other machines.
async fn begin(Room { hub, net, is_first }: &Room) {
    nets::refresh(hub).await;
    hub.spawn(dial::connector(hub.clone(), net.clone()));
    hub.spawn(dial::watch_sleep(hub.clone(), *is_first));
    hub.spawn(upkeep::run(hub.clone()));
}
