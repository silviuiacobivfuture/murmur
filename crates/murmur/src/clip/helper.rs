//! The helper that has the clipboard for one press, see `passing`.

use std::{
    fs::{File, TryLockError},
    io::Write,
    thread,
    time::{Duration, Instant},
};

use murmur_desktop::clipboard;

use super::{
    hold,
    passing::{Ask, BLIND, Say},
};
use crate::failure;

/// A key that comes while the one before has the clipboard waits for no longer.
const BEFORE: Duration = Duration::from_secs(8);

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
    let alone = alone();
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
                Err(error) => {
                    offers = true;
                    say(&Say::Failed(failure(&error)));
                }
            },
            Ask::Back { seen } => {
                match board.put_back(seen) {
                    Ok(done) => say(&Say::Back { done }),
                    Err(error) => say(&Say::Failed(failure(&error))),
                }
                drop(alone);
                return board.wait(true);
            }
            Ask::Later { after } => {
                thread::sleep(Duration::from_millis(after));
                // If it fails, the new contents stay, and the Human sees them.
                let _ = board.put_back(None);
                drop(alone);
                return board.wait(true);
            }
            Ask::Keep => {
                drop(alone);
                return board.wait(false);
            }
            Ask::End => return,
        }
    }
    // The other one ended without a word. What it offered may be on its way to a program.
    if offers {
        thread::sleep(BLIND);
        let is_back = can && board.put_back(None).is_ok();
        drop(alone);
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

/// Only one of them has the clipboard at a time, or the second would keep what the first one
/// offers. It is free again when the file is closed.
fn alone() -> Option<File> {
    let path = murmur_cli::data_folder().join("passing.lock");
    let file = File::create(path).ok()?;
    let begun = Instant::now();
    while let Err(TryLockError::WouldBlock) = file.try_lock() {
        if begun.elapsed() > BEFORE {
            return None;
        }
        thread::sleep(Duration::from_millis(20));
    }
    Some(file)
}
