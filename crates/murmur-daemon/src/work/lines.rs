//! Reads whole lines of a growing file from any place, forwards and backwards,
//! within limits.

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
};

/// Longer lines are left out.
pub(super) const MAX_LINE: usize = 4 * 1024 * 1024;
/// Read for one request. Two of the longest lines fit, so that every request
/// gets on.
pub(super) const MAX_READ: u64 = 8 * 1024 * 1024;
const CHUNK: usize = 64 * 1024;
const MAX_CHUNK: usize = 1024 * 1024;

/// Where reading stopped: at the start of a line, or `inside` one that is too
/// long. Then that is its other edge, or `at` itself if that is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) at: u64,
    pub(super) inside: Option<u64>,
}

impl Place {
    pub(super) fn start_of_line(at: u64) -> Self {
        Self { at, inside: None }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Without its end.
    Line {
        start: u64,
        end: u64,
        bytes: Vec<u8>,
    },
    TooLong {
        start: u64,
        end: u64,
    },
    /// The limit is reached. The next request goes on here.
    Paused(Place),
    /// There is nothing more. Forwards, this is where more will appear.
    End(Place),
}

/// A file as long as it was when it was opened.
pub(super) struct Source {
    file: File,
    pub(super) size: u64,
    left: u64,
}

impl Source {
    pub(super) fn new(file: File) -> io::Result<Self> {
        let size = file.metadata()?.len();
        Ok(Self {
            file,
            size,
            left: MAX_READ,
        })
    }

    /// Fails if the file became shorter.
    pub(super) fn read(&mut self, at: u64, length: usize) -> io::Result<Vec<u8>> {
        let mut bytes = vec![0; length];
        self.file.seek(SeekFrom::Start(at))?;
        self.file.read_exact(&mut bytes)?;
        self.left = self.left.saturating_sub(length as u64);
        Ok(bytes)
    }

    /// Whether a line begins here.
    pub(super) fn is_start(&mut self, at: u64) -> io::Result<bool> {
        Ok(at == 0 || at <= self.size && self.read(at - 1, 1)? == b"\n")
    }

    /// How much to read next, larger for longer lines.
    fn step(&self, have: usize, available: u64) -> usize {
        let wanted = have.clamp(CHUNK, MAX_CHUNK) as u64;
        wanted.min(available).min(self.left) as usize
    }
}

/// Lines from newest to oldest.
pub(super) struct Backwards {
    /// What was read of the current line and before it. Begins at `start`.
    buffer: Vec<u8>,
    start: u64,
    /// After the end of the current line.
    end: u64,
    /// Behind this, `buffer` has no more ends of lines.
    unsearched: usize,
    /// Leaving out a line that ends here, or an unfinished one.
    skipping: Option<Option<u64>>,
}

impl Backwards {
    pub(super) fn from(place: Place) -> Self {
        let Place { at, inside } = place;
        Self::new(at, inside.map(Some))
    }

    /// From the last complete line on. Claude Code may be writing the next one.
    pub(super) fn newest(source: &Source) -> Self {
        Self::new(source.size, Some(None))
    }

    fn new(at: u64, skipping: Option<Option<u64>>) -> Self {
        Self {
            buffer: Vec::new(),
            start: at,
            end: at,
            unsearched: 0,
            skipping,
        }
    }

    /// After the last line that was given, once that is known.
    pub(super) fn position(&self) -> Place {
        Place {
            at: self.end,
            inside: self.skipping.map(|end| end.unwrap_or(self.end)),
        }
    }

    /// Finds the last complete line without giving it.
    pub(super) fn settle(&mut self, source: &mut Source) -> io::Result<()> {
        while self.skipping == Some(None) && self.start > 0 && source.left > 0 {
            self.skip(source)?;
        }
        if self.start == 0 && self.skipping == Some(None) {
            self.skipping = None;
        }
        Ok(())
    }

    /// Looks for the end of the line before the one being left out.
    fn skip(&mut self, source: &mut Source) -> io::Result<()> {
        let length = source.step(MAX_CHUNK, self.start);
        self.start -= length as u64;
        self.buffer = source.read(self.start, length)?;
        match last_end(&self.buffer) {
            Some(at) => {
                self.buffer.truncate(at + 1);
                self.unsearched = at;
                self.end = self.start + at as u64 + 1;
            }
            None => {
                self.buffer.clear();
                self.unsearched = 0;
                self.end = self.start;
                return Ok(());
            }
        }
        if self.skipping == Some(None) {
            self.skipping = None;
        }
        Ok(())
    }

    pub(super) fn next(&mut self, source: &mut Source) -> io::Result<Step> {
        self.settle(source)?;
        loop {
            if let Some(Some(end)) = self.skipping {
                let is_found = !self.buffer.is_empty() || self.start == 0;
                if is_found {
                    self.skipping = None;
                    let start = self.end;
                    return Ok(Step::TooLong { start, end });
                }
                if source.left == 0 {
                    return Ok(Step::Paused(self.position()));
                }
                self.skip(source)?;
                continue;
            }
            if self.skipping.is_some() {
                return Ok(Step::Paused(self.position()));
            }
            if let Some(at) = last_end(&self.buffer[..self.unsearched]) {
                let bytes = self.buffer.split_off(at + 1);
                self.unsearched = at;
                return Ok(self.line(bytes));
            }
            self.unsearched = 0;
            if self.start == 0 {
                if self.buffer.is_empty() {
                    return Ok(Step::End(Place::start_of_line(0)));
                }
                let bytes = std::mem::take(&mut self.buffer);
                return Ok(self.line(bytes));
            }
            if self.buffer.len() > MAX_LINE {
                self.buffer.clear();
                self.skipping = Some(Some(self.end));
                self.end = self.start;
                continue;
            }
            if source.left == 0 {
                return Ok(Step::Paused(self.position()));
            }
            let length = source.step(self.buffer.len(), self.start);
            self.start -= length as u64;
            let mut read = source.read(self.start, length)?;
            // The very last byte is the end of the current line itself.
            self.unsearched = match self.buffer.is_empty() {
                true => length - 1,
                false => length,
            };
            read.append(&mut self.buffer);
            self.buffer = read;
        }
    }

    fn line(&mut self, mut bytes: Vec<u8>) -> Step {
        let end = self.end;
        let start = end - bytes.len() as u64;
        self.end = start;
        if bytes.len() > MAX_LINE {
            return Step::TooLong { start, end };
        }
        if bytes.last() == Some(&b'\n') {
            bytes.pop();
        }
        Step::Line { start, end, bytes }
    }
}

/// Lines from a place on.
pub(super) struct Forwards {
    buffer: Vec<u8>,
    /// How much of `buffer` was given already. The rest begins at `start`.
    given: usize,
    start: u64,
    /// Before this, the rest has no more ends of lines.
    searched: usize,
    /// Leaving out a line that began here.
    skipping: Option<u64>,
}

impl Forwards {
    pub(super) fn from(place: Place) -> Self {
        Self {
            buffer: Vec::new(),
            given: 0,
            start: place.at,
            searched: 0,
            skipping: place.inside,
        }
    }

    /// After the last line that was given.
    pub(super) fn position(&self) -> Place {
        Place {
            at: self.start,
            inside: self.skipping,
        }
    }

    pub(super) fn next(&mut self, source: &mut Source) -> io::Result<Step> {
        loop {
            let ending = self.buffer[self.searched..]
                .iter()
                .position(|byte| *byte == b'\n');
            if let Some(at) = ending {
                let after = self.searched + at + 1;
                let mut bytes = self.buffer[self.given..after].to_vec();
                (self.given, self.searched) = (after, after);
                let from = self.start;
                self.start += bytes.len() as u64;
                let end = self.start;
                match self.skipping.take() {
                    // The start is not known, and it was counted before.
                    Some(start) if start >= from => continue,
                    Some(start) => return Ok(Step::TooLong { start, end }),
                    None if bytes.len() > MAX_LINE => {
                        return Ok(Step::TooLong { start: from, end });
                    }
                    None => {}
                }
                bytes.pop();
                return Ok(Step::Line {
                    start: from,
                    end,
                    bytes,
                });
            }
            self.buffer.drain(..self.given);
            self.given = 0;
            if self.skipping.is_none() && self.buffer.len() > MAX_LINE {
                self.skipping = Some(self.start);
            }
            if self.skipping.is_some() {
                self.start += self.buffer.len() as u64;
                self.buffer.clear();
            }
            self.searched = self.buffer.len();
            let at = self.start + self.buffer.len() as u64;
            if at >= source.size {
                return Ok(Step::End(self.position()));
            }
            if source.left == 0 {
                return Ok(Step::Paused(self.position()));
            }
            let length = source.step(self.buffer.len(), source.size - at);
            self.buffer.extend(source.read(at, length)?);
        }
    }
}

fn last_end(bytes: &[u8]) -> Option<usize> {
    bytes.iter().rposition(|byte| *byte == b'\n')
}

#[cfg(test)]
#[path = "lines_tests.rs"]
mod tests;
