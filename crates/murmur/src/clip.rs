//! `murmur copy` and `murmur paste`: between this machine's clipboard and the
//! one that the room shares.

use std::{
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
};

mod here;
mod one_press;

use clap::ArgMatches;
use murmur_cli::exit;
use murmur_client::Client;
use murmur_desktop::{
    clipboard::{self, Clip, Content, Source},
    press::Unpressed,
};
use murmur_proto::{ClipboardUse, Failure, LogAsk, Pasted, Reply, Request, Status};
use tokio::task::block_in_place;

use crate::{Outcome, companion, failure, start_again};

use one_press::What;
pub(crate) use one_press::watch;

const READY: &str = "ready";
/// For the helper that keeps the clipboard.
pub(crate) const MARKED: &str = "marked";
pub(crate) const AS_PICTURE: &str = "picture";
/// The name of a copied picture while it travels as a file.
const PICTURE: &str = "clipboard-image.png";

pub async fn copy(matches: ArgMatches) -> Outcome {
    let act = if matches.get_flag("add") {
        "add"
    } else {
        "copy"
    };
    let Some(_turn) = one_press::turn(act, &matches) else {
        return Ok(exit::OK);
    };
    let (mut used, mut source) = (ClipboardUse::of(act), Source::Copied);
    let outcome = copy_now(&matches, &mut used, &mut source).await;
    // Another question after a program that did not answer would only take longer.
    let is_silent = matches!(&outcome, Err(why) if why.code == "clipboard.timeout");
    let (through, offered) = match is_silent {
        true => ("", Vec::new()),
        false => block_in_place(|| clipboard::offered(None, source)),
    };
    note(ClipboardUse {
        through: through.into(),
        offered,
        failure: outcome.as_ref().err().cloned(),
        ..used
    })
    .await;
    outcome
}

/// For the log, which also agents read if the Human asks them why a copy did not work. What
/// was copied is never in it.
async fn note(used: ClipboardUse) {
    if let Ok(mut client) = connect().await {
        let _ = ask(&mut client, &Request::Log(LogAsk::Clipboard(used))).await;
    }
}

/// `used` says what was on the clipboard, also if it could not be shared.
async fn copy_now(matches: &ArgMatches, used: &mut ClipboardUse, source: &mut Source) -> Outcome {
    let add = matches.get_flag("add");
    let notify = matches.get_flag("notify");
    let read = block_in_place(|| match notify {
        true => one_press::gather(add),
        false => clipboard::read(None).map(one_press::Found::plain),
    });
    let taken = read.map_err(|error| failure(&error))?;
    let clip = taken.clip;
    (*source, used.keys) = (taken.source, taken.keys);
    used.found = match &clip.content {
        Content::Text(text) => characters(text),
        Content::Files(files) => counted(files),
        Content::Image(_) => "1 picture".into(),
    };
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
            let what = characters(&text);
            let mut client = connect().await?;
            ask(&mut client, &Request::CopyText { text }).await?;
            return shared(&what, notify, taken.why).await;
        }
        Content::Files(files) => files,
        Content::Image(png) => {
            let folder = tempfile::tempdir().map_err(|error| io("save the image", &error))?;
            let path = folder.path().join(PICTURE);
            std::fs::write(&path, png).map_err(|error| io("save the image", &error))?;
            image = Some(folder);
            vec![path]
        }
    };
    let what = match &image {
        Some(_) => "1 picture".into(),
        None => counted(&files),
    };
    let mut client = connect().await?;
    if !add {
        ask(&mut client, &Request::CopyFiles { files }).await?;
        return shared(&what, notify, taken.why).await;
    }
    let Reply::Added { files } = ask(&mut client, &Request::AddFiles { files }).await? else {
        return Err(unexpected());
    };
    drop(image);
    // Here as well, so that pasting on this machine gives all of them.
    let Reply::Pasted { content: all, .. } =
        ask(&mut client, &Request::Paste { resume: false }).await?
    else {
        return Err(unexpected());
    };
    keep(&all, &[])?;
    let count = match files {
        1 => "1 file or folder is".into(),
        files => format!("{files} files and folders are"),
    };
    println!("Added. {count} on the clipboard of your machines now.");
    if notify {
        let title = format!("Added: {what}");
        companion::tell_if_wanted(&title, |_| format!("{count} on the clipboard now.")).await;
    }
    Ok(exit::OK)
}

pub async fn paste(matches: ArgMatches) -> Outcome {
    let Some(_turn) = one_press::turn("paste", &matches) else {
        return Ok(exit::OK);
    };
    let mut used = ClipboardUse::of("paste");
    let outcome = paste_now(&matches, &mut used).await;
    if !matches.get_flag("forget") {
        note(ClipboardUse {
            failure: outcome.as_ref().err().cloned(),
            ..used
        })
        .await;
    }
    outcome
}

async fn paste_now(matches: &ArgMatches, used: &mut ClipboardUse) -> Outcome {
    let mut client = connect().await?;
    if matches.get_flag("forget") {
        ask(&mut client, &Request::ForgetPaste).await?;
        println!("The interrupted paste was given up.");
        return Ok(exit::OK);
    }
    let notify = matches.get_flag("notify");
    // Before the files are fetched, which can take long. The Human may go on meanwhile.
    let aim = (notify && !matches.get_flag("save")).then(|| block_in_place(one_press::aim));
    let resume = matches.get_flag("continue");
    let Reply::Pasted { content, from, at } = ask(&mut client, &Request::Paste { resume }).await?
    else {
        return Err(unexpected());
    };
    used.found = match &content {
        Pasted::Text(text) => characters(text),
        Pasted::Files(files) => counted(files),
    };
    if matches.get_flag("here") {
        block_in_place(|| here::run(&content, &here::current()?))?;
        return Ok(exit::OK);
    }
    if matches.get_flag("save") {
        let folder = here::downloads()?;
        block_in_place(|| here::run(&content, &folder))?;
        if matches.get_flag("show") {
            // The files are saved, whether or not the folder can be shown.
            let _ = block_in_place(|| murmur_client::browser::open(folder.as_os_str()));
        }
        if notify {
            let title = format!("Saved: {}", used.found);
            companion::tell_if_wanted(&title, |_| format!("In {}.", folder.display())).await;
        }
        return Ok(exit::OK);
    }
    let what = aim.as_ref().map(|aim| one_press::what(aim, &content));
    let mut how = Vec::new();
    if aim.as_ref().is_some_and(one_press::wants_marked) {
        how.push(MARKED);
    }
    if what == Some(What::Picture) {
        how.push(AS_PICTURE);
        used.found = "1 picture".into();
    }
    keep(&content, &how)?;
    println!("What you copied last is on this machine's clipboard. Paste it as usual.");
    if let (Some(aim), Some(what)) = (aim, what) {
        let about = format!("{} {}", used.found, one_press::origin(from.as_ref(), at));
        let told = block_in_place(|| one_press::paste(aim, what, &about));
        used.keys = told.keys;
        match told.offers {
            true => companion::offer_files(&told.title, &told.body).await,
            false => companion::tell_if_wanted(&told.title, |_| told.body.clone()).await,
        }
    }
    Ok(exit::OK)
}

/// What a text is called in a notice, which never shows the text itself.
fn characters(text: &str) -> String {
    match text.chars().count() {
        1 => "text, 1 character".into(),
        count => format!("text, {count} characters"),
    }
}

fn counted(files: &[PathBuf]) -> String {
    let folders = files.iter().filter(|path| path.is_dir()).count();
    let named = |count, one: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {one}s")),
    };
    let both = [
        named(files.len() - folders, "file"),
        named(folders, "folder"),
    ];
    both.into_iter().flatten().collect::<Vec<_>>().join(" and ")
}

/// `why`: what was marked could not be copied, so this is older.
async fn shared(what: &str, notify: bool, why: Option<Unpressed>) -> Outcome {
    println!("Shared with your other machines: {what}.");
    if notify {
        let body = |status: Option<&Status>| match &why {
            Some(why) => format!("This is what you copied before. {why}"),
            None => whereto(status),
        };
        companion::tell_if_wanted(&format!("Shared: {what}"), body).await;
    }
    Ok(exit::OK)
}

fn whereto(status: Option<&Status>) -> String {
    let Some(status) = status else {
        return String::new();
    };
    let mut others = status.machines.iter().filter(|machine| !machine.is_this);
    if others.any(|machine| machine.online) {
        "On your other machine, press its keys for paste.".into()
    } else {
        "No other machine is online now. They get it when they are back.".into()
    }
}

/// On X11 the clipboard's contents disappear with the program that provided
/// them, so a helper stays behind until something else is copied. `how`: its
/// options, such as `MARKED` to also take the place of what is marked.
fn keep(content: &Pasted, how: &[&str]) -> Result<(), Failure> {
    let failed = |error: std::io::Error| io("use the clipboard", &error);
    let json = serde_json::to_vec(content).map_err(|error| failed(error.into()))?;
    let mut process = start_again("hold").map_err(failed)?;
    process.args(how.iter().map(|option| format!("--{option}")));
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

fn picture(matches: &ArgMatches, files: &[PathBuf]) -> Option<Vec<u8>> {
    let file = files.first().filter(|_| matches.get_flag(AS_PICTURE))?;
    let size = std::fs::metadata(file).ok()?.len();
    let fits = usize::try_from(size).is_ok_and(|size| size <= clipboard::MAX_BYTES);
    std::fs::read(file).ok().filter(|_| fits)
}

pub async fn hold(matches: ArgMatches) -> Outcome {
    let mut json = Vec::new();
    let failed = |error: std::io::Error| io("use the clipboard", &error);
    std::io::stdin().read_to_end(&mut json).map_err(failed)?;
    let content = match serde_json::from_slice(&json).map_err(|error| failed(error.into()))? {
        Pasted::Text(text) => Content::Text(text),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_says_how_much_and_never_what() {
        assert_eq!(characters("ș"), "text, 1 character");
        assert_eq!(characters("a secret plan"), "text, 13 characters");
        let folder = tempfile::tempdir().unwrap();
        let (one, two) = (folder.path().join("a.txt"), folder.path().join("b.txt"));
        assert_eq!(counted(std::slice::from_ref(&one)), "1 file");
        let all = [one, two, folder.path().to_owned()];
        assert_eq!(counted(&all[..2]), "2 files");
        assert_eq!(counted(&all), "2 files and 1 folder");
    }
}
