//! State shared by all of the daemon's tasks.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use murmur_core::{Entry, Label, MachineId};
use murmur_engine::{Engine, Session};
use murmur_net::{Endpoint, MachineKey, Peer};
use murmur_pair::PairError;
use murmur_proto::{Activity, EntryId, Failure, Item, NetId, Transfer, decode, encode};
use murmur_store::{Blobs, Hash, Store};
use tokio::{
    sync::{Notify, broadcast, watch},
    task::JoinSet,
};

use crate::{
    DaemonError, Network,
    door::Door,
    fleet::{self, Fleet},
    hold::Hold,
    profile::{DATABASE, Enrolment, FILES, Profile},
    relay::Known,
    upkeep,
    web::Web,
};

const ACTIVITY_BACKLOG: usize = 256;
/// Where each member was last reached.
const ADDRESSES: &str = "addresses";

pub(crate) struct Active {
    pub(crate) enrolment: Enrolment,
    pub(crate) engine: Engine,
}

pub(crate) struct Link {
    pub(crate) peer: Peer,
    pub(crate) since: Instant,
    pub(crate) dialled: bool,
    /// Whether the other machine has shown that it accepts this one.
    pub(crate) greeted: bool,
    /// What the other machine's clock showed, and when.
    pub(crate) clock: Option<(Instant, u64)>,
    pub(crate) known: Option<Arc<Known>>,
}

impl Link {
    /// How far the two clocks are apart now, in milliseconds.
    pub(crate) fn skew(&self) -> Option<u64> {
        let (at, clock) = self.clock?;
        let clock = clock.saturating_add(at.elapsed().as_millis() as u64);
        Some(clock.abs_diff(now()))
    }
}

pub(crate) struct Hub {
    pub(crate) profile: Profile,
    pub(crate) key: MachineKey,
    pub(crate) network: Network,
    pub(crate) fleet: Fleet,
    /// Where local clients connect.
    pub(crate) socket: PathBuf,
    pub(crate) web: Web,
    active: Mutex<Option<Active>>,
    blobs: Mutex<Option<Arc<Blobs>>>,
    pub(crate) links: Mutex<BTreeMap<MachineId, Link>>,
    /// The network this machine was on when it last looked.
    pub(crate) active_net: Mutex<Option<NetId>>,
    /// The network changed, so everything on it must be opened again.
    pub(crate) reopen: Notify,
    pub(crate) addresses: Mutex<BTreeMap<MachineId, SocketAddr>>,
    /// Addresses being dialled or identified right now.
    pub(crate) trying: Mutex<HashSet<SocketAddr>>,
    pub(crate) transfers: Mutex<BTreeMap<u64, Transfer>>,
    /// Where other members reported each other to be.
    pub(crate) hints: Mutex<BTreeMap<MachineId, SocketAddr>>,
    /// Machines to which connections failed.
    pub(crate) holds: Mutex<BTreeMap<MachineId, Hold>>,
    pub(crate) door: Arc<Door>,
    /// Held while creating or joining, so that two attempts cannot mix.
    pub(crate) entering: tokio::sync::Mutex<()>,
    /// Whether the Human was told that this machine was removed.
    pub(crate) told_removed: AtomicBool,
    /// The newest wait of each agent. An older one gives up.
    pub(crate) waits: Mutex<HashMap<String, u64>>,
    /// Files being received, so that none is written twice at once.
    pub(crate) fetching: Mutex<HashSet<Hash>>,
    /// Messages being handed to an agent, so that none is given out twice.
    pub(crate) handing: Mutex<HashSet<EntryId>>,
    announced: Mutex<HashSet<EntryId>>,
    pub(crate) tasks: Mutex<JoinSet<()>>,
    /// Changes whenever the engine may have something new to send or show.
    pub(crate) changes: watch::Sender<u64>,
    pub(crate) activity: broadcast::Sender<Activity>,
    /// Asks the connector to look for machines now.
    pub(crate) look: Notify,
    /// Asks the daemon to start again, after leaving a session.
    pub(crate) restart: Notify,
    /// Asks for a cleanup before the next one is due.
    pub(crate) tidy: Notify,
    ids: AtomicU64,
}

impl Hub {
    pub(crate) fn open(
        profile: Profile,
        network: Network,
        socket: PathBuf,
        fleet: Fleet,
    ) -> Result<Arc<Self>, DaemonError> {
        let activity = broadcast::Sender::new(ACTIVITY_BACKLOG);
        profile.finish_erasing()?;
        let key = profile.machine_key()?;
        let enrolment = profile.enrolment()?;
        let hub = Arc::new(Self {
            web: Web::open(&profile, activity.clone())?,
            socket,
            profile,
            key,
            network,
            fleet,
            active: Mutex::default(),
            blobs: Mutex::default(),
            links: Mutex::default(),
            active_net: Mutex::default(),
            reopen: Notify::new(),
            addresses: Mutex::default(),
            trying: Mutex::default(),
            transfers: Mutex::default(),
            hints: Mutex::default(),
            holds: Mutex::default(),
            door: Arc::default(),
            entering: tokio::sync::Mutex::default(),
            told_removed: AtomicBool::new(false),
            waits: Mutex::default(),
            fetching: Mutex::default(),
            handing: Mutex::default(),
            announced: Mutex::default(),
            tasks: Mutex::default(),
            changes: watch::Sender::new(0),
            activity,
            look: Notify::new(),
            restart: Notify::new(),
            tidy: Notify::new(),
            ids: AtomicU64::new(1),
        });
        if let Some(enrolment) = enrolment {
            hub.activate(enrolment)?;
        }
        Ok(hub)
    }

    /// Opens a session's data and makes it the current one.
    pub(crate) fn activate(&self, enrolment: Enrolment) -> Result<(), DaemonError> {
        let store = Store::open(&self.profile.path(DATABASE), &enrolment.storage_key)?;
        let session = Session {
            id: enrolment.session,
            founder: enrolment.founder,
        };
        let engine = Engine::open(store, self.key.clone(), session)?;
        let blobs = Blobs::open(&self.profile.path(FILES), &enrolment.storage_key)?;
        blobs.set_limits(murmur_store::Limits {
            received: upkeep::stored_file_limits(&engine)?.space,
        });
        let known = engine.setting(ADDRESSES)?;
        let known: Option<Places> = known.and_then(|bytes| decode(&bytes).ok());
        lock(&self.addresses).extend(known.unwrap_or_default());
        *lock(&self.blobs) = Some(Arc::new(blobs));
        *lock(&self.active) = Some(Active { enrolment, engine });
        self.changed();
        Ok(())
    }

    /// Closes the session's files.
    pub(crate) fn deactivate(&self) {
        *lock(&self.active) = None;
        *lock(&self.blobs) = None;
    }

    pub(crate) fn has_session(&self) -> bool {
        lock(&self.active).is_some()
    }

    /// Runs `action` on the engine. It can wait for the disk, so the runtime is
    /// told to move other tasks away from this thread.
    pub(crate) fn with<T, E>(
        &self,
        action: impl FnOnce(&mut Active) -> Result<T, E>,
    ) -> Result<T, DaemonError>
    where
        DaemonError: From<E>,
    {
        tokio::task::block_in_place(|| {
            let mut active = lock(&self.active);
            Ok(action(active.as_mut().ok_or(DaemonError::NoSession)?)?)
        })
    }

    /// As `with`, and wakes everything that depends on the engine.
    pub(crate) fn update<T, E>(
        &self,
        action: impl FnOnce(&mut Engine) -> Result<T, E>,
    ) -> Result<T, DaemonError>
    where
        DaemonError: From<E>,
    {
        let result = self.update_if(
            |active| match is_removed(&active.engine) {
                true => Err(DaemonError::Removed),
                false => Ok(true),
            },
            action,
        )?;
        result.ok_or(DaemonError::NoSession)
    }

    /// As `update`, for something another machine said. Returns `None` without
    /// doing anything if that machine is not trusted any more.
    pub(crate) fn update_from<T, E>(
        &self,
        machine: MachineId,
        action: impl FnOnce(&mut Engine) -> Result<T, E>,
    ) -> Result<Option<T>, DaemonError>
    where
        DaemonError: From<E>,
    {
        self.update_if(
            |active| match is_removed(&active.engine) {
                true => Err(DaemonError::Removed),
                false => Ok(trusted(active, machine)),
            },
            action,
        )
    }

    /// Stores entries from another machine. Works even if this machine was
    /// removed, because an entry can also undo that.
    pub(crate) fn receive(
        &self,
        machine: MachineId,
        entries: Vec<Entry>,
    ) -> Result<usize, DaemonError> {
        let added = self.update_if(
            |active| Ok(trusted(active, machine)),
            |engine| engine.receive(entries, now()),
        )?;
        fleet::carry_out(self);
        Ok(added.unwrap_or(0))
    }

    fn update_if<T, E>(
        &self,
        allowed: impl FnOnce(&Active) -> Result<bool, DaemonError>,
        action: impl FnOnce(&mut Engine) -> Result<T, E>,
    ) -> Result<Option<T>, DaemonError>
    where
        DaemonError: From<E>,
    {
        let done = self.with::<_, DaemonError>(|active| {
            if !allowed(active)? {
                return Ok(None);
            }
            let result = action(&mut active.engine)?;
            let mut waiting = active.engine.approvals();
            waiting.extend(active.engine.questions());
            Ok(Some((result, waiting)))
        })?;
        let Some((result, approvals)) = done else {
            return Ok(None);
        };
        self.announce(approvals);
        self.changed();
        Ok(Some(result))
    }

    /// Records where a machine is. Each address belongs to only one.
    pub(crate) fn found(&self, machine: MachineId, address: SocketAddr) {
        let mut addresses = lock(&self.addresses);
        addresses.retain(|_, known| *known != address);
        addresses.insert(machine, address);
    }

    /// Whether another machine removed this one.
    pub(crate) fn is_removed(&self) -> bool {
        self.with(|active| Ok::<_, DaemonError>(is_removed(&active.engine)))
            .unwrap_or(false)
    }

    /// Stores where members were last reached, for the next start. Some cannot
    /// be found in any other way.
    pub(crate) fn remember_addresses(&self) -> Result<(), DaemonError> {
        let known = lock(&self.addresses).clone();
        self.with(|active| {
            let engine = &active.engine;
            let known: Places = known
                .into_iter()
                .filter(|(id, _)| engine.is_member(*id))
                .collect();
            let bytes = encode(&known).map_err(|_| PairError::Internal)?;
            if engine.setting(ADDRESSES)?.as_ref() != Some(&bytes) {
                engine.set_setting(ADDRESSES, &bytes)?;
            }
            Ok::<_, DaemonError>(())
        })
    }

    /// Tells screens about approval requests they have not been told about.
    fn announce(&self, approvals: Vec<Item>) {
        let mut announced = lock(&self.announced);
        announced.retain(|id| approvals.iter().any(|item| item.id == *id));
        for item in approvals {
            if announced.insert(item.id) {
                self.tell(Activity::ApprovalNeeded(item));
            }
        }
    }

    pub(crate) fn blobs(&self) -> Result<Arc<Blobs>, DaemonError> {
        lock(&self.blobs).clone().ok_or(DaemonError::NoSession)
    }

    pub(crate) fn changed(&self) {
        self.changes.send_modify(|count| *count += 1);
        self.tell(Activity::StatusChanged);
    }

    pub(crate) fn tell(&self, activity: Activity) {
        // Fails only when nobody is listening.
        let _ = self.activity.send(activity);
    }

    pub(crate) fn problem(&self, error: &DaemonError) {
        self.tell(Activity::Problem(Failure::from(error)));
    }

    /// Records a transfer's progress, and forgets it once it has ended.
    pub(crate) fn moved(&self, transfer: Transfer) {
        if transfer.failed || transfer.done >= transfer.total {
            lock(&self.transfers).remove(&transfer.id);
        } else {
            lock(&self.transfers).insert(transfer.id, transfer.clone());
        }
        self.tell(Activity::Moved(transfer));
    }

    pub(crate) fn next_id(&self) -> u64 {
        self.ids.fetch_add(1, Ordering::Relaxed)
    }

    pub(crate) fn machine_name(&self, machine: MachineId) -> Option<Label> {
        let machines = self.with(|active| Ok::<_, DaemonError>(active.engine.machines()));
        machines
            .ok()?
            .into_iter()
            .find_map(|(id, name)| (id == machine).then_some(name))
    }

    pub(crate) fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        let mut tasks = lock(&self.tasks);
        // Drop results of finished tasks so the set does not grow.
        while tasks.try_join_next().is_some() {}
        tasks.spawn(task);
    }

    pub(crate) fn trusts(&self, machine: MachineId) -> bool {
        let active = lock(&self.active);
        active
            .as_ref()
            .is_some_and(|active| trusted(active, machine))
    }
}

type Places = BTreeMap<MachineId, SocketAddr>;

/// Whether to listen to a machine. For use under the engine's lock.
pub(crate) fn trusted(active: &Active, machine: MachineId) -> bool {
    active.engine.is_member(machine)
        || (active.enrolment.introducer == Some(machine) && active.engine.machines().is_empty())
}

pub(crate) fn is_removed(engine: &Engine) -> bool {
    !engine.machines().is_empty() && !engine.is_member(engine.id())
}

pub(crate) type Net = Arc<Endpoint>;

/// A panic while holding a lock cannot leave our data half changed in a way
/// that matters more than keeping the daemon running.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}
