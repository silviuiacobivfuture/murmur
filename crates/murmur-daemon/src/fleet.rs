//! What machines tell about themselves, and what they do for each other:
//! installing updates and starting agents again.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex, OnceLock, Weak},
    time::{Duration, Instant},
};

use murmur_client::ClientError;
use murmur_core::{Address, Label, MachineId};
use murmur_proto::{
    AgentStatus, Area, Codes, Facts, Failure, Knows, Order, PeerAsked, Reply, Request, RoleFacts,
    StartReply, Update,
};
use tokio::sync::watch;

use crate::{
    DaemonError, FindClaude, StartError,
    clients::By,
    contexts::help,
    control, drive,
    house::House,
    hub::{Hub, lock, now},
    human, limits,
    lines::Lines,
    log::{self, Journal},
    machine, moving, news, no_answer, own, page, plane,
    profile::Profile,
    router, sounds, ssh, start, tasks, versions, vitals, work,
};

/// Starts `murmur update` outside the daemon, which it will restart.
pub type Updater = Arc<dyn Fn() -> std::io::Result<()> + Send + Sync>;

/// An agent is not restarted long after the Human wanted it, for example when a
/// laptop wakes up the next morning.
const RESTART_WITHIN_MILLIS: u64 = 10 * 60 * 1000;
/// An update that says nothing for this long has failed.
const UPDATE_LIMIT: Duration = Duration::from_secs(15 * 60);
/// More than a machine with every agent and subagent needs.
const MAX_FACTS: usize = 256 * 1024;

/// What is wanted of a `murmur claude`.
#[derive(Debug, Clone, Copy, Default)]
struct Asked {
    /// How often its Claude had to start again.
    restarts: u64,
    end: bool,
}

#[derive(Default)]
pub(crate) struct Fleet {
    /// For what other machines ask, which arrives without it.
    house: OnceLock<Weak<House>>,
    updater: Option<Updater>,
    /// From other machines.
    pub(crate) facts: Mutex<BTreeMap<MachineId, Facts>>,
    /// When each last said something about itself.
    heard: Mutex<HashMap<MachineId, Instant>>,
    /// When each was last connected, by the clock of this machine.
    left: Mutex<HashMap<MachineId, u64>>,
    /// Which murmur runs here.
    version: String,
    pub(crate) journal: Journal,
    pub(crate) news: news::State,
    update: Mutex<Option<(Update, Instant)>>,
    /// `murmur claude` processes by the ID they gave their Claude. Each waits
    /// for this to change.
    launchers: Mutex<HashMap<String, watch::Sender<Asked>>>,
    /// The launcher of each Claude session.
    pub(crate) launched: Mutex<HashMap<String, String>>,
    /// Changes with every room of this machine, so that those who look at
    /// one of them learn what waits in the others.
    pub(crate) changes: watch::Sender<u64>,
    /// What this machine says about the page and the lead, kept by `page` and `start`.
    pub(crate) roles: Mutex<RoleFacts>,
    /// `None` until somebody looked, see `guide.rs`.
    pub(crate) tools: Mutex<Option<murmur_proto::Tools>>,
    pub(crate) starts: start::State,
    pub(crate) work: work::State,
    pub(crate) helps: help::State,
    pub(crate) gauges: machine::State,
    pub(crate) ssh: ssh::State,
    pub(crate) human: human::State,
    pub(crate) control: control::State,
    pub(crate) own: own::State,
    pub(crate) router: router::State,
    pub(crate) vitals: vitals::State,
    pub(crate) moving: moving::State,
    pub(crate) no_answers: no_answer::State,
    pub(crate) accounts: plane::Accounts,
    pub(crate) drive: drive::State,
    /// How many agents work in each room of this machine.
    pub(crate) at_work: limits::AtWork,
}

impl Fleet {
    pub(crate) fn new(
        updater: Option<Updater>,
        version: String,
        claude: Option<FindClaude>,
        journal: Journal,
    ) -> Self {
        Self {
            journal,
            helps: help::State::new(claude),
            updater,
            version,
            ..Self::default()
        }
    }

    pub(crate) fn belongs_to(&self, house: &Arc<House>) {
        let _ = self.house.set(Arc::downgrade(house));
    }

    /// What this machine kept, and not one of its rooms.
    pub(crate) fn load(&self, profile: &Profile) {
        self.news.load(profile);
        self.control.load(profile);
        self.starts.load(profile);
    }

    /// `None` while everything closes.
    pub(crate) fn house(&self) -> Option<Arc<House>> {
        self.house.get()?.upgrade()
    }

    /// Notes what a machine says on its connection, which began at `since`.
    pub(crate) fn heard(&self, machine: MachineId, facts: &str, since: Instant) {
        let readable = Some(facts).filter(|facts| facts.len() <= MAX_FACTS);
        match readable.and_then(|facts| serde_json::from_str::<Facts>(facts).ok()) {
            Some(mut facts) => {
                facts.use_codes(Codes::New);
                lock(&self.facts).insert(machine, facts);
            }
            // Something unreadable is ignored. The machine still works.
            None if self.heard_since(machine, since) => return,
            // But nobody should wait for more, nor believe what is from before.
            None => _ = lock(&self.facts).remove(&machine),
        }
        lock(&self.heard).insert(machine, Instant::now());
    }

    pub(crate) fn version(&self) -> &str {
        &self.version
    }

    pub(crate) fn left(&self, machine: MachineId) {
        lock(&self.left).insert(machine, now());
    }

    /// 0 for one that was not here since the daemon started.
    pub(crate) fn left_at(&self, machine: MachineId) -> u64 {
        lock(&self.left).get(&machine).copied().unwrap_or(0)
    }

    /// Whether what is known about a machine is not from before `since`.
    pub(crate) fn heard_since(&self, machine: MachineId, since: Instant) -> bool {
        lock(&self.heard)
            .get(&machine)
            .is_some_and(|at| *at >= since)
    }

    pub(crate) fn of(&self, machine: MachineId) -> Option<Facts> {
        lock(&self.facts).get(&machine).cloned()
    }

    /// What this machine tells the others.
    pub(crate) fn own(&self, engine: &murmur_engine::Engine) -> Facts {
        let asleep = start::ended_here(engine);
        let is_waiting = |session: &str| {
            let launched = lock(&self.launched);
            launched
                .get(session)
                .is_some_and(|launcher| lock(&self.launchers).contains_key(launcher))
                || asleep.iter().any(|one| one == session)
        };
        let mut roles = lock(&self.roles).clone();
        self.starts.describe(engine, &mut roles);
        let own = own::facts(&self.own, engine);
        Facts {
            people: true,
            moved: self.moving.facts(engine, is_waiting),
            version: self.version.clone(),
            update: self.update(),
            subagents: engine.subagents(),
            ended_subagents: engine.ended_subagents(now()),
            restartable: engine.agents_where(is_waiting),
            policy: Some(engine.machine_policy()),
            roles: Some(roles),
            read: engine.read_answers(),
            turns: tasks::turns::own(engine),
            chosen: tasks::chosen::load(engine),
            release: self.news.found(),
            tools: *lock(&self.tools),
            warnings: self.gauges.warnings(),
            starts: Some(self.starts.starts(engine)),
            sounds: sounds::facts(engine, own.as_ref().map(|own| own.group)),
            log_closed: log::closed(engine, own.as_ref().map(|own| own.group)),
            start_windows: start::windows::facts(engine, own.as_ref().map(|own| own.group)),
            page: page::facts(engine, own.as_ref().map(|own| own.group)),
            own,
            tunes: drive::tuned(&self.drive, engine),
            limits: limits::facts(engine),
            used: Some(limits::used_facts(engine)),
            start_tune: drive::start_tune(engine).ok().filter(|(at, _)| *at > 0),
        }
    }

    fn update(&self) -> Option<Update> {
        let update = lock(&self.update);
        match update.as_ref()? {
            (Update::Running, since) if since.elapsed() > UPDATE_LIMIT => {
                Some(Update::Failed(Failure::from(&DaemonError::UpdateSilent)))
            }
            (update, _) => Some(update.clone()),
        }
    }

    fn set_update(&self, update: Update) {
        *lock(&self.update) = Some((update, Instant::now()));
    }
}

/// Installs the newest release on some machines, or on all.
pub(crate) fn update(hub: &Hub, mut machines: Vec<Label>) -> Result<(), DaemonError> {
    if machines.is_empty() {
        machines = hub.with(|active| {
            // Others decide about their own.
            let mut all = active.engine.machines();
            all.retain(|(id, _)| active.engine.is_same_human(*id));
            Ok::<_, DaemonError>(all.into_iter().map(|(_, name)| name).collect())
        })?;
    }
    let here = hub.update(|engine| engine.order(&machines, &Order::Update, now()))?;
    if here {
        update_this(hub);
    }
    Ok(())
}

fn update_this(hub: &Hub) {
    if matches!(hub.fleet.update(), Some(Update::Running)) {
        return;
    }
    let started = match &hub.fleet.updater {
        Some(updater) => updater().map_err(|error| DaemonError::UpdateStart(error.to_string())),
        None => Err(DaemonError::UpdateStart("it is not installed here".into())),
    };
    hub.fleet.set_update(match started {
        Ok(()) => log::events::update_began(hub),
        Err(error) => {
            hub.problem(&error);
            Update::Failed(Failure::from(&error))
        }
    });
    hub.changed();
}

pub(crate) fn update_ended(hub: &Hub, failure: Option<Failure>) {
    let update = failure.map_or(Update::Current, Update::Failed);
    log::events::update(hub, &update);
    hub.fleet.set_update(update);
    hub.changed();
}

pub(crate) async fn restart(hub: &Hub, agent: &Address, by: &By) -> Result<(), DaemonError> {
    let (machine, known, has_ended) = hub.with(|active| {
        let engine = &active.engine;
        let id = engine.find_agent(agent)?;
        versions::require_same_in(engine, id)?;
        let facts = if id == engine.id() {
            Some(hub.fleet.own(engine))
        } else {
            hub.fleet.of(id)
        };
        let agents = engine.agents_on(id).into_iter();
        let mut ended = agents.filter(|one| one.status == AgentStatus::Offline);
        Ok::<_, DaemonError>((id, facts, ended.any(|one| one.name == agent.agent)))
    })?;
    let can = known.is_some_and(|facts| facts.restartable.contains(&agent.agent));
    if !can {
        return Err(DaemonError::NotRestartable(agent.clone()));
    }
    // That starts a Claude there, so the machine wants to know who asks.
    if has_ended && machine != hub.key.id() {
        let pin = human::carried(hub, Area::Starts, by)?;
        let asked = PeerAsked::Wake {
            agent: agent.agent.clone(),
        };
        let asked = human::ask(hub, machine, &asked, Some((Knows::Pin, pin))).await;
        let away = StartError::Away(agent.machine.clone());
        return asked.map(|_| ()).map_err(|error| error.or_away(away));
    }
    let machines = [agent.machine.clone()];
    if hub.update(|engine| engine.order(&machines, &Order::Restart(agent.agent.clone()), now()))?
        && let Some(ended) = restart_here(hub, &agent.agent)
    {
        human::require(hub, Area::Starts)?;
        start::wake(hub, ended);
    }
    Ok(())
}

/// Tells the program around a Claude to start it again. Returns its session if there
/// is no such program.
pub(crate) fn restart_here(hub: &Hub, agent: &Label) -> Option<String> {
    let session = hub.with(|active| Ok::<_, DaemonError>(active.engine.session_named(agent)));
    let session = session.ok().flatten()?;
    let launcher = lock(&hub.fleet.launched).get(&session).cloned();
    if let Some(launcher) = launcher
        && let Some(waiting) = lock(&hub.fleet.launchers).get(&launcher)
    {
        waiting.send_modify(|asked| asked.restarts += 1);
        return None;
    }
    Some(session)
}

/// Ends a Claude and the `murmur claude` around it. `false` if there is none.
pub(crate) fn end_launched(hub: &Hub, session: &str) -> bool {
    let launcher = lock(&hub.fleet.launched).get(session).cloned();
    let launchers = lock(&hub.fleet.launchers);
    let waiting = launcher.and_then(|launcher| launchers.get(&launcher));
    waiting.is_some_and(|waiting| {
        waiting.send_modify(|asked| asked.end = true);
        true
    })
}

/// Does what other machines asked for since the last time.
pub(crate) fn carry_out(hub: &Hub) {
    let orders = hub.with(|active| Ok::<_, DaemonError>(active.engine.take_orders(now())));
    for (order, age) in orders.unwrap_or_default() {
        match order {
            Order::Update => update_this(hub),
            // Only one that runs. The log does not prove that the Human wants a new one.
            Order::Restart(agent) if age < RESTART_WITHIN_MILLIS => _ = restart_here(hub, &agent),
            // As until 0.6. Now it comes as `PeerAsked::Lead`, with a proof.
            Order::Restart(_) | Order::Start { .. } => {}
        }
    }
}

pub(crate) fn launched(hub: &Hub, session: String, launcher: String) {
    let mut launched = lock(&hub.fleet.launched);
    let launchers = lock(&hub.fleet.launchers);
    launched.retain(|_, launcher| launchers.contains_key(launcher));
    drop(launchers);
    launched.insert(session, launcher);
    drop(launched);
    hub.changed();
}

fn wanted_of(hub: &Hub, launcher: &str, is_end: bool) -> Reply {
    if is_end {
        return Reply::Start(StartReply::End);
    }
    let launched = lock(&hub.fleet.launched);
    let session = launched.iter().find(|(_, by)| *by == launcher);
    let claude_session = session.map(|(session, _)| session.clone());
    drop(launched);
    let of = |session: &String| {
        let tune = hub.with(|active| Ok::<_, DaemonError>(drive::flags(&active.engine, session)));
        tune.unwrap_or_default()
    };
    Reply::Restart {
        tune: claude_session.as_ref().map(of).unwrap_or_default(),
        claude_session,
    }
}

/// Answers a `murmur claude` once its Claude has to start again.
pub(crate) async fn wait(
    hub: &Hub,
    lines: &mut Lines,
    launcher: String,
) -> Result<(), ClientError> {
    let mut asked = {
        let mut launchers = lock(&hub.fleet.launchers);
        let waiting = launchers.entry(launcher.clone()).or_default();
        waiting.subscribe()
    };
    hub.changed();
    let result = tokio::select! {
        _ = asked.changed() => {
            let is_end = asked.borrow().end;
            lines.write(&wanted_of(hub, &launcher, is_end)).await
        }
        // The process ended, or has nothing to wait for.
        _ = lines.read::<Request>() => Err(ClientError::Disconnected),
    };
    lock(&hub.fleet.launchers).remove(&launcher);
    hub.changed();
    result
}

#[cfg(test)]
mod tests;
