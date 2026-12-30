//! Looking at a key, connecting, and disconnecting. Whatever is wrong is said
//! before anything is kept.

use murmur_plane::{Id, Role, Survey, Surveyed};
use murmur_proto::{
    Change, Failure, MAX_PROJECTS, PlaneCheck, PlaneKey, PlanePerson, PlaneProject, PlaneState,
    Refused, Secret,
};

use super::{
    aside,
    desk::plane,
    keep::{self, What},
    person, port,
    problem::PlaneProblem,
    share, shelf,
};
use crate::{
    DaemonError, PlaneTiming, changes,
    clients::By,
    house::House,
    hub::{Hub, lock},
    main_role,
};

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

/// Keeps a key for the room, or a new one for the same Plane. It is looked at again,
/// since whoever asks may have skipped that. The Human typed it for this address, which
/// is their yes to that, and is written down as such. `you`: `None` leaves it as it is.
pub(crate) async fn connect(
    house: &House,
    hub: &Hub,
    by: &By,
    (address, workspace, key): (String, String, Secret),
    you: Option<PlanePerson>,
    own_account: bool,
) -> Result<(), DaemonError> {
    let (address, workspace) = typed(&address, &workspace)?;
    let (human, known) = hub.with(|active| {
        let engine = &active.engine;
        // Tasks of a room are its owner's.
        if !engine.is_owners() {
            return Err(DaemonError::from(Refused::NotRoomOwner));
        }
        let is_same = port::is_allowed(engine, &address, &workspace);
        let known = engine.you_in_plane().filter(|_| is_same).cloned();
        Ok((engine.human_name(None).map(|name| name.to_string()), known))
    })?;
    let mut kept = PlaneKey {
        address: address.clone(),
        workspace: workspace.clone(),
        key: Secret(key.0.trim().into()),
        account: None,
        // That is in the log, where the Human can change it without the key.
        you: None,
    };
    let survey = survey(&house.timing.plane, &kept, true, Vec::new()).await?;
    let account = person(&survey.server.me);
    let is_you = you
        .as_ref()
        .or(known.as_ref())
        .is_some_and(|you| you.id == account.id);
    if !own_account && (is_you || is_admin(&survey) || is_own(&survey, human.as_deref())) {
        return Err(Refused::PlaneOwnAccount(account.name).into());
    }
    kept.account = Some(account);
    // Before the key is kept: without this it is not used.
    hub.update(|engine| {
        changes::make_typed(engine, by, Change::Plane { address, workspace })?;
        match you {
            Some(_) => changes::make_typed(engine, by, Change::You { person: you }),
            None => Ok(()),
        }
    })?;
    // Whoever should not have a new key must not get it in the last moment.
    let keepers = main_role::keepers(house, hub);
    hub.with(|active| {
        let mut live = lock(&hub.plane.live);
        keep::forget(&active.engine, &live.keepers, &keepers)?;
        live.keepers = keepers;
        Ok::<_, DaemonError>(())
    })?;
    keep::choose(hub, What::Here(kept))?;
    hub.changed();
    hub.plane.look_now();
    Ok(())
}

/// Deletes the key on all of the Human's machines. Tasks stay in Plane.
pub(crate) async fn disconnect(hub: &Hub) -> Result<(), DaemonError> {
    if super::info(hub).is_none() && !has_key(hub)? {
        return Err(Refused::PlaneNotConnected.into());
    }
    keep::choose(hub, What::Off)?;
    hub.update(|engine| share::forget(engine, &mut lock(&hub.plane.live)))
}

fn has_key(hub: &Hub) -> Result<bool, DaemonError> {
    let (_, kept) = hub.with(|active| keep::read(&active.engine))?;
    Ok(!matches!(kept.what, What::Nothing | What::Off))
}

/// What the kept key opens. Only a machine that has the key can tell.
pub(crate) async fn projects(house: &House, hub: &Hub) -> Result<Vec<PlaneProject>, DaemonError> {
    let (key, given) = hub.with(|active| {
        let engine = &active.engine;
        let key = match keep::read(engine)?.1.what {
            What::Here(key) => key,
            What::Elsewhere => return Err(Refused::PlaneNoKey.into()),
            What::Nothing | What::Off => return Err(Refused::PlaneNotConnected.into()),
        };
        let usable = port::usable(engine, &key);
        let key = usable.ok_or(PlaneProblem::Other(key.address))?;
        Ok::<_, DaemonError>((key, port::given(engine)))
    })?;
    let used: Vec<_> = given.iter().map(|one| one.id).collect();
    let survey = survey(&house.timing.plane, &key, true, used.clone()).await?;
    let all = survey.projects.iter();
    Ok(all.map(|one| project(one, &used)).collect())
}
