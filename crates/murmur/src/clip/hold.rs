//! The helper that keeps what was pasted on the clipboard of the system.

use std::{
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{ChildStdout, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use clap::ArgMatches;
use murmur_cli::exit;
use murmur_desktop::clipboard::{self, Clip, Content};
use murmur_proto::{Failure, Pasted};
use tokio::task::block_in_place;

use super::{io, unexpected};
use crate::{Outcome, failure, start_again};

const READY: &str = "ready";
/// Instead, if it then says each time that a program reads.
const READY_TELLS: &str = "ready, tells";
/// The options of the helper.
pub(crate) const MARKED: &str = "marked";
pub(crate) const AS_PICTURE: &str = "picture";
pub(crate) const READS: &str = "reads";

/// How long a program may take to read after its key was pressed.
const READING: Duration = Duration::from_secs(3);
/// It asks more than once: first for what there is, then for that.
const QUIET: Duration = Duration::from_millis(200);
/// Where nobody can tell whether it was read.
const BLIND: Duration = Duration::from_millis(800);

/// On X11 the clipboard's contents disappear with the program that provided
/// them, so a helper stays behind until something else is copied. `how`: its
/// options, such as `MARKED` to also take the place of what is marked.
pub(super) fn keep(content: &Pasted, how: &[&str]) -> Result<(), Failure> {
    start(content, how).map(|_| ())
}

/// As `keep`, and then says when a program has read it.
pub(super) fn keep_watched(content: &Pasted, how: &[&str]) -> Result<Watched, Failure> {
    let (ready, output) = start(content, &[how, &[READS]].concat())?;
    let Some(output) = output.filter(|_| ready == READY_TELLS) else {
        return Ok(Watched(None));
    };
    let (send, reads) = mpsc::channel();
    thread::spawn(move || {
        for _ in output.lines().map_while(Result::ok) {
            if send.send(Instant::now()).is_err() {
                return;
            }
        }
    });
    Ok(Watched(Some(reads)))
}

/// When programs read what is on the clipboard. `None` if the system does not tell.
pub(super) struct Watched(Option<Receiver<Instant>>);

impl Watched {
    /// Waits until a program has read all that it wants after `pressed`. Returns whether one
    /// did, as far as that is known.
    pub(super) fn is_read(&self, pressed: Instant) -> bool {
        let Some(reads) = &self.0 else {
            thread::sleep(BLIND);
            return true;
        };
        loop {
            let left = READING.saturating_sub(pressed.elapsed());
            match reads.recv_timeout(left) {
                // A clipboard manager reads at once, before the key.
                Ok(at) if at < pressed => {}
                Ok(_) => break,
                Err(_) => return false,
            }
        }
        while pressed.elapsed() < READING {
            match reads.recv_timeout(QUIET) {
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => break,
                // Something else was copied, and the helper ended.
                Err(RecvTimeoutError::Disconnected) => return false,
            }
        }
        true
    }
}

type Output = BufReader<ChildStdout>;

fn start(content: &Pasted, how: &[&str]) -> Result<(String, Option<Output>), Failure> {
    let failed = |error: std::io::Error| io("use the clipboard", &error);
    let json = serde_json::to_vec(content).map_err(|error| failed(error.into()))?;
    let mut process = start_again("hold").map_err(failed)?;
    process.args(how.iter().map(|option| format!("--{option}")));
    process.stdin(Stdio::piped());
    process.stdout(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut process, 0);
    let mut child = process.spawn().map_err(failed)?;
    if let Some(mut input) = child.stdin.take() {
        input.write_all(&json).map_err(failed)?;
    }
    // Its first line says whether it worked. It then stays, so do not wait for
    // the end of its output.
    let mut line = String::new();
    let mut output = child.stdout.take().map(BufReader::new);
    if let Some(output) = &mut output {
        output.read_line(&mut line).map_err(failed)?;
    }
    let line = line.trim();
    match serde_json::from_str(line) {
        Ok(failure) => Err(failure),
        Err(_) if [READY, READY_TELLS].contains(&line) => Ok((line.into(), output)),
        Err(_) => Err(unexpected()),
    }
}

fn picture(matches: &ArgMatches, files: &[PathBuf]) -> Option<Vec<u8>> {
    let file = files.first().filter(|_| matches.get_flag(AS_PICTURE))?;
    let size = std::fs::metadata(file).ok()?.len();
    let fits = usize::try_from(size).is_ok_and(|size| size <= clipboard::MAX_BYTES);
    std::fs::read(file).ok().filter(|_| fits)
}

/// The helper itself.
pub async fn run(matches: ArgMatches) -> Outcome {
    let mut json = Vec::new();
    let failed = |error: std::io::Error| io("use the clipboard", &error);
    std::io::stdin().read_to_end(&mut json).map_err(failed)?;
    let content = match serde_json::from_slice(&json).map_err(|error| failed(error.into()))? {
        Pasted::Text(text) => Content::Text(text),
        Pasted::Both { text, files } => Content::Both { text, files },
        Pasted::Files(files) => match picture(&matches, &files) {
            Some(png) => Content::Image(png),
            None => Content::Files(files),
        },
    };
    let clip = Clip {
        content,
        sensitive: false,
    };
    block_in_place(|| {
        let written = clipboard::Clipboard::new(None).and_then(|mut board| {
            if matches.get_flag(MARKED) {
                board.also_marked();
            }
            let reads = matches.get_flag(READS).then(|| board.reads()).flatten();
            board.write(clip)?;
            Ok((board, reads))
        });
        match written {
            Ok((board, reads)) => {
                println!("{}", if reads.is_some() { READY_TELLS } else { READY });
                if let Some(reads) = reads {
                    thread::spawn(move || tell(&reads));
                }
                board.wait();
            }
            Err(error) => {
                let failure = failure(&error);
                println!("{}", serde_json::to_string(&failure).unwrap_or_default());
            }
        }
    });
    Ok(exit::OK)
}

/// One line for each time, as long as somebody listens.
fn tell(reads: &Receiver<()>) {
    let mut output = std::io::stdout();
    while reads.recv().is_ok() {
        if writeln!(output, "read")
            .and_then(|()| output.flush())
            .is_err()
        {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_read_after_the_key_counts() {
        let (send, reads) = mpsc::channel();
        let watched = Watched(Some(reads));
        let early = Instant::now();
        send.send(early).unwrap();
        let pressed = early + Duration::from_millis(1);
        send.send(pressed).unwrap();
        assert!(watched.is_read(pressed));
        // The helper has ended.
        send.send(early).unwrap();
        drop(send);
        assert!(!watched.is_read(pressed));
    }
}
