//! Keys and room details kept in the data folder. They are what makes a
//! restart need no password, so the folder is private to the user.

use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

use murmur_core::{Label, MachineId};
use murmur_net::MachineKey;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use zeroize::Zeroizing;

use crate::{DaemonError, hub::lock};

const KEY: &str = "machine.key";
/// Files keep the names from when a room was called a session, or going back to an
/// older version would lose them.
const ROOM: &str = "session.json";
/// The room file of a room being left, until everything else is gone.
const LEAVING: &str = "leaving.json";
pub(crate) const DATABASE: &str = "murmur.db";
pub(crate) const FILES: &str = "files";
/// Belongs to the machine and not to a room, so it is not in `CONTENTS`.
pub(crate) const DEFAULTS: &str = "defaults.json";
/// What others on the net see, and what was asked of them. As `DEFAULTS`.
pub(crate) const AROUND: &str = "around.json";
/// As `DEFAULTS`.
pub(crate) const ROUTER: &str = "router.json";
/// The text for all agents, see `contexts::spread`. As `DEFAULTS`.
pub(crate) const CONTEXTS: &str = "contexts.json";
/// Limits for all rooms, see `limits::spread`.
pub(crate) const LIMITS: &str = "limits.json";
/// The texts that Claudes which murmur starts have in their system prompt.
pub(crate) const PROMPT: &str = "start_context.md";
/// As `DEFAULTS`: when this machine warns, and of what it does now.
pub(crate) const WARNINGS: &str = "warnings.json";
/// As `DEFAULTS`: where agents may be started.
pub(crate) const STARTS: &str = "starts.json";
/// As `DEFAULTS`: when backups are made. It has the key for them, so it is in none.
pub(crate) const BACKUPS: &str = "backup.json";
/// As `DEFAULTS`: another network that is only tried, see `control::trial`.
pub(crate) const TRIAL: &str = "trial.json";
/// As `DEFAULTS`: changes for machines that are away, see `control::later`.
pub(crate) const LATER: &str = "later.json";
/// The Human was asked what their other machines may do on this one.
pub(crate) const OFFERED: &str = "offered.json";
/// As `DEFAULTS`: how often this machine was there, see `start::record`.
pub(crate) const RECORD: &str = "record.json";
/// The Human knows that the yes for starts also starts leads, see `start::told`.
pub(crate) const STARTS_TOLD: &str = "starts_told.json";
/// What an update had to do here, see `moving`. Versions before 0.9 do not know it.
pub(crate) const MOVING: &str = "moving-on.json";
pub(crate) const MOVING_LOCK: &str = "moving-on.lock";
/// What of it is in the log.
pub(crate) const MOVING_TOLD: &str = "moving-on-told.json";
pub(crate) const PHONES: &str = "phones.json";
/// Whether the web page is on here, as versions long ago noted it. Now the group of the
/// Human's machines knows that (`page::choice`).
pub(crate) const PAGE: &str = "page.json";
/// The Human wants no page. It belongs to the machine and stays when a room is
/// left, so that a new one does not turn the page on again.
pub(crate) const PAGE_OFF: &str = "page_off.json";
/// Files on their way to a signed-in phone.
pub(crate) const DOWNLOADS: &str = "downloads";
/// What belongs to one room, apart from its own file and the key.
const CONTENTS: [&str; 6] = [DATABASE, FILES, PHONES, PAGE, DOWNLOADS, PROMPT];

/// Everything needed to reopen the room after a restart.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Enrolment {
    #[serde(rename = "session")]
    pub(crate) room: [u8; 16],
    pub(crate) name: Label,
    pub(crate) founder: MachineId,
    /// The machine that let this one in. Trusted until the log arrives.
    pub(crate) introducer: Option<MachineId>,
    pub(crate) storage_key: [u8; 32],
}

#[derive(Clone)]
pub(crate) struct Profile {
    folder: PathBuf,
}

impl Profile {
    pub(crate) fn open(folder: &Path) -> Result<Self, DaemonError> {
        fs::create_dir_all(folder)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        }
        Ok(Self {
            folder: folder.to_owned(),
        })
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// Loads this machine's key, creating it on first use.
    pub(crate) fn machine_key(&self) -> Result<MachineKey, DaemonError> {
        let seed = match self.read(KEY)? {
            Some(bytes) => bytes,
            None => {
                let seed = Zeroizing::new(random::<32>()?.to_vec());
                self.write(KEY, &seed)?;
                seed
            }
        };
        let seed = seed
            .as_slice()
            .try_into()
            .map_err(|_| murmur_net::NetError::InvalidKey)?;
        Ok(MachineKey::from_seed(seed)?)
    }

    pub(crate) fn enrolment(&self) -> Result<Option<Enrolment>, DaemonError> {
        self.load(ROOM)
    }

    pub(crate) fn enrol(&self, enrolment: &Enrolment) -> Result<(), DaemonError> {
        self.save(ROOM, enrolment)
    }

    pub(crate) fn load<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>, DaemonError> {
        self.read(name)?
            .map(|json| {
                serde_json::from_slice(&json)
                    .map_err(|error| DaemonError::Io(format!("{name}: {error}")))
            })
            .transpose()
    }

    pub(crate) fn save<T: Serialize>(&self, name: &str, value: &T) -> Result<(), DaemonError> {
        let json = serde_json::to_vec(value)
            .map(Zeroizing::new)
            .map_err(|error| DaemonError::Io(error.to_string()))?;
        self.write(name, &json)
    }

    /// A file that is not JSON. Only this account can read it.
    pub(crate) fn save_text(&self, name: &str, text: &str) -> Result<(), DaemonError> {
        self.write(name, text.as_bytes())
    }

    /// As it was read, for what comes back from a backup.
    pub(crate) fn save_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), DaemonError> {
        self.write(name, bytes)
    }

    /// Deletes the room and this machine's key. A machine that joins again
    /// must do so with a new key.
    ///
    /// The room ends with one rename. If this is interrupted later, the next
    /// start finds the renamed file and finishes the work.
    pub(crate) fn erase(&self) -> Result<(), DaemonError> {
        self.begin_erasing()?;
        self.finish_erasing()
    }

    /// From here on the room is over, even if murmur ends right after.
    pub(crate) fn begin_erasing(&self) -> Result<(), DaemonError> {
        match fs::rename(self.path(ROOM), self.path(LEAVING)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
            _ => self.sync(),
        }
    }

    /// Deletes the folder. Only for one that holds nothing but one room,
    /// which must have been erased.
    pub(crate) fn remove(&self) -> Result<(), DaemonError> {
        Ok(fs::remove_dir_all(&self.folder)?)
    }

    /// Completes an interrupted `erase`, if there was one.
    pub(crate) fn finish_erasing(&self) -> Result<(), DaemonError> {
        if !self.path(LEAVING).try_exists()? {
            return Ok(());
        }
        self.delete(KEY)?;
        self.delete_contents()?;
        self.sync()?;
        self.delete(LEAVING)
    }

    /// Clears the folder for a new room. The room file is written last, so
    /// without one anything here is left from a setup that did not finish. Its
    /// key was never stored, so nobody can read it any more.
    pub(crate) fn clear(&self) -> Result<(), DaemonError> {
        if self.path(ROOM).try_exists()? {
            return Err(DaemonError::AlreadyInRoom);
        }
        self.delete_contents()
    }

    fn delete_contents(&self) -> Result<(), DaemonError> {
        CONTENTS.iter().try_for_each(|name| self.delete(name))
    }

    /// Deletes a file or folder, and what an interrupted `write` left of it.
    pub(crate) fn delete(&self, name: &str) -> Result<(), DaemonError> {
        let path = self.path(name);
        for path in [path.with_extension("new"), path] {
            let is_folder = fs::symlink_metadata(&path).is_ok_and(|found| found.is_dir());
            let deleted = if is_folder {
                fs::remove_dir_all(&path)
            } else {
                fs::remove_file(&path)
            };
            match deleted {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                _ => {}
            }
        }
        Ok(())
    }

    /// Makes renames and deletions durable. Windows does that by itself.
    fn sync(&self) -> Result<(), DaemonError> {
        #[cfg(unix)]
        fs::File::open(&self.folder)?.sync_all()?;
        Ok(())
    }

    fn read(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, DaemonError> {
        match fs::read(self.path(name)) {
            Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Replaces a file completely or not at all.
    fn write(&self, name: &str, contents: &[u8]) -> Result<(), DaemonError> {
        // Two at once would share the new file, and one would find it gone.
        static WRITING: Mutex<()> = Mutex::new(());
        let _alone = lock(&WRITING);
        let new = self.path(name).with_extension("new");
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&new)?;
        file.write_all(contents)?;
        file.sync_all()?;
        fs::rename(new, self.path(name))?;
        self.sync()
    }
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N], DaemonError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|error| DaemonError::Io(error.to_string()))?;
    Ok(bytes)
}

pub(crate) fn hex(id: &[u8]) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(profile: &Profile) -> Vec<String> {
        let found = fs::read_dir(&profile.folder).unwrap();
        let mut names: Vec<_> = found
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// Everything a room leaves in the folder, with half-written files.
    fn used() -> (tempfile::TempDir, Profile) {
        let folder = tempfile::tempdir().unwrap();
        let profile = Profile::open(folder.path()).unwrap();
        for name in [KEY, ROOM, DATABASE, PHONES, PAGE, "machine.new"] {
            fs::write(profile.path(name), "x").unwrap();
        }
        for name in [FILES, DOWNLOADS] {
            fs::create_dir(profile.path(name)).unwrap();
            fs::write(profile.path(name).join("a"), "x").unwrap();
        }
        (folder, profile)
    }

    #[test]
    fn the_same_file_can_be_saved_by_several_at_once() {
        let folder = tempfile::tempdir().unwrap();
        std::thread::scope(|scope| {
            for writer in 0..8 {
                let profile = Profile::open(folder.path()).unwrap();
                scope.spawn(move || {
                    for _ in 0..20 {
                        profile.save("some.json", &writer).unwrap();
                    }
                });
            }
        });
        let profile = Profile::open(folder.path()).unwrap();
        assert_eq!(names(&profile), ["some.json"]);
    }

    #[test]
    fn that_no_page_is_wanted_outlives_the_room() {
        let (_folder, profile) = used();
        profile.save(PAGE_OFF, &true).unwrap();
        profile.erase().unwrap();
        assert_eq!(names(&profile), [PAGE_OFF]);
        profile.clear().unwrap();
        assert_eq!(profile.load::<bool>(PAGE_OFF).unwrap(), Some(true));
    }

    #[test]
    fn leaving_can_be_interrupted_anywhere() {
        // In the order in which `erase` deletes them.
        let steps: Vec<_> = [KEY].into_iter().chain(CONTENTS).collect();
        for done in 0..=steps.len() {
            let (_folder, profile) = used();
            fs::rename(profile.path(ROOM), profile.path(LEAVING)).unwrap();
            for name in &steps[..done] {
                profile.delete(name).unwrap();
            }
            assert!(profile.enrolment().unwrap().is_none());
            profile.finish_erasing().unwrap();
            assert!(names(&profile).is_empty(), "{done}: {:?}", names(&profile));
        }
        let (_folder, profile) = used();
        profile.erase().unwrap();
        assert!(names(&profile).is_empty());
    }

    #[test]
    fn leftovers_go_but_a_room_and_the_key_stay() {
        let (_folder, profile) = used();
        assert_eq!(profile.clear(), Err(DaemonError::AlreadyInRoom));
        assert_eq!(names(&profile).len(), 8);
        fs::remove_file(profile.path(ROOM)).unwrap();
        profile.clear().unwrap();
        assert_eq!(names(&profile), [KEY, "machine.new"]);
    }
}
