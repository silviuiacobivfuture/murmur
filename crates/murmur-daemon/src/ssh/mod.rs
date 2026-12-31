//! Reaching another machine of this Human by SSH, and commands that agents ask for.
//!
//! `handle` takes requests of this machine's clients, `answer` those of other
//! machines. Whoever is to be opened checks everything itself: `human` decides whether
//! the Human is behind it, and nothing else here does.

mod access;
mod authorized;
mod pty;
mod run;
mod server;
mod shell;
mod terminal;

use std::{
    net::IpAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_core::{Diagnostic, Label, MachineId, command_problem};
use murmur_net::{NetError, Peer};
use murmur_proto::{
    Activity, Area, Change, EntryId, Knows, NamedChange, PeerAnswer, PeerAsked, PeerSsh,
    PeerSshReply, PeerWork, PeerWorkReply, ProofProblem, RUN_WAIT_MILLIS, Ran, Refused, Reply,
    SshAsk, SshInfo, SshProblem, TerminalAsk, TerminalReply, WorkAnswer, WorkRefusal,
};
use tokio::time::{Instant, timeout_at};

pub(crate) use self::access::{allow, forbid};
#[cfg(unix)]
pub use self::pty::enter;
use self::server::Place;
use crate::{
    DaemonError, Network, WorkError, changes,
    clients::By,
    house::House,
    hub::{Hub, lock},
    human::{self, Proven, Shown},
    work::remote::{self, Silence},
};

/// The command of murmur that starts the shell of a terminal, see `enter`. Nobody types
/// it.
pub const TERMINAL_HELPER: &str = "terminal-shell";

/// In `Fleet`, since other machines ask without a `House`.
#[derive(Default)]
pub(crate) struct State {
    place: Mutex<Option<Place>>,
    keys: Arc<access::Keys>,
    runs: run::Runs,
    terminals: terminal::Terminals,
}

impl State {
    /// Takes out what a crash may have left behind.
    pub(crate) fn open(&self, network: &Network, data: &Path) {
        let place = match network {
            Network::Tailnet { .. } => Place::real(),
            // Tests never touch the real one.
            Network::Fixed(_) | Network::FixedNet(..) => Some(Place {
                home: data.join("home"),
                settings: None,
                seen: Arc::default(),
            }),
        };
        lock(&self.place).clone_from(&place);
        self.clean();
    }

    /// Which program begins a terminal, and how long one waits for a page that is away.
    pub(crate) fn offer_terminals(&self, helper: Option<PathBuf>, away: Duration) {
        self.terminals.set(helper, away);
    }

    fn place(&self) -> Option<Place> {
        lock(&self.place).clone()
    }

    fn clean(&self) {
        if let Some(place) = self.place() {
            // If this fails, a line stays whose key is gone.
            let _ = tokio::task::block_in_place(|| self.keys.clean(&place.home));
        }
    }

    /// The daemon ends. Connections that are there already go on.
    pub(crate) fn close(&self) {
        self.runs.close();
        self.terminals.close();
        self.clean();
    }
}

/// Whom a request is about.
struct There {
    id: MachineId,
    name: Label,
}

fn find(hub: &Hub, name: &Label) -> Result<There, DaemonError> {
    let id = hub.with(|active| Ok::<_, DaemonError>(active.engine.own_machine(name)?))?;
    let name = name.clone();
    Ok(There { id, name })
}

impl There {
    fn is_here(&self, hub: &Hub) -> bool {
        self.id == hub.key.id()
    }

    async fn ask(&self, hub: &Hub, ask: PeerSsh) -> Result<PeerSshReply, DaemonError> {
        let away = || DaemonError::from(SshProblem::Away(self.name.to_string()));
        let answer = remote::exchange(hub, self.id, &PeerWork::Ssh(ask)).await;
        let answer = answer.map_err(|silence| match silence {
            Silence::Away => away(),
            Silence::Outdated => WorkError::Outdated(self.name.clone()).into(),
            Silence::Other(error) => error,
        })?;
        let reply = match answer {
            WorkAnswer::Given(json) => serde_json::from_str(&json),
            WorkAnswer::Refused(WorkRefusal::PinNeeded) => return Err(SshProblem::NoPin.into()),
            WorkAnswer::Refused(WorkRefusal::Busy) => return Err(SshProblem::Busy.into()),
            WorkAnswer::Refused(WorkRefusal::Unknown) => return Err(away()),
        };
        match reply {
            Ok(PeerWorkReply::Ssh(PeerSshReply::Failed(problem))) => Err(problem.into()),
            Ok(PeerWorkReply::Ssh(reply)) => Ok(reply),
            _ => Err(NetError::Incompatible.into()),
        }
    }

    fn address(&self, hub: &Hub) -> Option<IpAddr> {
        let links = lock(&hub.links);
        let link = links.get(&self.id)?;
        Some(link.peer.connection.remote_address().ip().to_canonical())
    }

    /// With the PIN that the client typed.
    async fn prove(&self, hub: &Hub, ask: PeerSsh, by: &By) -> Result<PeerSshReply, DaemonError> {
        let pin = human::carried(hub, Area::Ssh, by)?;
        let asked = human::ask(hub, self.id, &PeerAsked::Ssh(ask), Some((Knows::Pin, pin))).await;
        match asked.map_err(|error| error.or_away(SshProblem::Away(self.name.to_string())))? {
            PeerAnswer::Ssh(reply) => Ok(reply),
            _ => Err(NetError::Incompatible.into()),
        }
    }

    async fn look(&self, hub: &Hub) -> Result<SshInfo, DaemonError> {
        if self.is_here(hub) {
            return access::info(hub).await;
        }
        match self.ask(hub, PeerSsh::Look).await? {
            PeerSshReply::Info(info) => Ok(SshInfo {
                machine: self.name.clone(),
                address: self.address(hub),
                ..info
            }),
            _ => Err(NetError::Incompatible.into()),
        }
    }

    async fn done(&self, hub: &Hub, ask: PeerSsh) -> Result<Reply, DaemonError> {
        match self.ask(hub, ask).await? {
            PeerSshReply::Done => Ok(Reply::Done),
            _ => Err(NetError::Incompatible.into()),
        }
    }
}

/// Requests of clients. The table in `murmur_proto` says which ones need the PIN.
pub(crate) async fn handle(
    house: &House,
    hub: &Arc<Hub>,
    ask: SshAsk,
    by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        SshAsk::Look { machine } => {
            let info = find(hub, &machine)?.look(hub).await?;
            Ok(Reply::Ssh(info))
        }
        SshAsk::Connect { machine, key } => {
            let there = find(hub, &machine)?;
            if there.is_here(hub) {
                return Err(SshProblem::Here.into());
            }
            match there.prove(hub, PeerSsh::Connect { key }, by).await? {
                PeerSshReply::Access(mut access) => {
                    let address = there.address(hub);
                    let away = || SshProblem::Away(machine.to_string());
                    access.address = address.ok_or_else(away)?;
                    Ok(Reply::SshAccess(access))
                }
                _ => Err(NetError::Incompatible.into()),
            }
        }
        SshAsk::Close { machine, id } => {
            find(hub, &machine)?.done(hub, PeerSsh::Close { id }).await
        }
        SshAsk::Allow {
            machine,
            allowed,
            port,
            before,
            password,
        } => {
            let there = find(hub, &machine)?;
            let away = SshProblem::Away(there.name.to_string());
            match (allowed, there.is_here(hub)) {
                (true, true) => allow(house, hub, Shown::Here(by), None, port).await?,
                (false, true) => forbid(house)?,
                (true, false) => {
                    let typed = (human::carried(hub, Area::Ssh, by)?, before, password);
                    let done = human::allow_there(hub, there.id, Area::Ssh, typed, (port, None));
                    done.await.map_err(|error| error.or_away(away))?;
                }
                (false, false) => {
                    let done = human::forbid_there(hub, there.id, Area::Ssh).await;
                    done.map_err(|error| error.or_away(away))?;
                }
            }
            Ok(Reply::Done)
        }
        SshAsk::Result { id, wait_ms } => Ok(Reply::Ran(result(hub, id, wait_ms).await?)),
        SshAsk::Window { machine, on } => {
            let there = find(hub, &machine)?;
            let place = match on {
                Some(on) => find(hub, &on)?,
                None => find(hub, &own_name(hub)?)?,
            };
            if place.id == there.id {
                return Err(SshProblem::Here.into());
            }
            if place.is_here(hub) {
                open_window(hub, machine)?;
                return Ok(Reply::Done);
            }
            place.done(hub, PeerSsh::Window { machine }).await
        }
        SshAsk::Terminal { machine, act } => {
            if !by.is_page {
                return Err(SshProblem::NotThePage.into());
            }
            let there = find(hub, &machine)?;
            let reply = show_terminal(hub, &there, act, by).await?;
            Ok(Reply::Terminal(reply))
        }
    }
}

async fn show_terminal(
    hub: &Arc<Hub>,
    there: &There,
    act: TerminalAsk,
    by: &By,
) -> Result<TerminalReply, DaemonError> {
    if there.is_here(hub) {
        return terminal::carry_out(hub, hub.key.id(), act, Shown::Here(by)).await;
    }
    let needs_pin = act.needs_pin();
    let ask = PeerSsh::Terminal(act);
    let reply = match needs_pin {
        true => there.prove(hub, ask, by).await?,
        false => there.ask(hub, ask).await?,
    };
    match reply {
        PeerSshReply::Terminal(reply) => Ok(reply),
        _ => Err(NetError::Incompatible.into()),
    }
}

fn own_name(hub: &Hub) -> Result<Label, DaemonError> {
    hub.machine_name(hub.key.id()).ok_or(DaemonError::NoRoom)
}

/// The desktop part of this machine does it. The terminal asks for the PIN itself.
fn open_window(hub: &Hub, machine: Label) -> Result<(), DaemonError> {
    let sent = hub.activity.send(Activity::OpenSsh { machine });
    let nobody = "nobody is at a desktop there, or murmur's desktop part does not run";
    sent.map_err(|_| SshProblem::Failed(nobody.into()))?;
    Ok(())
}

/// Requests of another machine. `work::answer` made sure that it belongs to this
/// Human, and that the room has a PIN. What needs a proof does not come here.
pub(crate) async fn answer(hub: &Arc<Hub>, peer: &Peer, ask: PeerSsh) -> PeerSshReply {
    match carry_out(hub, peer, ask, Shown::Far(Proven::default())).await {
        Ok(reply) => reply,
        Err(DaemonError::Ssh(problem)) => PeerSshReply::Failed(problem),
        Err(error) => {
            PeerSshReply::Failed(SshProblem::Failed(format!("{error} ({})", error.code())))
        }
    }
}

pub(crate) async fn carry_out(
    hub: &Arc<Hub>,
    peer: &Peer,
    ask: PeerSsh,
    shown: Shown<'_>,
) -> Result<PeerSshReply, DaemonError> {
    let from = peer.connection.remote_address().ip().to_canonical();
    match ask {
        PeerSsh::Look => return access::info(hub).await.map(PeerSshReply::Info),
        PeerSsh::Connect { key } => {
            let access = access::connect(hub, &key, from, shown).await?;
            return Ok(PeerSshReply::Access(access));
        }
        PeerSsh::Close { id } => access::close(hub, &id)?,
        PeerSsh::Run { id, change } => run::prepare(hub, (id, change), shown).await?,
        PeerSsh::Result { id, wait_ms } => {
            let ran = run::result(hub, id, wait_ms, peer.id).await?;
            return Ok(PeerSshReply::Ran(ran));
        }
        PeerSsh::Window { machine } => {
            // So that nobody can choose what the terminal is told.
            find(hub, &machine)?;
            open_window(hub, machine)?;
        }
        PeerSsh::Terminal(act) => {
            let reply = terminal::carry_out(hub, peer.id, act, shown).await?;
            return Ok(PeerSshReply::Terminal(reply));
        }
    }
    Ok(PeerSshReply::Done)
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
        return run::prepare(hub, (id, change), Shown::Here(by)).await;
    }
    let ask = PeerSsh::Run { id, change };
    there.prove(hub, ask, by).await.map(|_| ())
}

/// What came of a command that an agent of this machine asked for.
async fn result(hub: &Hub, id: EntryId, wait_ms: u32) -> Result<Ran, DaemonError> {
    if id.author != hub.key.id() {
        return Err(SshProblem::Gone.into());
    }
    let wait_ms = wait_ms.min(RUN_WAIT_MILLIS);
    let end = Instant::now() + Duration::from_millis(wait_ms.into());
    let mut changes = hub.changes.subscribe();
    let machine = loop {
        changes.borrow_and_update();
        let found = hub.with(|active| Ok::<_, DaemonError>(active.engine.change_and_answer(id)))?;
        match found {
            Some((Change::Run { machine, .. }, Some(true))) => break machine,
            Some((Change::Run { .. }, Some(false))) => return Ok(Ran::Refused),
            Some((Change::Run { .. }, None)) => {}
            _ => return Err(SshProblem::Gone.into()),
        }
        if !matches!(timeout_at(end, changes.changed()).await, Ok(Ok(()))) {
            return Ok(Ran::Waiting);
        }
    };
    let left = end.saturating_duration_since(Instant::now()).as_millis();
    let wait_ms = u32::try_from(left).unwrap_or(wait_ms);
    let ran = if machine == hub.key.id() {
        run::result(hub, id, wait_ms, id.author).await?
    } else {
        let name = hub.machine_name(machine).ok_or(DaemonError::NoRoom)?;
        let there = There { id: machine, name };
        match there.ask(hub, PeerSsh::Result { id, wait_ms }).await? {
            PeerSshReply::Ran(ran) => ran,
            _ => return Err(NetError::Incompatible.into()),
        }
    };
    // The yes is on its way there.
    Ok(match ran {
        Ran::Waiting => Ran::Running,
        ran => ran,
    })
}
