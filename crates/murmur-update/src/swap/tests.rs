use std::{
    cell::Cell,
    panic::{AssertUnwindSafe, catch_unwind},
};

use super::*;

thread_local! {
    static CRASH_AT: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Called at every step of a swap. A panic skips all the cleanup that an error
/// would get, much like a killed process.
pub(super) fn crash_here() {
    match CRASH_AT.get() {
        Some(0) => {
            CRASH_AT.set(None);
            panic!("crash");
        }
        Some(left) => CRASH_AT.set(Some(left - 1)),
        None => {}
    }
}

const OLDER: Version = Version::new(0, 1, 0);
const OLD: Version = Version::new(0, 2, 0);
const NEW: Version = Version::new(0, 3, 0);

struct World {
    folder: TempDir,
}

impl World {
    /// The programs are plain text here, since the swap never runs them.
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("murmur"), OLD.to_string()).unwrap();
        fs::write(folder.path().join("murmur.previous"), OLDER.to_string()).unwrap();
        Self { folder }
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.folder.path().join(name)).unwrap()
    }

    fn place(&self) -> Place {
        Place::open(self.folder.path().join("murmur")).unwrap()
    }

    fn update(&self, works: bool) -> Result<(), UpdateError> {
        let place = self.place();
        let staged = place.temporary("new");
        fs::write(&staged, NEW.to_string()).unwrap();
        place.activate(&staged, &NEW, &OLD, &mut service(works))
    }

    fn assert_clean(&self) {
        let mut names: Vec<_> = fs::read_dir(self.folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, [LOCK, "murmur", "murmur.previous"]);
    }
}

/// Answers as whatever is installed, except that the new version may be broken.
fn service(new_works: bool) -> impl FnMut(&Path, &Version) -> Result<(), String> {
    move |program: &Path, version: &Version| {
        let answer = fs::read_to_string(program).unwrap();
        if answer == NEW.to_string() && !new_works {
            return Err("no answer".into());
        }
        if answer != version.to_string() {
            return Err(format!("{answer} answered"));
        }
        Ok(())
    }
}

#[test]
fn a_crash_at_any_step_leaves_a_working_program() {
    for works in [true, false] {
        let mut crashes = 0;
        loop {
            let world = World::new();
            CRASH_AT.set(Some(crashes));
            let result = catch_unwind(AssertUnwindSafe(|| world.update(works)));
            CRASH_AT.set(None);
            if result.is_ok() {
                break;
            }
            crashes += 1;
            let context = format!("works: {works}, step {crashes}");
            let program = world.read("murmur");
            assert!(
                [OLD, NEW].iter().any(|v| v.to_string() == program),
                "{context}"
            );
            // A program that was never confirmed still has its predecessor.
            if program == NEW.to_string() {
                assert_eq!(world.read("murmur.previous"), OLD.to_string(), "{context}");
            }

            // The next run settles it before doing anything else.
            let settled = world.place().settle(&mut service(works));
            let now = world.read("murmur");
            if program == NEW.to_string() && !works {
                assert_eq!(settled.unwrap_err(), unhealthy(), "{context}");
                assert_eq!(now, OLD.to_string(), "{context}");
            } else {
                assert_eq!(settled, Ok(()), "{context}");
                assert_eq!(now, program, "{context}");
            }
            assert!(!world.folder.path().join(NOTE).exists(), "{context}");
        }
        assert!(crashes >= 5, "only {crashes} steps were tried");
    }
}

fn unhealthy() -> UpdateError {
    UpdateError::Unhealthy {
        version: NEW,
        restored: OLD,
        reason: "no answer".into(),
    }
}

#[test]
fn success_keeps_the_old_version_and_failure_restores_both() {
    let world = World::new();
    assert_eq!(world.update(true), Ok(()));
    assert_eq!(world.read("murmur"), NEW.to_string());
    assert_eq!(world.read("murmur.previous"), OLD.to_string());
    world.assert_clean();

    let world = World::new();
    assert_eq!(world.update(false), Err(unhealthy()));
    assert_eq!(world.read("murmur"), OLD.to_string());
    assert_eq!(world.read("murmur.previous"), OLDER.to_string());
    world.assert_clean();
}

#[test]
fn a_swap_that_cannot_happen_changes_nothing() {
    let world = World::new();
    let place = world.place();
    // The new program vanishes after it was recorded.
    let staged = place.temporary("new");
    fs::create_dir(&staged).unwrap();
    let result = place.activate(&staged, &NEW, &OLD, &mut service(true));
    assert!(result.is_err());
    drop(place);
    assert_eq!(world.read("murmur"), OLD.to_string());
    assert_eq!(world.read("murmur.previous"), OLDER.to_string());
    world.assert_clean();
}

#[test]
fn a_note_about_another_program_is_ignored() {
    let world = World::new();
    let note = world.folder.path().join(NOTE);
    for text in ["", "nonsense", "0.3.0\n0.2.0\n0000\n"] {
        fs::write(&note, text).unwrap();
        let place = world.place();
        assert_eq!(place.settle(&mut service(false)), Ok(()), "{text}");
        assert!(!note.exists());
        assert_eq!(world.read("murmur"), OLD.to_string());
    }
}

#[test]
fn a_running_program_is_moved_aside() {
    let folder = tempfile::tempdir().unwrap();
    let path = |name: &str| folder.path().join(name);
    fs::write(path("murmur"), "old").unwrap();
    fs::write(path("new"), "new").unwrap();
    replace_running(&path("new"), &path("murmur"), &path("aside")).unwrap();
    assert_eq!(fs::read_to_string(path("murmur")).unwrap(), "new");
    assert_eq!(fs::read_to_string(path("aside")).unwrap(), "old");

    fs::remove_file(path("aside")).unwrap();
    let result = replace_running(&path("missing"), &path("murmur"), &path("aside"));
    assert!(result.is_err());
    assert_eq!(fs::read_to_string(path("murmur")).unwrap(), "new");
}
