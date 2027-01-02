//! The clipboard of the Human is used for one press, and has the same as before after it. A
//! helper does this, which keeps what was there. So nothing is lost if this program ends.

use std::{
    io::{BufRead, BufReader, Write},
    process::ChildStdin,
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use murmur_desktop::{
    clipboard,
    press::{Act, Focus, Kind},
};
use murmur_proto::{Failure, Pasted};
use serde::{Deserialize, Serialize};

use super::{
    hold::{self, PASSING},
    io, unexpected,
};
use crate::failure;

/// How long a program may take to read after its key was pressed.
const READING: Duration = Duration::from_secs(3);
/// It asks more than once: first for what there is, then for that.
const QUIET: Duration = Duration::from_millis(200);
/// A program that reads once more after this gets what was there before.
const LATE: Duration = Duration::from_millis(700);
/// Where nobody can tell whether it was read.
const BLIND: Duration = Duration::from_millis(800);
/// The helper needs no longer for anything.
const PATIENCE: Duration = Duration::from_secs(15);

/// What the helper is asked, a line each.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Ask {
    Begin {
        /// The window of the program whose reading counts.
        window: u64,
        and_marked: bool,
    },
    Offer {
        content: Pasted,
        as_picture: bool,
    },
    /// Puts back what was there. `seen`: in the place of this copy of another program.
    Back {
        seen: Option<u64>,
    },
    /// What is offered stays.
    Keep,
    /// Nothing was offered, or another program has the clipboard.
    End,
}

/// What it answers, a line each.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Say {
    /// Whether it can be put back. If that should work and did not, why.
    Saved {
        can: bool,
        why: Option<Failure>,
    },
    /// Whether it tells when a program reads.
    Ready {
        tells: bool,
    },
    Read,
    /// Whether it was put back. Something else may be there by now.
    Back {
        done: bool,
    },
    Failed(Failure),
}

/// What became of the clipboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum After {
    /// It has the same as before, or something newer that murmur did not put there.
    Same,
    /// It has the new contents, and this says why.
    New(String),
    /// The same, since the program in front did not read it after its keys were pressed.
    Unread { program: String, keys: String },
    /// It has the new contents, as on every system where murmur cannot do better yet.
    Usual,
}

impl After {
    /// For the notice: one more sentence if there is something to say.
    pub(super) fn add_to(&self, body: &mut String) {
        match self {
            Self::New(why) => {
                body.push(' ');
                body.push_str(why);
            }
            Self::Unread { program, .. } => {
                let why = format!(" {program} did not ask for it, so it stays on your clipboard.");
                body.push_str(&why);
            }
            Self::Same | Self::Usual => {}
        }
    }

    pub(super) fn log(&self, keys: &mut String) {
        keys.push_str(match self {
            Self::Same => ", then the clipboard was as before",
            Self::New(_) | Self::Unread { .. } => ", and the clipboard has it now",
            Self::Usual => "",
        });
    }
}

pub(super) struct Passing {
    input: ChildStdin,
    said: Receiver<Say>,
    reads: Receiver<Instant>,
    /// Whether it tells when a program reads. Known after an offer.
    tells: bool,
    program: String,
    /// What murmur presses there.
    keys: String,
    reads_late: bool,
}

impl Passing {
    /// Begins to keep what is on the clipboard now.
    pub(super) fn begin(focus: &Focus) -> Result<Self, Failure> {
        let mut child = hold::helper(&[PASSING])?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(unexpected());
        };
        let (say, said) = mpsc::channel();
        let (read, reads) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let sent = match serde_json::from_str(&line) {
                    Ok(Say::Read) => read.send(Instant::now()).is_ok(),
                    Ok(other) => say.send(other).is_ok(),
                    Err(_) => true,
                };
                if !sent {
                    return;
                }
            }
        });
        let mut passing = Self {
            input,
            said,
            reads,
            tells: false,
            program: focus.program.clone(),
            keys: focus.keys(Act::Paste),
            reads_late: focus.kind == Kind::Remote,
        };
        passing.ask(&Ask::Begin {
            window: focus.window(),
            and_marked: focus.kind.pastes_marked(),
        })?;
        Ok(passing)
    }

    fn ask(&mut self, ask: &Ask) -> Result<(), Failure> {
        let failed = |error: std::io::Error| io("use the clipboard", &error);
        let mut line = serde_json::to_vec(ask).map_err(|error| failed(error.into()))?;
        line.push(b'\n');
        self.input.write_all(&line).map_err(failed)?;
        self.input.flush().map_err(failed)
    }

    fn answer(&self) -> Result<Say, Failure> {
        match self.said.recv_timeout(PATIENCE) {
            Ok(Say::Failed(failure)) => Err(failure),
            Ok(say) => Ok(say),
            Err(_) => Err(unexpected()),
        }
    }

    /// Waits until it is kept. Returns what is to be said if it cannot be put back.
    pub(super) fn saved(&self) -> Result<Option<After>, Failure> {
        let Say::Saved { can, why } = self.answer()? else {
            return Err(unexpected());
        };
        Ok(match why {
            _ if can => None,
            None => Some(After::Usual),
            Some(why) => Some(After::New(format!(
                "murmur could not keep what was on your clipboard before: {}.",
                why.message
            ))),
        })
    }

    pub(super) fn offer(&mut self, content: &Pasted, as_picture: bool) -> Result<(), Failure> {
        self.ask(&Ask::Offer {
            content: content.clone(),
            as_picture,
        })?;
        match self.answer()? {
            Say::Ready { tells } => self.tells = tells,
            _ => return Err(unexpected()),
        }
        Ok(())
    }

    /// Waits until the program has read all that it wants after `pressed`. Returns whether it
    /// did, as far as that is known.
    pub(super) fn is_read(&self, pressed: Instant) -> bool {
        if !self.tells {
            thread::sleep(BLIND);
            return true;
        }
        is_read(&self.reads, pressed, QUIET)
    }

    /// After the last press: waits until the program has read, and puts back what was there.
    pub(super) fn finish(self, pressed: Instant, saved: Option<After>) -> After {
        let program = &self.program;
        let new = if let Some(after) = saved {
            after
        } else if self.reads_late {
            let why = format!("It stays on your clipboard, since {program} can read it later.");
            After::New(why)
        } else if self.tells && !is_read(&self.reads, pressed, LATE) {
            After::Unread {
                program: program.clone(),
                keys: self.keys.clone(),
            }
        } else {
            return self.back(None);
        };
        self.keep();
        new
    }

    /// Puts back what was there before. `seen`: in the place of this copy.
    pub(super) fn back(mut self, seen: Option<u64>) -> After {
        let asked = self.ask(&Ask::Back { seen });
        match asked.and_then(|()| self.answer()) {
            // Else somebody copied something meanwhile, which wins.
            Ok(Say::Back { .. }) => After::Same,
            Ok(_) => After::New(unexpected().message),
            Err(failure) => After::New(format!(
                "murmur could not put back what was on your clipboard before: {}.",
                failure.message
            )),
        }
    }

    /// The Human still has to paste it.
    pub(super) fn keep(mut self) {
        let _ = self.ask(&Ask::Keep);
    }

    pub(super) fn end(mut self) {
        let _ = self.ask(&Ask::End);
    }
}

fn is_read(reads: &Receiver<Instant>, pressed: Instant, quiet: Duration) -> bool {
    loop {
        let left = READING.saturating_sub(pressed.elapsed());
        match reads.recv_timeout(left) {
            // Before the key, it was not for the paste.
            Ok(at) if at < pressed => {}
            Ok(_) => break,
            Err(_) => return false,
        }
    }
    loop {
        match reads.recv_timeout(quiet) {
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => return true,
            // Something else was copied, and the helper ended.
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
}

/// The helper itself.
pub(super) fn serve() {
    let asks = std::io::stdin().lines().map_while(Result::ok);
    let mut asks = asks.filter_map(|line| serde_json::from_str(&line).ok());
    let Some(Ask::Begin { window, and_marked }) = asks.next() else {
        return;
    };
    let mut board = match clipboard::Passing::new(None, and_marked) {
        Ok(board) => board,
        Err(error) => return say(&Say::Failed(failure(&error))),
    };
    let saved = board.save();
    let can = matches!(saved, Ok(true));
    let why = saved.as_ref().err().map(failure);
    say(&Say::Saved { can, why });
    let reads = board.reads(Some(window));
    let tells = reads.is_some();
    if let Some(reads) = reads {
        thread::spawn(move || {
            while reads.recv().is_ok() {
                say(&Say::Read);
            }
        });
    }
    let mut offers = false;
    for ask in asks {
        match ask {
            Ask::Begin { .. } => {}
            Ask::Offer {
                content,
                as_picture,
            } => match board.offer(hold::clip(content, as_picture)) {
                Ok(()) => {
                    offers = true;
                    say(&Say::Ready { tells });
                }
                Err(error) => say(&Say::Failed(failure(&error))),
            },
            Ask::Back { seen } => {
                match board.put_back(seen) {
                    Ok(done) => say(&Say::Back { done }),
                    Err(error) => say(&Say::Failed(failure(&error))),
                }
                return board.wait(true);
            }
            Ask::Keep => return board.wait(false),
            Ask::End => return,
        }
    }
    // The other one ended without a word. What it offered may be on its way to a program.
    if offers {
        thread::sleep(BLIND);
        let is_back = can && board.put_back(None).is_ok();
        board.wait(is_back);
    }
}

/// Nobody may listen any more.
fn say(say: &Say) {
    let mut line = serde_json::to_vec(say).unwrap_or_default();
    line.push(b'\n');
    let mut output = std::io::stdout().lock();
    let _ = output.write_all(&line).and_then(|()| output.flush());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_read_after_the_key_counts() {
        let (send, reads) = mpsc::channel();
        let quiet = Duration::from_millis(1);
        let early = Instant::now();
        send.send(early).unwrap();
        let pressed = early + Duration::from_millis(1);
        send.send(pressed).unwrap();
        assert!(is_read(&reads, pressed, quiet));
        // The helper has ended.
        send.send(early).unwrap();
        drop(send);
        assert!(!is_read(&reads, pressed, quiet));
    }

    #[test]
    fn both_sides_speak_the_same_words() {
        for ask in [
            Ask::Begin {
                window: 7,
                and_marked: true,
            },
            Ask::Back { seen: None },
            Ask::Keep,
        ] {
            let line = serde_json::to_string(&ask).unwrap();
            assert!(!line.contains('\n'));
            let back: Ask = serde_json::from_str(&line).unwrap();
            assert_eq!(serde_json::to_string(&back).unwrap(), line);
        }
        // A text with several lines stays one line here.
        let offer = Ask::Offer {
            content: Pasted::Text("a\nb".into()),
            as_picture: false,
        };
        assert!(!serde_json::to_string(&offer).unwrap().contains('\n'));
        let said = Say::Ready { tells: true };
        let line = serde_json::to_string(&said).unwrap();
        assert_eq!(serde_json::from_str::<Say>(&line).unwrap(), said);
    }

    #[test]
    fn a_notice_says_only_what_changed() {
        let body = |after: After| {
            let mut body = String::from("Done.");
            after.add_to(&mut body);
            body
        };
        assert_eq!(body(After::Same), "Done.");
        assert_eq!(body(After::Usual), "Done.");
        assert_eq!(body(After::New("It stays.".into())), "Done. It stays.");
    }
}
