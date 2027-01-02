//! murmur presses the keys of other programs, and these work only with the clipboard. So what
//! the Human has there is kept, in memory only, and put back just as it was.

use std::{sync::mpsc::Receiver, time::Duration};

use super::{Clip, check, platform};
use crate::DesktopError;

/// What a password manager marked stays no longer than this after it was put back. Its program
/// may have wanted to clear it in the moment when it was away, and 10 seconds is what KeePassXC
/// waits.
const SECRET: Duration = Duration::from_secs(10);

pub struct Passing {
    inner: platform::Passing,
    limit: Option<Duration>,
}

impl Passing {
    /// `and_marked`: what is marked is replaced and put back as well, for old terminals.
    pub fn new(display: Option<&str>, and_marked: bool) -> Result<Self, DesktopError> {
        let inner = platform::Passing::new(display, and_marked)?;
        Ok(Self { inner, limit: None })
    }

    /// Keeps all formats of what is there now. `false` if this system cannot put it back.
    pub fn save(&mut self) -> Result<bool, DesktopError> {
        let is_saved = self.inner.save()?;
        if self.inner.is_secret() {
            self.limit = Some(SECRET);
        }
        Ok(is_saved)
    }

    /// Gets something each time that the program reads which has the window `by`, or any one
    /// without it. `None` if nobody can tell.
    pub fn reads(&self, by: Option<u64>) -> Option<Receiver<()>> {
        self.inner.reads(by)
    }

    pub fn offer(&mut self, clip: Clip) -> Result<(), DesktopError> {
        check(&clip)?;
        self.inner.offer(clip)
    }

    /// Puts back what was saved, in the place of what was offered here. With `seen`, in the
    /// place of the copy that another program made, which had this [`super::stamp`]. Returns
    /// `false` if something else was copied since. That wins.
    pub fn put_back(&mut self, seen: Option<u64>) -> Result<bool, DesktopError> {
        self.inner.put_back(seen)
    }

    /// Waits until something else has been copied. `is_back`: a secret ends before.
    pub fn wait(&self, is_back: bool) {
        self.inner.wait(self.limit.filter(|_| is_back));
    }
}
