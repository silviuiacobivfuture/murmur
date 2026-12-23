//! `murmur copy` and `murmur paste`: between this machine's clipboard and the
//! one that the session shares.

use std::{
    io::{BufRead, BufReader, Read, Write},
    time::SystemTime,
};

use clap::ArgMatches;
use murmur_cli::exit;
use murmur_client::Client;
use murmur_desktop::clipboard::{self, Clip, Content};
use murmur_proto::{Event, Failure, Reply, Request};
use serde::{Deserialize, Serialize};
use tokio::task::block_in_place;

use crate::{Outcome, failure, pasted, start_again};

const PAGE: u16 = 200;
const READY: &str = "ready";

pub async fn copy(matches: ArgMatches) -> Outcome {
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
    let request = match clip.content {
        Content::Text(text) => Request::CopyText { text },
        Content::Files(files) => Request::CopyFiles { files },
        Content::Image(png) => {
            let folder = tempfile::tempdir().map_err(|error| io("save the image", &error))?;
            let path = folder.path().join("clipboard-image.png");
            std::fs::write(&path, png).map_err(|error| io("save the image", &error))?;
            image = Some(folder);
            Request::CopyFiles { files: vec![path] }
        }
    };
    ask(&mut connect().await?, &request).await?;
    drop(image);
    println!("Shared with all machines in the session.");
    Ok(exit::OK)
}

pub async fn paste(_: ArgMatches) -> Outcome {
    let mut client = connect().await?;
    let content = match newest(&mut client).await? {
        Event::ClipFiles(files) => {
            let folder = murmur_cli::data_folder().join("pasted");
            let names: Vec<_> = files.iter().map(|file| pasted::name(&file.hash)).collect();
            block_in_place(|| pasted::clean(&folder, &names, SystemTime::now()));
            let mut paths = Vec::new();
            for (file, name) in files.into_iter().zip(names) {
                let folder = folder.join(name);
                let known = folder.join(&file.name);
                // Pasting twice must not leave numbered copies behind.
                if known.is_file() {
                    paths.push(known);
                    continue;
                }
                std::fs::create_dir_all(&folder).map_err(|error| io("save the file", &error))?;
                let hash = file.hash;
                match ask(&mut client, &Request::SaveFile { hash, folder }).await? {
                    Reply::Saved { path } => paths.push(path),
                    _ => return Err(unexpected()),
                }
            }
            Held::Files(paths)
        }
        Event::ClipText(text) => Held::Text(text),
        _ => return Err(unexpected()),
    };
    keep(&content)?;
    println!("The newest shared clip is on this machine's clipboard.");
    Ok(exit::OK)
}

async fn newest(client: &mut Client) -> Result<Event, Failure> {
    let mut before = None;
    loop {
        let request = Request::History {
            before,
            limit: PAGE,
        };
        let Reply::Items { items } = ask(client, &request).await? else {
            return Err(unexpected());
        };
        let Some(last) = items.last() else {
            return Err(Failure {
                code: "clipboard.nothing_shared".into(),
                message: "nothing has been shared yet".into(),
                why: "the session's clipboard history is empty".into(),
                fix: "copy something, then run `murmur copy` on any of your machines".into(),
            });
        };
        before = Some(last.timestamp);
        let is_clip = |event: &Event| matches!(event, Event::ClipText(_) | Event::ClipFiles(_));
        if let Some(item) = items.into_iter().find(|item| is_clip(&item.event)) {
            return Ok(item.event);
        }
    }
}

/// What `murmur hold` is given.
#[derive(Serialize, Deserialize)]
enum Held {
    Text(String),
    Files(Vec<std::path::PathBuf>),
}

/// On X11 the clipboard's contents disappear with the program that provided
/// them, so a helper stays behind until something else is copied.
fn keep(content: &Held) -> Result<(), Failure> {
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
        Held::Text(text) => Content::Text(text),
        Held::Files(files) => Content::Files(files),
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
