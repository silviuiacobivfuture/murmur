//! What a hotkey does beyond the command that it runs: one press works once, and the paste key
//! pastes where the cursor is.

use std::{
    fs::{File, OpenOptions, TryLockError},
    io::{Read, Seek, Write},
    path::PathBuf,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use clap::ArgMatches;
use murmur_core::Label;
use murmur_desktop::press::{self, Act, Focus, Kind, Unpressed};
use murmur_proto::{Failure, Pasted};

use super::{
    PICTURE, RESULT,
    passing::{After, Passing},
    words::{SAVE, step},
};
use crate::settings::Settings;

/// A command that the same long press started needs this long to find out.
const AFTER: Duration = Duration::from_millis(300);
/// A paste that fetches files can take long. Another press then counts again.
const LONG: Duration = Duration::from_secs(5);
/// One press that arrives in two ways does so within this time.
const TWICE: Duration = Duration::from_secs(2);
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

/// Keeps in mind when something was marked, since many terminals do not say it.
pub(crate) fn watch() {
    #[cfg(target_os = "linux")]
    if ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
    {
        thread::spawn(|| {
            loop {
                let _ = murmur_desktop::clipboard::watch(None);
                thread::sleep(WATCH_AGAIN);
            }
        });
    }
}

/// For the log: what was pressed in which program, or why nothing was.
pub(super) fn logged(focus: &Focus, act: Act, pressed: &Result<(), Unpressed>) -> String {
    match pressed {
        Ok(()) => format!("pressed {} in {}", focus.keys(act), focus.program),
        Err(Unpressed::Failed(detail)) => format!("press.failed in {}: {detail}", focus.program),
        Err(why) => format!("{} in {}", why.code(), focus.program),
    }
}

/// Where the cursor was when the key was pressed.
pub(super) type Aim = Result<Focus, Unpressed>;

pub(super) fn aim() -> Aim {
    match Settings::load().screen.paste {
        true => press::focus(None),
        false => Err(Unpressed::Off),
    }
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

/// What the Human has to do if murmur presses no key. `about` is such as "1 file from laptop".
pub(super) fn by_hand(aim: &Aim, what: What, about: &str) -> Option<Told> {
    let focus = match aim {
        Ok(focus) => focus,
        Err(why) => {
            return Some(Told {
                title: format!("{}: {about}", step(None, what)),
                body: in_terminal(why, what),
                keys: why.code().into(),
                offers: false,
            });
        }
    };
    if focus.kind.takes_only_text() && what != What::Text {
        return Some(Told {
            title: format!("{SAVE}: {about}"),
            body: only_text(focus, what),
            keys: format!("none in {}, which takes only text", focus.program),
            offers: true,
        });
    }
    None
}

/// Pastes this with one press. The clipboard has the same as before after it, unless the
/// Human still has to paste.
pub(super) fn paste(
    focus: &Focus,
    mut passing: Passing,
    content: &Pasted,
    about: &str,
) -> Result<Told, Failure> {
    let saved = passing.saved()?;
    let as_picture = is_picture(focus, content);
    passing.offer(content, as_picture)?;
    let pressed = press::press(None, focus, Act::Paste);
    let mut told = told(focus, what(&Ok(focus.clone()), content), &pressed, about);
    match pressed {
        Ok(()) => passing.finish(just_pressed(), saved).add(&mut told),
        Err(_) => passing.keep(),
    }
    Ok(told)
}

/// The key is pressed already, and a fast program may have read before this.
pub(super) fn just_pressed() -> Instant {
    let now = Instant::now();
    now.checked_sub(press::PRESSING).unwrap_or(now)
}

pub(super) fn is_picture(focus: &Focus, content: &Pasted) -> bool {
    what(&Ok(focus.clone()), content) == What::Picture
}

impl After {
    pub(super) fn add(&self, told: &mut Told) {
        if let Self::Unread { keys, .. } = self {
            let about = told.title.split_once(": ").map_or("", |(_, about)| about);
            told.title = format!("Now press {keys} if nothing came: {about}");
        }
        self.add_to(&mut told.body);
        self.log(&mut told.keys);
    }
}

fn in_terminal(why: &Unpressed, what: What) -> String {
    let others = what == What::Text && !cfg!(target_os = "macos");
    let others = others.then_some(" In a terminal, press Ctrl+Shift+V.");
    format!("{why}{}", others.unwrap_or_default())
}

fn only_text(focus: &Focus, what: What) -> String {
    let program = &focus.program;
    match what {
        What::Picture if focus.kind.is_terminal() => format!(
            "{program} takes only text. If the program in it takes pictures, press its own keys \
             for that instead."
        ),
        What::Picture => format!("{program} takes only text, and no pictures."),
        _ => format!(
            "{program} takes only text. To save the files in the folder of a terminal, run \
             `murmur paste --here`."
        ),
    }
}

pub(super) fn told(
    focus: &Focus,
    what: What,
    pressed: &Result<(), Unpressed>,
    about: &str,
) -> Told {
    let keys = focus.keys(Act::Paste);
    let (title, body) = match pressed {
        Ok(()) => (
            format!("Pasted: {about}"),
            format!("murmur pressed {keys} in {}.", focus.program),
        ),
        // The window in front is another one, so its keys are not known.
        Err(why @ Unpressed::Moved) => (
            format!("{}: {about}", step(None, what)),
            in_terminal(why, what),
        ),
        Err(why) => (
            format!("{}: {about}", step(Some(focus), what)),
            why.to_string(),
        ),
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
            let aim = Err(why.clone());
            let told = by_hand(&aim, What::Text, "1 file from laptop").unwrap();
            let keys = press::usual_paste();
            assert_eq!(told.title, format!("Now press {keys}: 1 file from laptop"));
            assert!(told.body.starts_with(&why.to_string()), "{}", told.body);
            let told = by_hand(&aim, What::Files, "1 file from laptop").unwrap();
            let expected = format!("Now press {keys} in the folder: 1 file from laptop");
            assert_eq!(told.title, expected);
            assert_eq!(told.keys, why.code());
        }
    }

    #[test]
    fn a_step_that_is_left_is_the_first_thing_with_its_keys() {
        let kitty = Focus::for_tests("kitty", Kind::Terminal);
        let about = "text, 9 characters from laptop";
        let told = |pressed| told(&kitty, What::Text, &pressed, about);
        assert_eq!(told(Ok(())).title, format!("Pasted: {about}"));
        let keys = kitty.keys(Act::Paste);
        let held = told(Err(Unpressed::Held));
        assert_eq!(held.title, format!("Now press {keys} in kitty: {about}"));
        // The window in front is another one, and its keys are not known.
        let moved = told(Err(Unpressed::Moved));
        let usual = press::usual_paste();
        assert_eq!(moved.title, format!("Now press {usual}: {about}"));
        // murmur pressed them, and the program did nothing.
        let mut unread = told(Ok(()));
        let after = After::Unread {
            program: "kitty".into(),
            keys: keys.clone(),
        };
        after.add(&mut unread);
        let expected = format!("Now press {keys} if nothing came: {about}");
        assert_eq!(unread.title, expected);
    }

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
                let told = by_hand(&Ok(focus(kind)), what, "1 file from laptop").unwrap();
                assert!(told.offers, "{kind:?}");
                assert_eq!(told.title, "Now press Save it: 1 file from laptop");
                assert!(
                    told.body.starts_with("notes takes only text"),
                    "{}",
                    told.body
                );
            }
        }
        assert!(by_hand(&Ok(focus(Kind::Other)), What::Files, "1 file").is_none());
        assert!(!Kind::Other.takes_only_text() && !Kind::Files.takes_only_text());
    }
}
