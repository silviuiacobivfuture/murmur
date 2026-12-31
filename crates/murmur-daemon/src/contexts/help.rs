//! Claude helps the Human to write a text. It runs where the folder of the agent is, if
//! it may look at that, else here, else on another machine of the Human. murmur keeps
//! nothing of it, and no agent hears of it.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_client::ClientError;
use murmur_core::{Label, MachineId};
use murmur_engine::EngineError;
use murmur_net::NetError;
use murmur_proto::{
    Area, ContextAsk, ContextOf, HelpAsk, HelpText, Knows, MAX_CONTEXT, MAX_HELP_TURNS,
    MAX_HELP_WISH, PeerAnswer, PeerAsked, PeerHelp, PeerWork, ProofProblem, Request,
};
use serde_json::{Value, json};
use tokio::sync::{Notify, Semaphore};

use super::writer;
use crate::{
    DaemonError, HelpError, RoleError,
    clients::By,
    house::House,
    hub::{Hub, lock},
    human,
    lines::Lines,
    start::FindClaude,
    status::status,
    work,
};

/// Each costs something, and a machine of the Human may ask for another one.
const AT_ONCE: usize = 3;
/// For all that is not writing, on the way to another machine and back.
const ON_THE_WAY: Duration = Duration::from_secs(15);
/// A text in the editor can be longer than one that is saved.
const MAX_TEXT: usize = 4 * MAX_CONTEXT;
const MAX_ID: usize = 64;

/// In `Fleet`, since other machines ask without a `House`.
pub(crate) struct State {
    /// `None` where murmur cannot start a Claude.
    claude: Option<FindClaude>,
    running: Mutex<HashMap<String, Arc<Notify>>>,
    places: Semaphore,
}

impl Default for State {
    fn default() -> Self {
        Self::new(None)
    }
}

impl State {
    pub(crate) fn new(claude: Option<FindClaude>) -> Self {
        Self {
            claude,
            running: Mutex::default(),
            places: Semaphore::new(AT_ONCE),
        }
    }

    pub(crate) fn stop(&self, id: &str) {
        if let Some(running) = lock(&self.running).get(id) {
            running.notify_one();
        }
    }

    /// Does something until it ends or somebody stops it.
    async fn until_stopped<T>(
        &self,
        id: &str,
        action: impl Future<Output = Result<T, DaemonError>>,
    ) -> Result<T, DaemonError> {
        let stop = Arc::new(Notify::new());
        {
            let mut running = lock(&self.running);
            if id.is_empty() || id.len() > MAX_ID || running.contains_key(id) {
                return Err(HelpError::Busy.into());
            }
            running.insert(id.to_owned(), stop.clone());
        }
        let _end = End(self, id);
        tokio::select! {
            done = action => done,
            () = stop.notified() => Err(HelpError::Stopped.into()),
        }
    }
}

/// Forgets one, also if nobody waits for it any more.
struct End<'a>(&'a State, &'a str);

impl Drop for End<'_> {
    fn drop(&mut self) {
        lock(&self.0.running).remove(self.1);
    }
}

/// Which help a request asks for, if it does.
pub(crate) fn id_of(request: &Request) -> Option<String> {
    match request {
        Request::Context(ContextAsk::Help(ask)) => Some(ask.id.clone()),
        _ => None,
    }
}

/// Carries out a request. If it is for help, that stops once the client is gone.
pub(crate) async fn attended<T>(
    hub: &Hub,
    lines: &mut Lines,
    help: Option<String>,
    done: impl Future<Output = T>,
) -> T {
    let Some(id) = help else {
        return done.await;
    };
    tokio::pin!(done);
    tokio::select! {
        done = &mut done => return done,
        // The client says nothing more until it has the answer.
        _ = lines.read::<Request>() => hub.fleet.helps.stop(&id),
    }
    done.await
}

fn check(ask: &mut HelpAsk) -> Result<(), DaemonError> {
    let wish = ask.wish.chars().count();
    if ask.wish.trim().is_empty() || wish > MAX_HELP_WISH {
        return Err(HelpError::Wish.into());
    }
    let surplus = ask.turns.len().saturating_sub(MAX_HELP_TURNS);
    ask.turns.drain(..surplus);
    let turns = ask.turns.iter().flat_map(|turn| [&turn.wish, &turn.text]);
    if turns
        .chain([&ask.text])
        .any(|text| text.chars().count() > MAX_TEXT)
    {
        return Err(HelpError::TooLong.into());
    }
    match (&ask.of, ask.folder) {
        (ContextOf::Global | ContextOf::Room, true) => Err(HelpError::NoFolder.into()),
        _ => Ok(()),
    }
}

pub(crate) async fn ask(
    house: &House,
    hub: &Hub,
    mut ask: HelpAsk,
    by: &By,
) -> Result<HelpText, DaemonError> {
    check(&mut ask)?;
    // Whom the text is for has to be known, also if somebody else decides about it.
    let is_own = hub
        .with(|active| active.engine.context(ask.of.clone()))?
        .may_write;
    let facts = match ask.facts {
        true => Some(facts(house, hub, &ask.of)?),
        false => None,
    };
    let id = ask.id.clone();
    let at = Mutex::new(None);
    let helps = &hub.fleet.helps;
    let help = PeerHelp { ask, facts };
    let done = helps
        .until_stopped(&id, find_help(hub, &help, (is_own, by), &at))
        .await;
    let asked = lock(&at).take();
    if let (Err(DaemonError::Help(HelpError::Stopped)), Some((machine, name))) = (&done, asked) {
        // If it is away, it ends by itself in time.
        let stop = PeerWork::StopHelp(id);
        let _ = work::ask_machine(hub, machine, &name, &stop, ON_THE_WAY).await;
    }
    done
}

/// `at`: the other machine that works on it now.
async fn find_help(
    hub: &Hub,
    help: &PeerHelp,
    (is_own, by): (bool, &By),
    at: &Mutex<Option<(MachineId, Label)>>,
) -> Result<HelpText, DaemonError> {
    let other = async |machine: MachineId, name: Label| {
        *lock(at) = Some((machine, name.clone()));
        let helped = there(hub, machine, name, help, by).await;
        *lock(at) = None;
        helped
    };
    if let (ContextOf::Agent(agent), true) = (&help.ask.of, help.ask.folder) {
        if !is_own {
            return Err(EngineError::UnknownAgent(agent.clone()).into());
        }
        let machine = hub.with(|active| active.engine.find_agent(agent))?;
        if machine != hub.key.id() {
            return other(machine, agent.machine.clone()).await;
        }
        return here(hub, help).await;
    }
    let mut error = match here(hub, help).await {
        Err(error) if is_missing(&error) => error,
        done => return done,
    };
    let linked: Vec<_> = lock(&hub.links).keys().copied().collect();
    let own = hub.with(|active| {
        let machines = active.engine.machines().into_iter();
        let own =
            machines.filter(|(id, _)| linked.contains(id) && active.engine.is_same_human(*id));
        Ok::<_, DaemonError>(own.collect::<Vec<_>>())
    })?;
    for (machine, name) in own {
        match other(machine, name).await {
            Err(other) if is_missing(&other) => {}
            // The next one may do it. If none does, the Human reads what to change.
            Err(other) if is_unallowed(&other) => error = other,
            done => return done,
        }
    }
    Err(error)
}

/// Whether another machine may do better.
fn is_missing(error: &DaemonError) -> bool {
    match error {
        DaemonError::Help(HelpError::NoClaude | HelpError::NotLoggedIn | HelpError::Away(_))
        | DaemonError::Work(_)
        | DaemonError::Refused(_) => true,
        // As another machine says it.
        DaemonError::Client(ClientError::Refused(failure)) => {
            matches!(
                failure.code.as_str(),
                "context.no_claude" | "context.not_logged_in"
            )
        }
        _ => false,
    }
}

/// The Human did not say yes for that machine, or it cannot check them now.
fn is_unallowed(error: &DaemonError) -> bool {
    match error {
        DaemonError::Proof(problem) => *problem != ProofProblem::WrongPin,
        DaemonError::Client(ClientError::Refused(failure)) => failure.code == "start.not_allowed",
        _ => false,
    }
}

/// It runs Claude there, so that machine wants what it wants for a start.
async fn there(
    hub: &Hub,
    machine: MachineId,
    name: Label,
    help: &PeerHelp,
    by: &By,
) -> Result<HelpText, DaemonError> {
    let pin = human::carried(hub, Area::Starts, by)?;
    let ask = PeerAsked::Help(help.clone());
    let asked = human::ask(hub, machine, &ask, Some((Knows::Pin, pin))).await;
    match asked.map_err(|error| error.or_away(HelpError::Away(name)))? {
        PeerAnswer::Help(text) => Ok(text),
        _ => Err(NetError::Incompatible.into()),
    }
}

/// Runs Claude here, for another machine of the Human.
pub(crate) async fn for_peer(hub: &Hub, help: &PeerHelp) -> Result<HelpText, DaemonError> {
    let mut help = help.clone();
    check(&mut help.ask)?;
    let id = help.ask.id.clone();
    let helps = &hub.fleet.helps;
    helps.until_stopped(&id, here(hub, &help)).await
}

async fn here(hub: &Hub, help: &PeerHelp) -> Result<HelpText, DaemonError> {
    let helps = &hub.fleet.helps;
    let find = helps.claude.as_ref().ok_or(HelpError::NoClaude)?;
    let folder = match help.ask.folder {
        true => Some(folder(hub, &help.ask.of)?),
        false => None,
    };
    let _place = helps.places.try_acquire().map_err(|_| HelpError::Busy)?;
    let written = writer::write(find, help, folder.as_deref()).await;
    let (text, note) = written.map_err(|error| match error {
        DaemonError::Role(RoleError::ClaudeMissing) => HelpError::NoClaude.into(),
        DaemonError::Role(RoleError::ClaudeFailed(why)) if writer::says_login(&why) => {
            HelpError::NotLoggedIn.into()
        }
        DaemonError::Role(RoleError::ClaudeFailed(why)) => HelpError::Failed(why).into(),
        error => error,
    })?;
    let machine = hub.machine_name(hub.key.id());
    Ok(HelpText {
        text,
        note,
        machine: machine.ok_or(DaemonError::NoRoom)?,
    })
}

/// Of an agent on this machine.
fn folder(hub: &Hub, of: &ContextOf) -> Result<PathBuf, DaemonError> {
    let ContextOf::Agent(agent) = of else {
        return Err(HelpError::NoFolder.into());
    };
    let found = hub.with(|active| {
        let engine = &active.engine;
        if engine.find_agent(agent)? != engine.id() {
            return Err(EngineError::UnknownAgent(agent.clone()));
        }
        let mut agents = engine.agents().into_iter();
        Ok(agents.find(|one| one.name == agent.agent))
    })?;
    let folder = found.map(|agent| PathBuf::from(agent.folder));
    let folder = folder.filter(|folder| folder.is_absolute() && folder.is_dir());
    Ok(folder.ok_or(HelpError::NoFolder)?)
}

/// What murmur knows of this room and may be of use. Only about agents of this Human,
/// and no paths.
fn facts(house: &House, hub: &Hub, of: &ContextOf) -> Result<Value, DaemonError> {
    let status = status(house, hub)?;
    let settings = &status.settings;
    let own = status.machines.iter().filter(|machine| !machine.is_foreign);
    let agents = own.flat_map(|machine| {
        machine.agents.iter().map(|agent| {
            let address = format!("{}@{}", agent.name, machine.name);
            let one = settings.agents.iter();
            let one = one.clone().find(|one| one.agent.to_string() == address);
            let key = one.and_then(|one| one.project.as_ref());
            let project = settings.projects.iter().find(|one| Some(&one.key) == key);
            json!({
                "address": address,
                "leads": status.lead.as_ref().is_some_and(|lead| lead.to_string() == address),
                "role": one.map(|one| one.roles.clone()),
                "project": project.map(|project| project.name.clone()),
                "works_on": agent.title,
            })
        })
    });
    let agents: Vec<_> = agents.collect();
    // So that it does not say the same again.
    let other = |other: ContextOf| {
        let info = (other != *of).then(|| hub.with(|active| active.engine.context(other)));
        info.and_then(Result::ok).map(|info| info.text().to_owned())
    };
    Ok(json!({
        "room": status.room,
        "purpose": settings.purpose.text,
        "done_means": settings.done.text,
        "agents": agents,
        "text_for_all_agents": other(ContextOf::Global),
        "text_of_the_room": other(ContextOf::Room),
    }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn one_can_be_stopped_and_another_can_begin() {
        let state = State::new(None);
        let long = async {
            tokio::time::sleep(Duration::from_secs(60)).await;
            Ok(())
        };
        let stop = async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            state.stop("other");
            state.stop("one");
        };
        let (done, ()) = tokio::join!(state.until_stopped("one", long), stop);
        assert_eq!(done, Err(HelpError::Stopped.into()));
        let again = state.until_stopped("one", async { Ok(1) }).await;
        assert_eq!(again, Ok(1));
        assert!(lock(&state.running).is_empty());
    }
}
