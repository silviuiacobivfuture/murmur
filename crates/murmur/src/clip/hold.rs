//! The helper that keeps what was pasted on the clipboard of the system.

use std::{
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, Stdio},
};

use clap::ArgMatches;
use murmur_cli::exit;
use murmur_desktop::clipboard::{self, Clip, Content};
use murmur_proto::{Failure, Pasted};
use tokio::task::block_in_place;

use super::{io, passing, unexpected};
use crate::{Outcome, failure, start_again};

const READY: &str = "ready";
/// The options of the helper.
pub(crate) const AS_PICTURE: &str = "picture";
/// It gets one line after the other then, and not only one thing.
pub(crate) const PASSING: &str = "passing";

/// On X11 the clipboard's contents disappear with the program that provided
/// them, so a helper stays behind until something else is copied. `how`: its
/// options.
pub(super) fn keep(content: &Pasted, how: &[&str]) -> Result<(), Failure> {
    let failed = |error: std::io::Error| io("use the clipboard", &error);
    let json = serde_json::to_vec(content).map_err(|error| failed(error.into()))?;
    let mut child = helper(how)?;
    if let Some(mut input) = child.stdin.take() {
        input.write_all(&json).map_err(failed)?;
    }
    // Its first line says whether it worked. It then stays, so do not wait for
    // the end of its output.
    let mut line = String::new();
    if let Some(output) = child.stdout.take() {
        BufReader::new(output)
            .read_line(&mut line)
            .map_err(failed)?;
    }
    match serde_json::from_str(line.trim()) {
        Ok(failure) => Err(failure),
        Err(_) if line.trim() == READY => Ok(()),
        Err(_) => Err(unexpected()),
    }
}

/// It stays when this program ends, also if the Human stops it with Ctrl+C.
pub(super) fn helper(how: &[&str]) -> Result<Child, Failure> {
    let failed = |error: std::io::Error| io("use the clipboard", &error);
    let mut process = start_again("hold").map_err(failed)?;
    process.args(how.iter().map(|option| format!("--{option}")));
    process.stdin(Stdio::piped());
    process.stdout(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut process, 0);
    process.spawn().map_err(failed)
}

fn picture(files: &[PathBuf]) -> Option<Vec<u8>> {
    let file = files.first()?;
    let size = std::fs::metadata(file).ok()?.len();
    let fits = usize::try_from(size).is_ok_and(|size| size <= clipboard::MAX_BYTES);
    std::fs::read(file).ok().filter(|_| fits)
}

pub(super) fn clip(content: Pasted, as_picture: bool) -> Clip {
    let content = match content {
        Pasted::Text(text) => Content::Text(text),
        Pasted::Both { text, files } => Content::Both { text, files },
        Pasted::Files(files) => match picture(&files).filter(|_| as_picture) {
            Some(png) => Content::Image(png),
            None => Content::Files(files),
        },
    };
    Clip {
        content,
        sensitive: false,
    }
}

/// The helper itself.
pub async fn run(matches: ArgMatches) -> Outcome {
    if matches.get_flag(PASSING) {
        block_in_place(passing::serve);
        return Ok(exit::OK);
    }
    let mut json = Vec::new();
    let failed = |error: std::io::Error| io("use the clipboard", &error);
    std::io::stdin().read_to_end(&mut json).map_err(failed)?;
    let content = serde_json::from_slice(&json).map_err(|error| failed(error.into()))?;
    let clip = clip(content, matches.get_flag(AS_PICTURE));
    block_in_place(|| {
        let written = clipboard::Clipboard::new(None).and_then(|mut board| {
            board.write(clip)?;
            Ok(board)
        });
        match written {
            Ok(board) => {
                println!("{READY}");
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
