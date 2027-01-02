//! The copy key takes what is marked.

use std::{
    thread,
    time::{Duration, Instant},
};

use murmur_desktop::{
    DesktopError,
    clipboard::{self, Clip, Source},
    press::{self, Act, Focus, Unpressed},
};

use super::{after::After, one_press::logged, passing::Passing};

/// How long a program may take to copy after its key was pressed.
const COPYING: Duration = Duration::from_secs(1);
const LOOK: Duration = Duration::from_millis(20);

/// What the copy key takes.
pub(super) struct Found {
    pub(super) clip: Clip,
    pub(super) source: Source,
    /// Why murmur could not copy what is marked, if it had to try.
    pub(super) why: Option<Unpressed>,
    /// The key that murmur pressed made this copy.
    pub(super) is_new: bool,
    /// What became of the clipboard, if murmur needed it.
    pub(super) after: After,
}

impl Found {
    pub(super) fn plain(clip: Clip) -> Self {
        Self {
            clip,
            source: Source::Copied,
            why: None,
            is_new: false,
            after: After::Same,
        }
    }
}

/// What the Human marked or copied last. Where marks cannot be read, murmur presses the keys
/// for copy first.
/// `keys`, for the log, is there also with an error.
pub(super) fn gather(keys: &mut String) -> Result<Found, DesktopError> {
    let mut why = None;
    let focus = press::focus(None).ok();
    if focus.as_ref().is_some_and(Focus::hides_marks)
        && let Ok((clip, Source::Marked)) = clipboard::latest(None)
    {
        return Ok(Found {
            source: Source::Marked,
            ..Found::plain(clip)
        });
    }
    if let Some(focus) = focus.filter(|it| it.can_press_copy() || it.hides_marks()) {
        // Kept before the key is pressed. The copy works without it too.
        let passing = Passing::begin(&focus).and_then(|passing| {
            let saved = passing.saved()?;
            Ok((passing, saved))
        });
        let before = clipboard::stamp(None);
        let pressed = press::press(None, &focus, Act::Copy);
        *keys = logged(&focus, Act::Copy, &pressed);
        match pressed {
            Ok(()) if is_copied(before) => {
                let (clip, seen) = (clipboard::read(None), clipboard::stamp(None));
                let after = match passing {
                    Ok((passing, None)) => passing.back(seen),
                    Ok((passing, Some(after))) => {
                        passing.end();
                        after
                    }
                    Err(failure) => After::New(format!(
                        "murmur could not keep what was on your clipboard before: {}.",
                        failure.message
                    )),
                };
                after.log(keys);
                return Ok(Found {
                    clip: clip?,
                    source: Source::Copied,
                    why,
                    is_new: true,
                    after,
                });
            }
            Ok(()) => *keys += ", which copied nothing",
            Err(reason) => why = Some(reason),
        }
        if let Ok((passing, _)) = passing {
            passing.end();
        }
    }
    let (clip, source) = clipboard::latest(None)?;
    Ok(Found {
        clip,
        source,
        why,
        is_new: false,
        after: After::Same,
    })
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
