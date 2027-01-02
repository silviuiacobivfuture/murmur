//! The files of Claude Code: where they are, and how murmur reads and changes them. One
//! that cannot be read is never written.

use std::{
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use murmur_proto::{ClaudeRefused, ClaudeScope, MemoryFile};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{DaemonError, house::House, start};

/// Claude Code keeps what it knows of every folder in one file.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// Where they are for one agent.
#[derive(Debug, Clone)]
pub(crate) struct Places {
    /// Of the agent.
    pub(super) folder: PathBuf,
    /// That one and those above it, up to the root of its project.
    above: Vec<PathBuf>,
    /// The main folder of a worktree, by which Claude Code can know a project too.
    main: Option<PathBuf>,
    config: PathBuf,
    /// With the servers for all folders and for each of them.
    pub(super) list: PathBuf,
}

/// Of a `.git` that is a file: the folder that this worktree belongs to.
fn main_folder(git: &Path) -> Option<PathBuf> {
    let text = fs::metadata(git).ok().filter(fs::Metadata::is_file);
    let text = text.and_then(|_| fs::read_to_string(git).ok())?;
    let inner = PathBuf::from(text.trim().strip_prefix("gitdir:")?.trim());
    let git = inner.ancestors().find(|one| one.ends_with(".git"))?;
    git.parent().map(Path::to_owned)
}

impl Places {
    pub(super) fn of(house: &House, folder: &str) -> Result<Self, DaemonError> {
        let home = house.starter.as_ref().and_then(|one| one.home.clone());
        let home = home.ok_or(crate::RoleError::StartUnsupported)?;
        // That variable is of the person whose home this is.
        let is_own = env::home_dir().is_some_and(|own| own == home);
        let set = env::var_os("CLAUDE_CONFIG_DIR").filter(|_| is_own);
        Ok(match set.map(PathBuf::from) {
            Some(config) => Self::new(folder, config.clone(), config.join(".claude.json")),
            None => Self::new(folder, home.join(".claude"), home.join(".claude.json")),
        })
    }

    pub(super) fn new(folder: &str, config: PathBuf, list: PathBuf) -> Self {
        let folder = PathBuf::from(folder);
        let all: Vec<_> = folder.ancestors().map(Path::to_owned).collect();
        let root = all.iter().position(|one| one.join(".git").exists());
        let main = root.and_then(|at| main_folder(&all[at].join(".git")));
        Self {
            above: all.into_iter().take(root.map_or(1, |at| at + 1)).collect(),
            folder,
            main,
            config,
            list,
        }
    }

    pub(super) fn config(&self, name: &str) -> PathBuf {
        self.config.join(name)
    }

    /// The names under which Claude Code can have noted something for this folder.
    pub(super) fn keys(&self) -> Vec<String> {
        let all = self.above.iter().chain(&self.main);
        let key = |folder: &PathBuf| {
            let key = folder.to_string_lossy().into_owned();
            match cfg!(windows) {
                true => key.replace('\\', "/"),
                false => key,
            }
        };
        all.map(key).collect()
    }

    /// The files with the servers of a project, the nearest one first.
    pub(super) fn of_project(&self) -> Vec<PathBuf> {
        let all = self.above.iter();
        all.map(|folder| folder.join(".mcp.json")).collect()
    }

    pub(super) fn settings(&self, scope: ClaudeScope) -> Option<PathBuf> {
        Some(match scope {
            ClaudeScope::Folder => self.folder.join(".claude").join("settings.local.json"),
            ClaudeScope::Project => self.folder.join(".claude").join("settings.json"),
            ClaudeScope::All => self.config("settings.json"),
            ClaudeScope::Other => return None,
        })
    }

    pub(super) fn memory(&self, file: MemoryFile) -> PathBuf {
        match file {
            MemoryFile::All => self.config("CLAUDE.md"),
            MemoryFile::Project => self.folder.join("CLAUDE.md"),
            MemoryFile::Inside => self.folder.join(".claude").join("CLAUDE.md"),
            MemoryFile::Local => self.folder.join("CLAUDE.local.md"),
        }
    }
}

pub(super) fn shown(file: &Path) -> String {
    file.to_string_lossy().into_owned()
}

/// `None` if there is none.
pub(super) fn read(file: &Path, most: u64) -> Result<Option<Vec<u8>>, ClaudeRefused> {
    let unreadable = || ClaudeRefused::Unreadable(shown(file));
    let about = match fs::metadata(file) {
        Ok(about) => about,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(unreadable()),
    };
    // A pipe would never end.
    if !about.is_file() {
        return Err(unreadable());
    }
    if about.len() > most {
        return Err(ClaudeRefused::TooLarge(shown(file)));
    }
    fs::read(file).map(Some).map_err(|_| unreadable())
}

pub(super) fn read_json<T: DeserializeOwned>(file: &Path) -> Result<Option<T>, ClaudeRefused> {
    let Some(text) = read(file, MAX_FILE)? else {
        return Ok(None);
    };
    if text.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    let parsed = serde_json::from_slice(&text);
    parsed
        .map(Some)
        .map_err(|_| ClaudeRefused::Unreadable(shown(file)))
}

/// `null` if there is none. One that cannot be read is noted.
pub(super) fn look(file: &Path, unread: &mut Vec<String>) -> Value {
    match read_json(file) {
        Ok(found) => found.unwrap_or_default(),
        Err(_) => {
            unread.push(shown(file));
            Value::Null
        }
    }
}

/// In one step, so that a Claude never reads half of it. A link stays one.
pub(super) fn write(file: &Path, text: &[u8]) -> Result<(), ClaudeRefused> {
    let failed =
        |error: std::io::Error| ClaudeRefused::Unwritable(shown(file), error.to_string());
    let real = fs::canonicalize(file).unwrap_or_else(|_| file.to_owned());
    if let Some(folder) = real.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    let letters = start::letters::<4>();
    let letters = letters.map_err(|_| failed(ErrorKind::Other.into()))?;
    let draft = real.with_extension(format!("{letters}.murmur"));
    let written = fs::write(&draft, text)
        .and_then(|()| match fs::metadata(&real) {
            Ok(about) => fs::set_permissions(&draft, about.permissions()),
            Err(_) => Ok(()),
        })
        .and_then(|()| fs::rename(&draft, &real));
    written.map_err(|error| {
        let _ = fs::remove_file(&draft);
        failed(error)
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_folder_belongs_to_its_project() {
        let home = tempfile::tempdir().unwrap();
        let (shop, tree) = (home.path().join("shop"), home.path().join("tree"));
        fs::create_dir_all(shop.join(".git/worktrees/tree")).unwrap();
        fs::create_dir_all(shop.join("api")).unwrap();
        fs::create_dir_all(&tree).unwrap();
        let inner = shop.join(".git/worktrees/tree");
        fs::write(tree.join(".git"), format!("gitdir: {}\n", inner.display())).unwrap();
        let of = |folder: &Path| {
            let config = home.path().join(".claude");
            Places::new(folder.to_str().unwrap(), config.clone(), config)
        };
        let inside = of(&shop.join("api"));
        assert_eq!(inside.above, [shop.join("api"), shop.clone()]);
        assert_eq!(of(&tree).main, Some(shop));
        // Without a project, nothing above it counts.
        assert_eq!(of(home.path()).above, [home.path()]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_and_the_rights_of_a_file_stay() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let home = tempfile::tempdir().unwrap();
        let (real, link) = (home.path().join("real"), home.path().join("link"));
        fs::write(&real, "a").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&real, &link).unwrap();
        write(&link, b"b").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "b");
        let mode = fs::metadata(&real).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 2);
    }

    #[test]
    fn what_is_no_file_or_too_large_is_not_read() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("file");
        assert_eq!(read(&file, 5), Ok(None));
        fs::write(&file, "123456").unwrap();
        assert!(matches!(read(&file, 5), Err(ClaudeRefused::TooLarge(_))));
        assert!(matches!(
            read(home.path(), 5),
            Err(ClaudeRefused::Unreadable(_))
        ));
    }
}
