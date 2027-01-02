//! One press of a key works once, also if it is held or arrives in two ways.

use std::{
    fs::{File, OpenOptions, TryLockError},
    io::{Read, Seek, Write},
    thread,
    time::{Duration, SystemTime},
};

use clap::ArgMatches;

use super::RESULT;

/// A command that the same long press started needs this long to find out.
const AFTER: Duration = Duration::from_millis(300);
/// A paste that fetches files can take long. Another press then counts again.
const LONG: Duration = Duration::from_secs(5);
/// One press that arrives in two ways does so within this time.
const TWICE: Duration = Duration::from_secs(2);

/// Lets one press of a hotkey do its work only once.
pub(super) struct Turn(Option<File>);

impl Drop for Turn {
    fn drop(&mut self) {
        if self.0.is_some() {
            thread::sleep(AFTER);
        }
    }
}

/// While a key is held, desktops run its command again and again. `None`: an earlier one
/// already does the work.
pub(super) fn turn(act: &str, matches: &ArgMatches) -> Option<Turn> {
    if !matches.get_flag("notify") {
        return Some(Turn(None));
    }
    let path = murmur_cli::data_folder().join(format!("{act}.lock"));
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path);
    // Without a lock, it is still better to do the work.
    let Ok(mut file) = file else {
        return Some(Turn(None));
    };
    match file.try_lock() {
        Ok(()) => {
            let way = match matches.contains_id(RESULT) {
                true => "stream",
                false => "key",
            };
            let is_first = !came_otherwise(&mut file, way);
            let _ = file
                .set_len(0)
                .and_then(|()| file.write_all(way.as_bytes()));
            let _ = file.set_modified(SystemTime::now());
            is_first.then_some(Turn(Some(file)))
        }
        Err(TryLockError::WouldBlock) => {
            let begun = file.metadata().and_then(|about| about.modified()).ok()?;
            let is_long = begun.elapsed().is_ok_and(|since| since > LONG);
            is_long.then_some(Turn(None))
        }
        Err(TryLockError::Error(_)) => Some(Turn(None)),
    }
}

/// Whether the same press was carried out a moment ago: it can reach this machine through the
/// stream, and through the machine in front of the Human as well.
fn came_otherwise(file: &mut File, way: &str) -> bool {
    let mut before = String::new();
    let begun = file.metadata().and_then(|about| about.modified());
    let is_recent = begun.is_ok_and(|at| at.elapsed().is_ok_and(|since| since < TWICE));
    let is_read = file.read_to_string(&mut before).is_ok();
    let _ = file.rewind();
    is_recent && is_read && !before.is_empty() && before != way
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_press_in_two_ways_counts_once() {
        let mut file = tempfile::tempfile().unwrap();
        assert!(!came_otherwise(&mut file, "key"));
        file.write_all(b"stream").unwrap();
        file.rewind().unwrap();
        assert!(came_otherwise(&mut file, "key"));
        // The next press of the same way is a new one.
        assert!(!came_otherwise(&mut file, "stream"));
        file.set_modified(SystemTime::now() - TWICE).unwrap();
        assert!(!came_otherwise(&mut file, "key"));
    }
}
