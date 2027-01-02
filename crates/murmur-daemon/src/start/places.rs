//! In which folders agents can start, and what else there is to know before.
//!
//! Every path is resolved before it is compared, so that no link leads around a
//! limit. Names of folders are shown only at and below the home folder.

use std::path::{Component, Path, PathBuf};

use murmur_engine::EngineError;
use murmur_proto::{
    Area, Failure, MAX_FOLDERS, StartFolder, StartFolders, StartList, StartPlace, Unready,
    start_terms,
};
use tokio::task::block_in_place;

use super::{
    claude::{Runner, own_folder},
    windows,
};
use crate::{
    DaemonError, RoleError, StartError, Starter,
    house::House,
    hub::{Active, Hub},
    human,
    profile::STARTS,
};

/// How many recent folders are worth a look.
const RECENT: usize = 20;
/// Folders that the Human can allow.
const MOST: usize = 50;

/// The one form of a path that is there.
fn real(path: &Path) -> Option<PathBuf> {
    let real = path.canonicalize().ok()?;
    // Windows puts a prefix before it that few programs understand.
    let text = real.to_str().and_then(|text| text.strip_prefix(r"\\?\"));
    let short = text.filter(|text| cfg!(windows) && !text.starts_with("UNC"));
    Some(short.map_or(real.clone(), PathBuf::from))
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `~` stands for the home folder of the machine where the agent starts.
fn typed(house: &House, folder: &str) -> Result<PathBuf, DaemonError> {
    let home = house.starter.as_ref().and_then(|one| one.home.clone());
    let path = match (folder.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(folder),
    };
    match path.is_absolute() {
        true => Ok(path),
        false => Err(RoleError::Folder.into()),
    }
}

pub(super) fn chosen(house: &House) -> Result<StartFolders, DaemonError> {
    Ok(house.profile()?.load(STARTS)?.unwrap_or_default())
}

/// Keeps which folders the Human allowed. Each must be there now.
pub(super) fn choose(house: &House, folders: &StartFolders) -> Result<(), DaemonError> {
    let list = folders.list.iter().take(MOST).map(|folder| {
        let folder = real(&typed(house, folder)?).filter(|folder| folder.is_dir());
        Ok(text(&folder.ok_or(RoleError::Folder)?))
    });
    let mut list = list.collect::<Result<Vec<_>, DaemonError>>()?;
    list.sort();
    list.dedup();
    let folders = StartFolders {
        list,
        any: folders.any,
    };
    house.profile()?.save(STARTS, &folders)
}

/// Whether a yes counts in any room of this machine.
pub(super) fn is_open(house: &House) -> bool {
    house.rooms().iter().any(|room| {
        let open = |active: &mut Active| human::is_open(&active.engine, Area::Starts);
        room.hub.with(open).unwrap_or(false)
    })
}

/// The folders end with the last yes, so that a later one does not bring them back.
pub(crate) fn forget(house: &House) -> Result<(), DaemonError> {
    if !is_open(house) {
        house.profile()?.save(STARTS, &StartFolders::default())?;
    }
    Ok(())
}

/// Where agents of this room may start.
struct Allowed {
    any: bool,
    /// With everything in them.
    trees: Vec<PathBuf>,
    exactly: Vec<PathBuf>,
}

impl Allowed {
    fn new(house: &House, hub: &Hub) -> Result<Self, DaemonError> {
        let StartFolders { list, any } = chosen(house)?;
        let agents = hub.with(|active| Ok::<_, DaemonError>(active.engine.agents()))?;
        let worked = agents.iter().map(|agent| PathBuf::from(&agent.folder));
        let exactly = worked.chain([own_folder(&house.folder)?]);
        Ok(Self {
            any,
            trees: list.iter().filter_map(|one| real(one.as_ref())).collect(),
            exactly: exactly.filter_map(|one| real(&one)).collect(),
        })
    }

    fn has(&self, real: &Path) -> bool {
        self.any
            || self.exactly.iter().any(|one| one == real)
            || self.trees.iter().any(|tree| real.starts_with(tree))
    }
}

/// The folder for a new agent, if it may start there. `None` is murmur's own.
pub(super) fn usable(
    house: &House,
    hub: &Hub,
    folder: Option<&str>,
    create: bool,
) -> Result<PathBuf, DaemonError> {
    let Some(folder) = folder else {
        return own_folder(&house.folder);
    };
    let folder = typed(house, folder)?;
    let allowed = Allowed::new(house, hub)?;
    let refused = || DaemonError::from(RoleError::Folder);
    if create && !folder.exists() {
        return make(&folder, &allowed);
    }
    let real = real(&folder).filter(|folder| folder.is_dir());
    real.filter(|real| allowed.has(real)).ok_or_else(refused)
}

/// Makes one folder in a folder that is there.
fn make(folder: &Path, allowed: &Allowed) -> Result<PathBuf, DaemonError> {
    let Some(Component::Normal(name)) = folder.components().next_back() else {
        return Err(RoleError::Folder.into());
    };
    let parent = folder.parent().and_then(real).filter(|one| one.is_dir());
    let Some(parent) = parent else {
        return Err(StartError::Create("the folder around it is not there".into()).into());
    };
    let new = parent.join(name);
    if !allowed.has(&new) {
        return Err(RoleError::Folder.into());
    }
    let failed = |error: std::io::Error| StartError::Create(error.to_string());
    std::fs::create_dir(&new).map_err(failed)?;
    Ok(new)
}

/// Whether Claude Code starts there without a question. It decides in the end.
pub(super) fn is_trusted(starter: &Starter, folder: &Path) -> bool {
    let trusted = block_in_place(|| (starter.trusted)());
    trusted.iter().any(|tree| folder.starts_with(tree))
}

fn describe(folder: &Path, trusted: &[PathBuf], allowed: &Allowed) -> StartFolder {
    StartFolder {
        path: text(folder),
        name: folder
            .file_name()
            .map_or_else(String::new, |name| text(name.as_ref())),
        trusted: trusted.iter().any(|tree| folder.starts_with(tree)),
        allowed: allowed.has(folder),
    }
}

/// The folders in one. Hidden ones are left out, and links that lead elsewhere.
pub(super) fn browse(
    house: &House,
    hub: &Hub,
    folder: Option<&str>,
) -> Result<StartList, DaemonError> {
    let starter = house.starter.as_ref().ok_or(RoleError::StartUnsupported)?;
    let home = starter.home.as_deref().and_then(real);
    let home = home.ok_or(StartError::Browse)?;
    let at = match folder {
        None => home.clone(),
        Some(folder) => real(&typed(house, folder)?).ok_or(StartError::Browse)?,
    };
    let below = at.strip_prefix(&home).map_err(|_| StartError::Browse)?;
    if !at.is_dir() || below.components().any(is_hidden) {
        return Err(StartError::Browse.into());
    }
    let allowed = Allowed::new(house, hub)?;
    let trusted = (starter.trusted)();
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&at)?.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        // One that cannot be read is as good as none.
        let Some(real) = real(&entry.path()).filter(|one| one.is_dir()) else {
            continue;
        };
        let below = real.strip_prefix(&home).ok();
        if below.is_some_and(|below| !below.components().any(is_hidden)) {
            found.push(StartFolder {
                name: name.to_string_lossy().into_owned(),
                ..describe(&real, &trusted, &allowed)
            });
        }
    }
    found.sort_by_key(|folder| folder.name.to_lowercase());
    let more = found.len() > MAX_FOLDERS;
    found.truncate(MAX_FOLDERS);
    Ok(StartList {
        parent: at.parent().filter(|_| at != home).map(text),
        path: text(&at),
        folders: found,
        more,
    })
}

fn is_hidden(part: Component<'_>) -> bool {
    part.as_os_str().to_string_lossy().starts_with('.')
}

/// All there is to know before a start, and what is missing. Without a proof, nothing
/// about folders.
pub(super) async fn look(
    house: &House,
    hub: &Hub,
    is_proven: bool,
) -> Result<StartPlace, DaemonError> {
    let starter = house.starter.as_ref().ok_or(RoleError::StartUnsupported)?;
    let missing = missing(house, starter).await.err();
    let name = hub
        .machine_name(hub.key.id())
        .ok_or(EngineError::Internal)?;
    let folders = match is_proven {
        true => chosen(house)?,
        false => StartFolders::default(),
    };
    let any = StartFolders {
        any: true,
        ..StartFolders::default()
    };
    let window = hub.fleet.starts.desk.terminal();
    let allowed = Allowed::new(house, hub)?;
    let recent = block_in_place(|| {
        if !is_proven {
            return Vec::new();
        }
        let trusted = (starter.trusted)();
        let recent = (starter.recent)().into_iter();
        let mut found: Vec<StartFolder> = Vec::new();
        for folder in recent
            .filter_map(|one| real(&one))
            .chain(allowed.exactly.clone())
        {
            let is_known = found.iter().any(|one| one.path == text(&folder));
            if !is_known && folder.is_dir() && found.len() < RECENT {
                found.push(describe(&folder, &trusted, &allowed));
            }
        }
        found
    });
    let (is_open, is_paused) = hub.with(|active| {
        let engine = &active.engine;
        let is_open = human::is_open(engine, Area::Starts)?;
        Ok::<_, DaemonError>((is_open, human::is_paused(engine, Area::Starts)?))
    })?;
    Ok(StartPlace {
        allowed: is_open || is_paused,
        is_paused,
        terms: start_terms(name.as_str(), &folders),
        terms_any: start_terms(name.as_str(), &any),
        folders,
        no_window: window.as_ref().err().map(Failure::from),
        terminal: window.ok(),
        background: starter.background,
        usual_window: Some(windows::shows(house, hub)),
        missing: missing.as_ref().map(Failure::from),
        home: starter
            .home
            .as_deref()
            .filter(|_| is_proven)
            .map(text)
            .unwrap_or_default(),
        recent,
    })
}

/// Why no lead could start here, if that is sure.
pub(super) async fn unready(house: &House) -> Option<Unready> {
    let starter = house.starter.as_ref()?;
    match missing(house, starter).await.err()? {
        DaemonError::Role(RoleError::ClaudeMissing) => Some(Unready::NoClaude),
        DaemonError::Role(RoleError::PluginMissing) => Some(Unready::NoPlugin),
        DaemonError::Role(RoleError::NotLoggedIn) => Some(Unready::NoLogin),
        _ => None,
    }
}

async fn missing(house: &House, starter: &Starter) -> Result<(), DaemonError> {
    let runner = Runner::prepare(starter, &house.folder, &house.socket).await?;
    if !block_in_place(|| (starter.has_plugin)()) {
        return Err(RoleError::PluginMissing.into());
    }
    match runner.is_logged_in().await {
        true => Ok(()),
        false => Err(RoleError::NotLoggedIn.into()),
    }
}
