//! `murmur copy` and `murmur paste`: between this machine's clipboard and the
//! one that the session shares.

use std::{
    io::{BufRead, BufReader, Read, Write},
    time::{Duration, Instant},
};

use clap::ArgMatches;
use murmur_cli::exit;
use murmur_client::Client;
use murmur_desktop::clipboard::{self, Clip, Content};
use murmur_proto::{Failure, Pasted, Reply, Request};
use tokio::task::block_in_place;

use crate::{Outcome, companion, failure, start_again};

/// A paste that takes longer than this says when it is ready.
const LONG: Duration = Duration::from_secs(3);
const READY: &str = "ready";

pub async fn copy(matches: ArgMatches) -> Outcome {
    let add = matches.get_flag("add");
    let clip = block_in_place(|| clipboard::read(None)).map_err(|error| failure(&error))?;
    if clip.sensitive && !matches.get_flag("secret") {
        return Err(Failure {
            code: "clipboard.secret".into(),
            message: "the clipboard holds a secret, so it was not shared".into(),
            why: "a password manager marked it, and shared clips are kept in the history".into(),
            fix: "to share it anyway, run `murmur copy --secret`".into(),
        });
    }
    // Kept until the daemon has read it.
    let mut image = None;
    let files = match clip.content {
        Content::Text(_) if add => {
            return Err(Failure {
                code: "clipboard.only_files".into(),
                message: "only files and folders can be added to what was copied".into(),
                why: "the clipboard holds text now".into(),
                fix: "copy files first, or share the text with `murmur copy`".into(),
            });
        }
        Content::Text(text) => {
            ask(&mut connect().await?, &Request::CopyText { text }).await?;
            println!("Shared with your other machines.");
            return Ok(exit::OK);
        }
        Content::Files(files) => files,
        Content::Image(png) => {
            let folder = tempfile::tempdir().map_err(|error| io("save the image", &error))?;
            let path = folder.path().join("clipboard-image.png");
            std::fs::write(&path, png).map_err(|error| io("save the image", &error))?;
            image = Some(folder);
            vec![path]
        }
    };
    let mut client = connect().await?;
    if !add {
        ask(&mut client, &Request::CopyFiles { files }).await?;
        println!("Shared with your other machines.");
        return Ok(exit::OK);
    }
    let Reply::Added { files } = ask(&mut client, &Request::AddFiles { files }).await? else {
        return Err(unexpected());
    };
    drop(image);
    // Here as well, so that pasting on this machine gives all of them.
    let Reply::Pasted(all) = ask(&mut client, &Request::Paste { resume: false }).await? else {
        return Err(unexpected());
    };
    keep(&all)?;
    let count = match files {
        1 => "1 file or folder is".into(),
        files => format!("{files} files and folders are"),
    };
    println!("Added. {count} on the clipboard of your machines now.");
    if matches.get_flag("notify") {
        companion::tell("Added to the clipboard", &format!("{count} on it now."));
    }
    Ok(exit::OK)
}

pub async fn paste(matches: ArgMatches) -> Outcome {
    let mut client = connect().await?;
    if matches.get_flag("forget") {
        ask(&mut client, &Request::ForgetPaste).await?;
        println!("The interrupted paste was given up.");
        return Ok(exit::OK);
    }
    let resume = matches.get_flag("continue");
    let begun = Instant::now();
    let Reply::Pasted(content) = ask(&mut client, &Request::Paste { resume }).await? else {
        return Err(unexpected());
    };
    keep(&content)?;
    println!("What you copied last is on this machine's clipboard. Paste it as usual.");
    // Otherwise nobody would know when a long one is ready.
    if matches.get_flag("notify") && (resume || begun.elapsed() > LONG) {
        let what = match &content {
            Pasted::Text(_) => "The text".into(),
            Pasted::Files(files) => match files.as_slice() {
                [one] => one.file_name().unwrap_or_default().to_string_lossy().into(),
                files => format!("{} files and folders", files.len()),
            },
        };
        companion::tell("Ready to paste", &format!("{what} arrived completely."));
    }
    Ok(exit::OK)
}

/// On X11 the clipboard's contents disappear with the program that provided
/// them, so a helper stays behind until something else is copied.
fn keep(content: &Pasted) -> Result<(), Failure> {
    let failed = |error: std::io::Error| io("use the clipboard", &error);
    let json = serde_json::to_vec(content).map_err(|error| failed(error.into()))?;
    let mut process = start_again("hold").map_err(failed)?;
    process.stdin(std::process::Stdio::piped());
    process.stdout(std::process::Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut process, 0);
    let mut child = process.spawn().map_err(failed)?;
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
    match serde_json::from_str(&line) {
        Ok(failure) => Err(failure),
        Err(_) if line.trim() == READY => Ok(()),
        Err(_) => Err(unexpected()),
    }
}

pub async fn hold(_: ArgMatches) -> Outcome {
    let mut json = Vec::new();
    let failed = |error: std::io::Error| io("use the clipboard", &error);
    std::io::stdin().read_to_end(&mut json).map_err(failed)?;
    let content = match serde_json::from_slice(&json).map_err(|error| failed(error.into()))? {
        Pasted::Text(text) => Content::Text(text),
        Pasted::Files(files) => Content::Files(files),
    };
    let clip = Clip {
        content,
        sensitive: false,
    };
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

async fn connect() -> Result<Client, Failure> {
    let connected = Client::connect(&murmur_client::default_path()).await;
    connected.map_err(|error| error.failure())
}

async fn ask(client: &mut Client, request: &Request) -> Result<Reply, Failure> {
    client
        .request(request)
        .await
        .map_err(|error| error.failure())
}

fn unexpected() -> Failure {
    murmur_client::ClientError::Malformed.failure()
}

fn io(what: &str, error: &std::io::Error) -> Failure {
    Failure {
        code: "clipboard.io".into(),
        message: format!("murmur could not {what}"),
        why: error.to_string(),
        fix: "check the free space and permissions of your home folder".into(),
    }
}
