//! Looking at a key, and connecting. Whatever is wrong is said
//! before anything is kept.

use murmur_core::Label;
use murmur_plane::{Id, Role, Survey, Surveyed};
use murmur_proto::{
    AccountId, Change, Failure, MAX_PROJECTS, PlaneAccount, PlaneCheck, PlaneKey, PlanePerson,
    PlaneProject, PlaneState, Refused, Secret,
};

use super::{
    accounts, aside,
    desk::plane,
    kept::{Link, id_of},
    old::usual_name,
    person, port,
    problem::PlaneProblem,
    shelf,
};
use crate::{DaemonError, PlaneTiming, changes, clients::By, house::House, hub::Hub};

/// What a key opens. Nothing is kept. `human` is the Human's name in murmur.
pub(crate) async fn check(
    house: &House,
    address: String,
    key: Secret,
    workspace: Option<String>,
    human: Option<String>,
) -> Result<PlaneCheck, DaemonError> {
    let key = PlaneKey {
        address,
        workspace: workspace.clone().unwrap_or_default(),
        key,
        account: None,
        you: None,
    };
    let survey = survey(&house.timing.plane, &key, workspace.is_some(), Vec::new()).await?;
    Ok(told(&survey, human.as_deref(), &[], workspace.is_some()))
}

async fn survey(
    timing: &PlaneTiming,
    key: &PlaneKey,
    has_workspace: bool,
    first: Vec<Id>,
) -> Result<Survey, DaemonError> {
    let (key, timing) = (key.clone(), *timing);
    let looked = aside(move || {
        let workspace = has_workspace.then_some(key.workspace.trim());
        plane(&key, &timing)?.survey(workspace, &first)
    });
    Ok(looked.await??)
}

/// Whether the account seems to be the Human's own. A hint: names prove nothing.
fn is_own(survey: &Survey, human: Option<&str>) -> bool {
    let Some(human) = human.map(str::to_lowercase) else {
        return false;
    };
    let me = &survey.server.me;
    let name = me.name.to_lowercase();
    let mail = me.email.as_deref().unwrap_or_default().to_lowercase();
    let mail = mail.split('@').next().unwrap_or_default();
    name == human || mail == human || name.split_whitespace().next() == Some(human.as_str())
}

fn is_admin(survey: &Survey) -> bool {
    survey.role == Some(Role::Admin)
}

fn told(survey: &Survey, human: Option<&str>, used: &[Id], has_workspace: bool) -> PlaneCheck {
    let account = person(&survey.server.me);
    let (is_own_account, is_admin) = (is_own(survey, human), is_admin(survey));
    let mut findings = Vec::new();
    if is_own_account || is_admin {
        findings.push(Failure::from(&Refused::PlaneOwnAccount(
            account.name.clone(),
        )));
    }
    if has_workspace {
        findings.extend(problems(&survey.projects, used).iter().map(Failure::from));
    }
    let people = survey.people.iter().map(|one| person(&one.user));
    // The Human may be nobody but the account of the key.
    let may_be_you = is_own_account || is_admin;
    PlaneCheck {
        version: survey.server.version.clone().unwrap_or_default(),
        is_own_account,
        is_admin,
        projects: survey
            .projects
            .iter()
            .map(|one| project(one, used))
            .collect(),
        people: people
            .filter(|one| may_be_you || one.id != account.id)
            .collect(),
        account,
        findings,
    }
}

/// What is missing in the projects, and what is too much. `used` are those of the room.
fn problems(projects: &[Surveyed], used: &[Id]) -> Vec<PlaneProblem> {
    let name = |one: &Surveyed| one.project.name.clone();
    let mut found = Vec::new();
    let mut works = projects.iter().filter(|one| one.writes());
    if works.next().is_none() {
        found.push(PlaneProblem::NoProjects);
    }
    for one in projects.iter().filter(|one| used.contains(&one.project.id)) {
        if !one.project.is_member {
            found.push(PlaneProblem::Out(name(one)));
        } else if !one.writes() {
            found.push(PlaneProblem::Guest(name(one)));
        }
    }
    let others = projects
        .iter()
        .filter(|one| !used.contains(&one.project.id));
    let (inside, outside): (Vec<_>, Vec<_>) = others.partition(|one| one.project.is_member);
    // Before an agent has a project, those that it opens may be just the right ones.
    if !inside.is_empty() && (!used.is_empty() || inside.len() > MAX_PROJECTS) {
        found.push(PlaneProblem::Wide(inside.into_iter().map(name).collect()));
    }
    if !outside.is_empty() {
        found.push(PlaneProblem::Open(outside.into_iter().map(name).collect()));
    }
    found
}

fn project(one: &Surveyed, used: &[Id]) -> PlaneProject {
    let started = one.started.iter().map(|state| PlaneState {
        id: shelf::plane_id(state.id),
        name: state.name.clone(),
    });
    PlaneProject {
        id: shelf::plane_id(one.project.id),
        key: one.project.key.clone(),
        name: one.project.name.clone(),
        writes: one.writes(),
        connected: used.contains(&one.project.id),
        started: started.collect(),
        review: one.review().map(shelf::plane_id),
    }
}

/// Address and workspace in the one form in which they are kept and compared.
pub(crate) fn typed(address: &str, workspace: &str) -> Result<(String, String), DaemonError> {
    let address = murmur_plane::Address::parse(address)?.to_string();
    Ok((address, murmur_plane::workspace_name(workspace)?.into()))
}

/// What somebody typed to connect an account.
pub(crate) struct Wanted {
    pub(crate) address: String,
    pub(crate) workspace: String,
    pub(crate) key: Secret,
    /// `None` leaves it as it is.
    pub(crate) you: Option<PlanePerson>,
    pub(crate) own_account: bool,
    pub(crate) name: Option<Label>,
    pub(crate) account: Option<AccountId>,
    pub(crate) switch: bool,
}

/// Keeps an account with its key, or a new key for the same one. It is looked at again,
/// since whoever asks may have skipped that. The Human typed it for this address, which
/// is their yes to that, and is written down as such if this room uses it.
pub(crate) async fn connect(
    house: &House,
    hub: &Hub,
    by: &By,
    wanted: Wanted,
) -> Result<(), DaemonError> {
    let (address, workspace) = typed(&wanted.address, &wanted.workspace)?;
    let (human, known) = hub.with(|active| {
        let engine = &active.engine;
        // Tasks of a room are its owner's.
        if !engine.is_owners() {
            return Err(DaemonError::from(Refused::NotRoomOwner));
        }
        changes::check_typed(engine, by)?;
        let is_same = port::is_allowed(engine, &address, &workspace);
        let known = engine.you_in_plane().filter(|_| is_same).cloned();
        Ok((engine.human_name(None).map(|name| name.to_string()), known))
    })?;
    let mut key = PlaneKey {
        address: address.clone(),
        workspace: workspace.clone(),
        key: Secret(wanted.key.0.trim().into()),
        account: None,
        // That is in the log, where the Human can change it without the key.
        you: None,
    };
    let survey = survey(&house.timing.plane, &key, true, Vec::new()).await?;
    let account = person(&survey.server.me);
    let is_you = wanted
        .you
        .as_ref()
        .or(known.as_ref())
        .is_some_and(|you| you.id == account.id);
    if !wanted.own_account && (is_you || is_admin(&survey) || is_own(&survey, human.as_deref())) {
        return Err(Refused::PlaneOwnAccount(account.name).into());
    }
    key.account = Some(account.clone());
    let id = id_of(&key);
    if wanted.account.as_ref().is_some_and(|one| *one != id) {
        return Err(Refused::PlaneOtherAccount(account.name).into());
    }
    let usual = usual_name(&workspace)?;
    accounts::change(house, |kept, stamp| {
        let others = || kept.present().filter(|(one, _)| one.id != id);
        let is_free = |name: &Label| others().all(|(one, _)| one.name != *name);
        if let Some(name) = wanted.name.as_ref().filter(|name| !is_free(name)) {
            return Err(Refused::PlaneNameTaken(name.to_string()).into());
        }
        let held = kept.find(&id).filter(|one| one.key.is_some());
        let name = match (&wanted.name, held) {
            (Some(name), _) => name.clone(),
            (None, Some(held)) => held.name.clone(),
            (None, None) => accounts::free(&usual, is_free),
        };
        let rooms = kept.find(&id).map(|one| one.rooms.clone());
        kept.accounts.retain(|one| one.id != id);
        kept.accounts.push(PlaneAccount {
            id: id.clone(),
            name,
            named: stamp,
            changed: stamp,
            key: Some(key.clone()),
            holders: Vec::new(),
            rooms: rooms.unwrap_or_default(),
            typed: true,
        });
        kept.accounts.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(())
    })?;
    let kept = house.first().hub.fleet.accounts.now();
    hub.update(|engine| {
        // A room goes on with another one that it has, unless the Human says so.
        let is_free = match kept.kept.of(engine) {
            Link::Nothing => true,
            Link::Away => {
                port::is_allowed(engine, &address, &workspace)
                    && engine.plane_account().is_none_or(|one| *one == id)
            }
            Link::Here(one, _) => one.id == id,
        };
        if !is_free && !wanted.switch {
            return Ok(());
        }
        let account = Some(id.clone());
        let change = Change::Plane {
            address,
            workspace,
            account,
        };
        changes::make_typed(engine, by, change)?;
        match wanted.you {
            Some(person) => {
                let person = Some(person);
                changes::make_typed(engine, by, Change::You { person })
            }
            None => Ok(()),
        }
    })?;
    hub.changed();
    hub.plane.look_now();
    Ok(())
}

/// What a kept key opens. `None`: that of the room.
pub(crate) async fn projects(
    house: &House,
    hub: &Hub,
    account: Option<AccountId>,
) -> Result<Vec<PlaneProject>, DaemonError> {
    let now = hub.fleet.accounts.now();
    let (link, given) = hub.with(|active| {
        let engine = &active.engine;
        Ok::<_, DaemonError>((now.kept.of(engine), port::given(engine)))
    })?;
    let here = match link {
        Link::Here(one, key) => Some((one.id, key)),
        Link::Away if account.is_none() => return Err(Refused::PlaneNoKey.into()),
        Link::Nothing if account.is_none() => return Err(Refused::PlaneNotConnected.into()),
        Link::Away | Link::Nothing => None,
    };
    let (key, given) = match (here, account) {
        (Some((id, key)), wanted) if wanted.as_ref().is_none_or(|one| *one == id) => (key, given),
        (_, wanted) => {
            let wanted = wanted.ok_or(Refused::PlaneNotConnected)?;
            let found = now.kept.find(&wanted).and_then(|one| one.key.clone());
            (
                found.ok_or(Refused::PlaneAccountUnknown(wanted.0))?,
                Vec::new(),
            )
        }
    };
    let used: Vec<_> = given.iter().map(|one| one.id).collect();
    let survey = survey(&house.timing.plane, &key, true, used.clone()).await?;
    let all = survey.projects.iter();
    Ok(all.map(|one| project(one, &used)).collect())
}
