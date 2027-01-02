//! What a hotkey does beyond the command that it runs: the copy key takes what is marked,
//! and the paste key pastes where the cursor is.

use std::{
    fs::{File, OpenOptions, TryLockError},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use clap::ArgMatches;
use murmur_core::Label;
use murmur_desktop::{
    DesktopError,
    clipboard::{self, Clip, Source},
    press::{self, Act, Focus, Unpressed},
};
use murmur_proto::Pasted;

/// How long a program may take to copy after its key was pressed.
const COPYING: Duration = Duration::from_secs(1);
const LOOK: Duration = Duration::from_millis(20);
/// A command that the same long press started needs this long to find out.
const AFTER: Duration = Duration::from_millis(300);
/// A paste that fetches files can take long. Another press then counts again.
const LONG: Duration = Duration::from_secs(5);
/// How long to wait before watching again, if the display is gone.
#[cfg(target_os = "linux")]
const WATCH_AGAIN: Duration = Duration::from_secs(60);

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
        .write(true)
        .truncate(false)
        .open(path);
    // Without a lock, it is still better to do the work.
    let Ok(file) = file else {
        return Some(Turn(None));
    };
    match file.try_lock() {
        Ok(()) => {
            let _ = file.set_modified(SystemTime::now());
            Some(Turn(Some(file)))
        }
        Err(TryLockError::WouldBlock) => {
            let begun = file.metadata().and_then(|about| about.modified()).ok()?;
            let is_long = begun.elapsed().is_ok_and(|since| since > LONG);
            is_long.then_some(Turn(None))
        }
        Err(TryLockError::Error(_)) => Some(Turn(None)),
    }
}

/// Keeps in mind when something was marked, since many terminals do not say it.
pub(crate) fn watch() {
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        thread::spawn(|| {
            loop {
                let _ = clipboard::watch(None);
                thread::sleep(WATCH_AGAIN);
            }
        });
    }
}

/// What the Human marked or copied last. Files that are only marked in a file manager are
/// copied there first.
pub(super) fn gather(only_files: bool) -> Result<(Clip, Source), DesktopError> {
    if let Ok(focus) = press::focus(None)
        && focus.can_press_copy()
    {
        let before = clipboard::stamp(None);
        if press::press(None, &focus, Act::Copy).is_ok() && is_copied(before) {
            return clipboard::read(None).map(|clip| (clip, Source::Copied));
        }
    }
    match only_files {
        true => clipboard::read(None).map(|clip| (clip, Source::Copied)),
        false => clipboard::latest(None),
    }
}

fn is_copied(before: Option<u64>) -> bool {
    let begun = Instant::now();
    while begun.elapsed() < COPYING {
        thread::sleep(LOOK);
        let now = clipboard::stamp(None);
        if now.is_some() && now != before {
            return true;
        }
    }
    false
}

/// Where the cursor was when the key was pressed.
pub(super) type Aim = Result<Focus, Unpressed>;

pub(super) fn aim() -> Aim {
    press::focus(None)
}

/// Whether the program there pastes only what was marked.
pub(super) fn wants_marked(aim: &Aim) -> bool {
    aim.as_ref().is_ok_and(|focus| focus.kind.pastes_marked())
}

/// Pastes what is on the clipboard now. Returns the title and the text of the notice.
pub(super) fn paste(aim: Aim, content: &Pasted, what: &str) -> (String, String) {
    let pressed = aim.and_then(|focus| {
        let no_files = focus.kind.is_terminal() && matches!(content, Pasted::Files(_));
        let pressed = match no_files {
            true => None,
            false => Some(press::press(None, &focus, Act::Paste)),
        };
        Ok((focus, pressed))
    });
    words(pressed, what)
}

fn words(
    pressed: Result<(Focus, Option<Result<(), Unpressed>>), Unpressed>,
    what: &str,
) -> (String, String) {
    let ready = format!("Ready to paste: {what}");
    match pressed {
        Ok((focus, Some(Ok(())))) => {
            let body = format!(
                "murmur pressed {} in {}.",
                focus.paste_keys(),
                focus.program
            );
            (format!("Pasted: {what}"), body)
        }
        Ok((_, None)) => {
            let body = "A terminal takes no files. In the folder where you want them, run \
                        `murmur paste --here`.";
            (ready, body.into())
        }
        // The window in front is another one, so its keys are not known.
        Ok((_, Some(Err(why @ Unpressed::Moved)))) => (ready, format!("{why} Paste it as usual.")),
        Ok((focus, Some(Err(why)))) => (
            ready,
            format!("{why} Press {} to paste.", focus.paste_keys()),
        ),
        Err(Unpressed::Impossible) => (ready, "Paste it here as usual.".into()),
        Err(why) => (ready, format!("{why} Paste it as usual.")),
    }
}

/// Such as "from laptop, 5 minutes ago".
pub(super) fn origin(from: Option<&Label>, at: Option<u64>) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |now| now.as_secs());
    let place = from.map_or("this machine", Label::as_str);
    match at {
        Some(at) => format!("from {place}, {}", age(now.saturating_sub(at / 1000))),
        None => format!("from {place}"),
    }
}

fn age(seconds: u64) -> String {
    let (count, unit) = match seconds {
        0..60 => return "just now".into(),
        60..3600 => (seconds / 60, "minute"),
        3600..86400 => (seconds / 3600, "hour"),
        _ => (seconds / 86400, "day"),
    };
    let many = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{many} ago")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_says_where_it_is_from_and_how_old_it_is() {
        for (seconds, expected) in [
            (0, "just now"),
            (59, "just now"),
            (60, "1 minute ago"),
            (5 * 60 + 59, "5 minutes ago"),
            (3600, "1 hour ago"),
            (23 * 3600, "23 hours ago"),
            (24 * 3600, "1 day ago"),
            (72 * 3600, "3 days ago"),
        ] {
            assert_eq!(age(seconds), expected);
        }
        let laptop: Label = "laptop".parse().unwrap();
        // A clock that is ahead is no reason for a strange text.
        assert_eq!(
            origin(Some(&laptop), Some(u64::MAX)),
            "from laptop, just now"
        );
        assert!(origin(None, Some(0)).starts_with("from this machine, "));
        assert_eq!(origin(Some(&laptop), None), "from laptop");
    }

    #[test]
    fn whatever_stops_the_keys_has_its_words() {
        for why in [
            Unpressed::NoFocus,
            Unpressed::Moved,
            Unpressed::Held,
            Unpressed::Failed("x".into()),
        ] {
            let (title, body) = words(Err(why.clone()), "1 file from laptop");
            assert_eq!(title, "Ready to paste: 1 file from laptop");
            assert!(body.starts_with(&why.to_string()), "{body}");
            assert!(body.ends_with("Paste it as usual."), "{body}");
        }
    }
}
