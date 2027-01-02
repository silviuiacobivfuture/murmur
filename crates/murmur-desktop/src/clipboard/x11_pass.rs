//! Something on the X11 clipboard for a moment, and then what was there before.

use std::{sync::mpsc, time::Duration};

use x11rb::CURRENT_TIME;

use super::{
    Clip, everything, formats,
    x11_read::{self, COPIED, MARKED, Reader},
    x11_write::{After, Format, Offer, Owner, Reads},
};
use crate::{DesktopError, x11::XError};

pub(super) struct Passing {
    display: Option<String>,
    /// The clipboard, and what is marked if that is needed too.
    boards: Vec<Board>,
}

struct Board {
    name: &'static str,
    owner: Owner,
    before: Before,
}

/// What was there before.
enum Before {
    Unknown,
    Empty,
    Saved(Saved),
}

struct Saved {
    formats: Vec<Format>,
    time: u32,
    is_secret: bool,
}

impl Board {
    fn save(&mut self, display: Option<&str>) -> Result<(), DesktopError> {
        let mut reader = Reader::new(display, self.name)?;
        if reader.owner().is_none() {
            self.before = Before::Empty;
            return Ok(());
        }
        let time = reader.taken(display).unwrap_or(CURRENT_TIME);
        let mut names = reader.formats()?;
        if names.is_empty() {
            // Very old programs offer no list.
            names = vec!["STRING".into()];
        }
        let formats = everything::of(&names, |name, patience| {
            reader.patience = patience;
            let found = reader.whole(name)?;
            Ok(found.map(|found| {
                let size = found.bytes.len();
                (found, size)
            }))
        })?;
        self.before = Before::Saved(Saved {
            formats,
            time,
            is_secret: formats::is_secret(&names),
        });
        Ok(())
    }

    fn time(&self) -> u32 {
        match &self.before {
            Before::Saved(saved) => saved.time,
            Before::Empty | Before::Unknown => CURRENT_TIME,
        }
    }

    /// Returns whether nothing else was copied meanwhile.
    fn put_back(&mut self, after: After) -> Result<bool, XError> {
        match std::mem::replace(&mut self.before, Before::Unknown) {
            Before::Unknown => Ok(true),
            Before::Empty => {
                // To take it from the program that has it now is the only way to empty it.
                let nothing = Offer {
                    time: CURRENT_TIME,
                    formats: Vec::new(),
                };
                let is_back = self.owner.put_as_old(nothing, after)?;
                self.owner.release()?;
                Ok(is_back)
            }
            Before::Saved(saved) => {
                let offer = Offer {
                    time: saved.time,
                    formats: saved.formats,
                };
                self.owner.put_as_old(offer, after)
            }
        }
    }
}

impl Passing {
    pub fn new(display: Option<&str>, and_marked: bool) -> Result<Self, DesktopError> {
        let names = [COPIED, MARKED]
            .into_iter()
            .take(1 + usize::from(and_marked));
        let boards = names.map(|name| {
            Ok(Board {
                name,
                owner: Owner::of(display, name)?,
                before: Before::Unknown,
            })
        });
        Ok(Self {
            display: display.map(str::to_owned),
            boards: boards.collect::<Result<_, DesktopError>>()?,
        })
    }

    pub fn save(&mut self) -> Result<(), DesktopError> {
        let display = self.display.as_deref();
        for board in &mut self.boards {
            let saved = board.save(display);
            // What was marked is of less use, and its program still shows it.
            if board.name == COPIED {
                saved?;
            }
        }
        Ok(())
    }

    /// `by`: a window of the program whose reading counts.
    pub fn reads(&self, by: Option<u64>) -> mpsc::Receiver<()> {
        let (tell, reads) = mpsc::channel();
        let by = by.and_then(|window| u32::try_from(window).ok());
        for board in &self.boards {
            let tell = tell.clone();
            board.owner.tell_reads(Reads { tell, by });
        }
        reads
    }

    pub fn offer(&mut self, clip: &Clip) -> Result<(), DesktopError> {
        for board in &self.boards {
            board.owner.pass(clip.clone(), board.time())?;
        }
        Ok(())
    }

    /// `seen`: the copy of another program that may be replaced. Without it, only what murmur
    /// offers. Returns `false` if something else was copied, which then stays.
    pub fn put_back(&mut self, seen: Option<u64>) -> Result<bool, DesktopError> {
        let mut is_back = true;
        for board in &mut self.boards {
            let after = match seen {
                Some(seen) if x11_read::stamp(self.display.as_deref()) != Some(seen) => {
                    return Ok(false);
                }
                // The first half of a stamp is the window that has it.
                Some(seen) => After::Only(u32::try_from(seen >> 32).unwrap_or_default()),
                None => After::Only(board.owner.window()),
            };
            let result = board.put_back(after)?;
            if board.name == COPIED {
                is_back = result;
            }
        }
        Ok(is_back)
    }

    pub fn is_secret(&self) -> bool {
        let before = self.boards.first().map(|board| &board.before);
        matches!(before, Some(Before::Saved(saved)) if saved.is_secret)
    }

    /// Until other programs have copied something, but not longer than `limit`. The clipboard
    /// is empty then.
    pub fn wait(&self, limit: Option<Duration>) {
        for board in &self.boards {
            match limit {
                None => board.owner.wait(),
                Some(limit) => {
                    board.owner.wait_for(limit);
                    let _ = board.owner.release();
                }
            }
        }
    }
}
