//! What a hotkey does beyond the command that it runs: the copy key takes what is marked,
//! and the paste key pastes where the cursor is.

use std::{
    fs::{File, OpenOptions, TryLockError},
    path::PathBuf,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use clap::ArgMatches;
use murmur_core::Label;
use murmur_desktop::{
    DesktopError,
    clipboard::{self, Clip, Source},
    press::{self, Act, Focus, Kind, Unpressed},
};
use murmur_proto::Pasted;

use super::PICTURE;
use crate::settings::Settings;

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
    if ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
    {
        thread::spawn(|| {
            loop {
                let _ = clipboard::watch(None);
                thread::sleep(WATCH_AGAIN);
            }
        });
    }
}

/// What the copy key takes.
pub(super) struct Found {
    pub(super) clip: Clip,
    pub(super) source: Source,
    /// Why murmur could not copy what is marked, if it had to try.
    pub(super) why: Option<Unpressed>,
    /// The key that murmur pressed made this copy.
    pub(super) is_new: bool,
}

impl Found {
    pub(super) fn plain(clip: Clip) -> Self {
        Self {
            clip,
            source: Source::Copied,
            why: None,
            is_new: false,
        }
    }
}

/// What the Human marked or copied last. Where marks cannot be read, murmur presses the keys
/// for copy first.
/// `keys`, for the log, is there also with an error.
pub(super) fn gather(keys: &mut String) -> Result<Found, DesktopError> {
    let mut why = None;
    if let Ok(focus) = press::focus(None)
        && focus.can_press_copy()
    {
        let before = clipboard::stamp(None);
        let pressed = press::press(None, &focus, Act::Copy);
        *keys = logged(&focus, Act::Copy, &pressed);
        match pressed {
            Ok(()) if is_copied(before) => {
                let clip = clipboard::read(None)?;
                return Ok(Found {
                    clip,
                    source: Source::Copied,
                    why,
                    is_new: true,
                });
            }
            Ok(()) => *keys += ", which copied nothing",
            Err(reason) => why = Some(reason),
        }
    }
    let (clip, source) = clipboard::latest(None)?;
    Ok(Found {
        clip,
        source,
        why,
        is_new: false,
    })
}

/// For the log: what was pressed in which program, or why nothing was.
fn logged(focus: &Focus, act: Act, pressed: &Result<(), Unpressed>) -> String {
    match pressed {
        Ok(()) => format!("pressed {} in {}", focus.keys(act), focus.program),
        Err(Unpressed::Failed(detail)) => format!("press.failed in {}: {detail}", focus.program),
        Err(why) => format!("{} in {}", why.code(), focus.program),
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
    match Settings::load().screen.paste {
        true => press::focus(None),
        false => Err(Unpressed::Off),
    }
}

/// Whether the program there pastes only what was marked.
pub(super) fn wants_marked(aim: &Aim) -> bool {
    aim.as_ref().is_ok_and(|focus| focus.kind.pastes_marked())
}

/// What a pasted thing is, as far as programs differ in what they take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum What {
    Text,
    /// It was copied as a picture, not as a file.
    Picture,
    Files,
}

/// A picture travels as a file with a name of murmur's own. A file manager takes the file,
/// all others the picture.
pub(super) fn what(aim: &Aim, content: &Pasted) -> What {
    match content {
        Pasted::Text(_) | Pasted::Both { .. } => What::Text,
        Pasted::Files(files) => {
            let named = |file: &PathBuf| file.file_name().is_some_and(|name| name == PICTURE);
            let in_files = aim.as_ref().is_ok_and(|focus| focus.kind == Kind::Files);
            match files.as_slice() {
                [file] if named(file) && !in_files => What::Picture,
                _ => What::Files,
            }
        }
    }
}

/// What came of a paste.
#[derive(Debug)]
pub(super) struct Told {
    pub(super) title: String,
    pub(super) body: String,
    /// For the log.
    pub(super) keys: String,
    /// The program takes no files, so the notice has buttons that save them.
    pub(super) offers: bool,
}

/// Pastes what is on the clipboard now. `about` is such as "1 file from laptop".
pub(super) fn paste(aim: Aim, what: What, about: &str) -> Told {
    let focus = match aim {
        Ok(focus) => focus,
        Err(why) => {
            return Told {
                title: ready(about),
                body: format!("{why} Paste it as usual."),
                keys: why.code().into(),
                offers: false,
            };
        }
    };
    if focus.kind.takes_only_text() && what != What::Text {
        return Told {
            title: ready(about),
            body: only_text(&focus, what),
            keys: format!("none in {}, which takes only text", focus.program),
            offers: true,
        };
    }
    let pressed = press::press(None, &focus, Act::Paste);
    told(&focus, &pressed, about)
}

pub(super) fn ready(about: &str) -> String {
    format!("Ready to paste: {about}")
}

fn only_text(focus: &Focus, what: What) -> String {
    let program = &focus.program;
    match what {
        What::Picture if focus.kind.is_terminal() => format!(
            "{program} takes only text. If the program in it takes pictures, press its own keys \
             for that, or save the picture."
        ),
        What::Picture => format!("{program} takes only text, so save the picture."),
        _ => format!(
            "{program} takes only text, so save the files, or run `murmur paste --here` in a \
             folder."
        ),
    }
}

pub(super) fn told(focus: &Focus, pressed: &Result<(), Unpressed>, about: &str) -> Told {
    let keys = focus.keys(Act::Paste);
    let (title, body) = match pressed {
        Ok(()) => (
            format!("Pasted: {about}"),
            format!("murmur pressed {keys} in {}.", focus.program),
        ),
        // The window in front is another one, so its keys are not known.
        Err(why @ Unpressed::Moved) => (ready(about), format!("{why} Paste it as usual.")),
        Err(why) => (ready(about), format!("{why} Press {keys} to paste.")),
    };
    Told {
        title,
        body,
        keys: logged(focus, Act::Paste, pressed),
        offers: false,
    }
}

/// Such as "from laptop, 5 minutes ago".
pub(super) fn origin(from: Option<&Label>, at: Option<u64>) -> String {
    let place = from.map_or("this machine", Label::as_str);
    match at {
        Some(at) => format!("from {place}, {}", ago(at)),
        None => format!("from {place}"),
    }
}

/// `at` is in milliseconds.
pub(super) fn ago(at: u64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |now| now.as_secs());
    age(now.saturating_sub(at / 1000))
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
            Unpressed::Off,
            Unpressed::Impossible,
            Unpressed::NoFocus,
            Unpressed::Failed("x".into()),
        ] {
            let told = paste(Err(why.clone()), What::Text, "1 file from laptop");
            assert_eq!(told.title, "Ready to paste: 1 file from laptop");
            assert_eq!(told.body, format!("{why} Paste it as usual."));
            assert_eq!(told.keys, why.code());
        }
    }

    #[test]
    fn a_picture_is_a_file_only_where_files_are_wanted() {
        let files = |names: &[&str]| Pasted::Files(names.iter().map(PathBuf::from).collect());
        let nowhere = Err(Unpressed::Impossible);
        let picture = files(&["/p/clipboard-image.png"]);
        assert_eq!(what(&nowhere, &picture), What::Picture);
        assert_eq!(what(&nowhere, &files(&["/p/holiday.png"])), What::Files);
        let two = files(&["/p/clipboard-image.png", "/p/a"]);
        assert_eq!(what(&nowhere, &two), What::Files);
        assert_eq!(what(&nowhere, &Pasted::Text("x".into())), What::Text);
    }

    #[test]
    fn what_takes_only_text_gets_no_files_but_an_offer() {
        let focus = |kind| Focus::for_tests("notes", kind);
        for kind in [
            Kind::Terminal,
            Kind::OldTerminal,
            Kind::Editor,
            Kind::TextOnly,
        ] {
            for what in [What::Files, What::Picture] {
                // No key is pressed for it, so this touches no desktop.
                let told = paste(Ok(focus(kind)), what, "1 file from laptop");
                assert!(told.offers, "{kind:?}");
                assert_eq!(told.title, "Ready to paste: 1 file from laptop");
                assert!(
                    told.body.starts_with("notes takes only text"),
                    "{}",
                    told.body
                );
            }
        }
        assert!(!Kind::Other.takes_only_text() && !Kind::Files.takes_only_text());
    }
}
