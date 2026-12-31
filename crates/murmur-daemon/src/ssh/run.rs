//! Runs a command that an agent asked for, on the machine that it is for. No key and
//! no SSH server take part, so there is nothing that an agent could use twice.
//!
//! Three things have to come together here: the request in the log, the PIN that the
//! Human gave for it, and their yes in the log. The PIN arrives first, and only while
//! the request is still open.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use murmur_core::{MachineId, command_problem};
use murmur_proto::{
    Area, Change, EntryId, Failure, NamedChange, PeerSsh, ProofProblem, RUN_WAIT_MILLIS, Ran,
    Refused, SshProblem,
};
use tokio::{
    sync::watch,
    task::JoinSet,
    time::{timeout, timeout_at},
};

use super::{There, find, server, shell};
use crate::{
    DaemonError, changes,
    clients::By,
    hub::{Hub, lock},
    human::{self, Shown},
};

/// How long entries may take from one machine to another.
const ARRIVES: Duration = Duration::from_secs(12);
const KEPT: Duration = Duration::from_secs(60 * 60);
const MAX_RUNNING: usize = 4;
const MAX_KEPT: usize = 100;

struct Run {
    since: Instant,
    state: watch::Sender<Ran>,
}

/// Commands of this machine, and their results. They end with the daemon.
#[derive(Default)]
pub(super) struct Runs {
    all: Mutex<BTreeMap<EntryId, Run>>,
    tasks: Mutex<JoinSet<()>>,
}

struct Order {
    command: String,
    folder: PathBuf,
}

impl Runs {
    fn begin(&self, id: EntryId) -> Result<(), SshProblem> {
        let mut all = lock(&self.all);
        all.retain(|_, run| run.since.elapsed() < KEPT || is_open(&run.state.borrow()));
        let open = all.values().filter(|run| is_open(&run.state.borrow()));
        if open.count() >= MAX_RUNNING || all.len() >= MAX_KEPT {
            return Err(SshProblem::Busy);
        }
        // A yes that never came can be given again. Nothing else runs twice.
        let is_free = all
            .get(&id)
            .is_none_or(|run| matches!(*run.state.borrow(), Ran::Failed { .. }));
        if !is_free {
            return Err(SshProblem::Busy);
        }
        let since = Instant::now();
        let state = watch::Sender::new(Ran::Waiting);
        all.insert(id, Run { since, state });
        Ok(())
    }

    fn set(&self, id: EntryId, state: Ran) {
        if let Some(run) = lock(&self.all).get(&id) {
            run.state.send_replace(state);
        }
    }

    pub(super) fn close(&self) {
        lock(&self.tasks).abort_all();
        lock(&self.all).clear();
    }
}

fn is_open(state: &Ran) -> bool {
    matches!(state, Ran::Waiting | Ran::Running)
}

/// The Human says yes now, and showed it. Returns once this machine only waits for
/// their yes in the log. `seen` is what they said yes to.
pub(super) async fn prepare(
    hub: &Arc<Hub>,
    (id, seen): (EntryId, Change),
    shown: Shown<'_>,
) -> Result<(), DaemonError> {
    human::require(hub, Area::Ssh)?;
    human::decides(hub, Area::Ssh, &shown).await?;
    // Entries have no order that all machines agree on. So the one here can be another
    // one than where the Human sits, with the same ID and a good signature.
    if open(hub, id).await? != seen {
        return Err(SshProblem::OtherRequest.into());
    }
    let order = order(hub, seen).await?;
    hub.fleet.ssh.runs.begin(id)?;
    let task_hub = hub.clone();
    let task = async move {
        let runs = &task_hub.fleet.ssh.runs;
        let state = match allowed(&task_hub, id).await {
            None => failed(&SshProblem::Gone),
            Some(false) => Ran::Refused,
            Some(true) => {
                runs.set(id, Ran::Running);
                match shell::run(&order.command, &order.folder).await {
                    Ok(done) => Ran::Done(done),
                    Err(problem) => failed(&problem),
                }
            }
        };
        runs.set(id, state);
    };
    let mut tasks = lock(&hub.fleet.ssh.runs.tasks);
    while tasks.try_join_next().is_some() {}
    tasks.spawn(task);
    Ok(())
}

fn failed(problem: &SshProblem) -> Ran {
    Ran::Failed {
        failure: Failure::from(problem),
    }
}

/// The request, which must be here and without an answer. One that has an answer was
/// carried out or refused, so this is what keeps a yes from counting twice.
async fn open(hub: &Hub, id: EntryId) -> Result<Change, DaemonError> {
    let mut changes = hub.changes.subscribe();
    let arrives = async {
        loop {
            changes.borrow_and_update();
            let found =
                hub.with(|active| Ok::<_, DaemonError>(active.engine.change_and_answer(id)))?;
            if found.is_some() || changes.changed().await.is_err() {
                return Ok::<_, DaemonError>(found);
            }
        }
    };
    let found = timeout(ARRIVES, arrives)
        .await
        .map_err(|_| SshProblem::Gone)??;
    match found {
        // It also has to make sense here, by the rules of the engine.
        Some((_, None)) => Ok(hub.with(|active| {
            let change = active.engine.change_asked(id)?;
            active.engine.preview(&change)?;
            Ok::<_, DaemonError>(change)
        })?),
        _ => Err(SshProblem::Gone.into()),
    }
}

/// The Human's answer in the log. `None` if none arrives.
async fn allowed(hub: &Hub, id: EntryId) -> Option<bool> {
    let end = tokio::time::Instant::now() + ARRIVES;
    let mut changes = hub.changes.subscribe();
    loop {
        changes.borrow_and_update();
        let found = hub.with(|active| Ok::<_, DaemonError>(active.engine.change_and_answer(id)));
        if let Some((_, Some(allow))) = found.ok()? {
            // It may have been taken back in the meantime.
            return Some(allow && human::require(hub, Area::Ssh).is_ok());
        }
        timeout_at(end, changes.changed()).await.ok()?.ok()?;
    }
}

async fn order(hub: &Hub, change: Change) -> Result<Order, DaemonError> {
    let Change::Run {
        machine,
        command,
        folder,
        user,
    } = change
    else {
        return Err(SshProblem::Gone.into());
    };
    if machine != hub.key.id() {
        return Err(SshProblem::Gone.into());
    }
    if let Some(why) = command_problem(&command) {
        return Err(SshProblem::Command(why.into()).into());
    }
    if server::user().await.is_none_or(|here| here != user) {
        return Err(SshProblem::OtherUser.into());
    }
    let home = hub.fleet.ssh.place().map(|place| place.home);
    let folder = folder.map(PathBuf::from).or(home);
    let folder = folder.filter(|folder| folder.is_absolute() && folder.is_dir());
    let no_folder = || SshProblem::Command("its folder is not on that machine".into());
    let folder = folder.ok_or_else(no_folder)?;
    Ok(Order { command, folder })
}

/// For the machine where the agent asked, which is in the ID.
pub(super) async fn result(
    hub: &Hub,
    id: EntryId,
    wait_ms: u32,
    asker: MachineId,
) -> Result<Ran, DaemonError> {
    if id.author != asker {
        return Err(SshProblem::Gone.into());
    }
    let state = lock(&hub.fleet.ssh.runs.all)
        .get(&id)
        .map(|run| run.state.subscribe());
    let Some(mut state) = state else {
        return Ok(failed(&SshProblem::Gone));
    };
    let wait = Duration::from_millis(wait_ms.min(RUN_WAIT_MILLIS).into());
    let _ = timeout(wait, state.wait_for(|state| !is_open(state))).await;
    let state = state.borrow().clone();
    Ok(state)
}

/// Adds to a wish what only the other machine knows, before the Human is asked. Every
/// other change stays as it is.
pub(crate) async fn complete(hub: &Hub, change: NamedChange) -> Result<NamedChange, DaemonError> {
    let Change::Run {
        machine,
        command,
        folder,
        ..
    } = change
    else {
        return Ok(change);
    };
    let texts = [Some(&command), folder.as_ref()];
    if let Some(why) = texts
        .into_iter()
        .flatten()
        .find_map(|text| command_problem(text))
    {
        return Err(SshProblem::Command(why.into()).into());
    }
    let info = find(hub, &machine)?.look(hub).await?;
    let name = machine.to_string();
    if !info.allowed {
        return Err(SshProblem::NotAllowed(name).into());
    }
    if info.is_paused {
        return Err(ProofProblem::Paused(name).into());
    }
    Ok(Change::Run {
        machine,
        command,
        folder,
        user: info.user,
    })
}

/// Before the Human's yes is written down: the machine that is to run the command
/// checks the PIN and waits for that yes. Nothing happens for any other change.
pub(crate) async fn announce(
    hub: &Arc<Hub>,
    by: &By,
    id: EntryId,
    seen: &str,
) -> Result<(), DaemonError> {
    let found = hub.with(|active| {
        let engine = &active.engine;
        let Ok(change) = engine.change_asked(id) else {
            // `changes` says why.
            return Ok(None);
        };
        let Change::Run { machine, .. } = &change else {
            return Ok(None);
        };
        let outcome = engine.preview(&change)?;
        changes::check_yes(engine, by, &outcome)?;
        if outcome.seen != seen {
            return Err(Refused::ChangeOutdated.into());
        }
        Ok::<_, DaemonError>(Some((*machine, change.clone())))
    })?;
    let Some((machine, change)) = found else {
        return Ok(());
    };
    let name = hub.machine_name(machine).ok_or(DaemonError::NoRoom)?;
    let there = There { id: machine, name };
    if there.is_here(hub) {
        return prepare(hub, (id, change), Shown::Here(by)).await;
    }
    let ask = PeerSsh::Run { id, change };
    there.prove(hub, ask, by).await.map(|_| ())
}
