//! `murmur copy` and `murmur paste`: between this machine's clipboard and the
//! one that the room shares.

mod after;
mod again;
mod collected;
mod gather;
mod helper;
mod here;
mod hold;
mod one_press;
mod passing;
mod there;
mod turn;
mod words;

use std::path::PathBuf;

use clap::ArgMatches;
use murmur_cli::exit;
use murmur_client::Client;
use murmur_desktop::{
    clipboard::{self, Content, Source},
    press::Unpressed,
};
use murmur_proto::{ClipAsk, ClipboardUse, Failure, KeyAct, LogAsk, Pasted, Reply, Request};
use tokio::task::block_in_place;

use crate::{Outcome, companion, failure};

use collected::Collected;
use hold::keep;
pub(crate) use hold::{AS_PICTURE, PASSING, run as hold};
pub(crate) use one_press::watch;
use one_press::{Aim, What};
use passing::Passing;
pub(crate) use there::{RESULT, here as in_stream};
use words::{SAVE, SAVE_BY_COMMAND, Shared, characters, counted, named, step};

/// The name of a copied picture while it travels as a file.
const PICTURE: &str = "clipboard-image.png";

pub async fn copy(matches: ArgMatches) -> Outcome {
    let act = if matches.get_flag("add") {
        "add"
    } else {
        "copy"
    };
    let Some(_turn) = turn::turn(act, &matches) else {
        return Ok(exit::OK);
    };
    let mut used = ClipboardUse::of(act);
    let outcome = copy_now(&matches, &mut used).await;
    note(
        &matches,
        ClipboardUse {
            failure: outcome.as_ref().err().cloned(),
            ..used
        },
    )
    .await;
    outcome
}

/// For the log, which also agents read if the Human asks them why a copy did not work. What
/// was copied is never in it.
async fn note(matches: &ArgMatches, used: ClipboardUse) {
    if let Some(path) = matches.get_one::<PathBuf>(RESULT) {
        there::say(path, &used);
    }
    if let Ok(mut client) = connect().await {
        let _ = ask(&mut client, &Request::Log(LogAsk::Clipboard(used))).await;
    }
}

/// `used` says what was on the clipboard, also if it could not be shared.
async fn copy_now(matches: &ArgMatches, used: &mut ClipboardUse) -> Outcome {
    let add = matches.get_flag("add");
    let notify = matches.get_flag("notify");
    if notify {
        let act = if add { KeyAct::Add } else { KeyAct::Copy };
        if let Some(outcome) = there::press(act, used).await {
            return outcome;
        }
    }
    let read = block_in_place(|| match notify {
        true => gather::gather(&mut used.keys),
        false => clipboard::read(None).map(gather::Found::plain),
    });
    let read = read.map_err(|error| failure(&error));
    // Another question after a program that did not answer would only take longer.
    let is_silent = matches!(&read, Err(why) if why.code == "clipboard.timeout");
    if !is_silent {
        let source = read.as_ref().map_or(Source::Copied, |taken| taken.source);
        let (through, offered) = block_in_place(|| clipboard::offered(None, source));
        (used.through, used.offered) = (through.into(), offered);
    }
    let taken = read?;
    let clip = taken.clip;
    used.found = match &clip.content {
        Content::Text(text) => characters(text),
        Content::Files(files) | Content::Both { files, .. } => counted(files),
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
    let mut shared = Shared {
        what: match &clip.content {
            Content::Files(files) | Content::Both { files, .. } => named(files),
            _ => used.found.clone(),
        },
        why: taken.why,
        before: None,
        after: taken.after,
    };
    // Kept until the daemon has read it.
    let mut _image = None;
    let request = match clip.content {
        Content::Text(text) if add => Request::Clip(ClipAsk::AddText { text }),
        Content::Text(text) => Request::CopyText { text },
        Content::Files(files) | Content::Both { files, .. } => with_files(add, files),
        Content::Image(png) => {
            let folder = tempfile::tempdir().map_err(|error| io("save the image", &error))?;
            let path = folder.path().join(PICTURE);
            std::fs::write(&path, png).map_err(|error| io("save the image", &error))?;
            _image = Some(folder);
            with_files(add, vec![path])
        }
    };
    if add {
        return added(request, notify, shared, used).await;
    }
    let mut client = connect().await?;
    ask(&mut client, &request).await?;
    if !taken.is_new {
        shared.before = again::first_copied(&mut client).await;
    }
    shared.tell(notify, used).await
}

fn with_files(add: bool, files: Vec<PathBuf>) -> Request {
    match add {
        true => Request::AddFiles { files },
        false => Request::CopyFiles { files },
    }
}

/// Adds it to what was copied before, on whichever machine that was.
async fn added(request: Request, notify: bool, shared: Shared, used: &mut ClipboardUse) -> Outcome {
    let mut client = connect().await?;
    let Reply::Added { files, texts } = ask(&mut client, &request).await? else {
        return Err(unexpected());
    };
    let now = collected::both(texts, files);
    let count = if files + texts == 1 { "is" } else { "are" };
    let now = format!("{now} {count} on the shared clipboard now.");
    println!("Added. {now}");
    if notify {
        let title = format!("Added: {}", shared.what);
        let mut body = match shared.why {
            Some(old) => format!("{now} This is what you copied before. {old}"),
            None => now,
        };
        shared.after.add_to(&mut body);
        words::note(
            used,
            companion::tell_if_wanted(&title, |_| body.clone()).await,
        );
    }
    Ok(exit::OK)
}

pub async fn paste(matches: ArgMatches) -> Outcome {
    let Some(_turn) = turn::turn("paste", &matches) else {
        return Ok(exit::OK);
    };
    let mut used = ClipboardUse::of("paste");
    let outcome = paste_now(&matches, &mut used).await;
    if !matches.get_flag("forget") {
        note(
            &matches,
            ClipboardUse {
                failure: outcome.as_ref().err().cloned(),
                ..used
            },
        )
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
    let pastes = notify && !matches.get_flag("save");
    if pastes && let Some(outcome) = there::press(KeyAct::Paste, used).await {
        return outcome;
    }
    let aim = pastes.then(|| block_in_place(one_press::aim));
    // What is on the clipboard is kept meanwhile.
    let mut passing = match &aim {
        Some(Ok(focus)) => Some(Passing::begin(focus)?),
        _ => None,
    };
    let resume = matches.get_flag("continue");
    let Reply::Pasted {
        content,
        from,
        at,
        texts,
    } = ask(&mut client, &Request::Paste { resume }).await?
    else {
        return Err(unexpected());
    };
    used.found = match &content {
        Pasted::Text(text) if texts < 2 => characters(text),
        Pasted::Text(_) => collected::texts(texts),
        Pasted::Files(files) => counted(files),
        Pasted::Both { files, .. } => collected::with_files(texts, files),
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
            if let Pasted::Both { files, .. } = &content {
                used.found = counted(files);
            }
            let title = format!("Saved: {}", used.found);
            let body = format!("In {}.", folder.display());
            words::note(
                used,
                companion::tell_if_wanted(&title, |_| body.clone()).await,
            );
        }
        return Ok(exit::OK);
    }
    let (text, files, aim) = match (content, aim) {
        (Pasted::Both { text, files }, Some(aim)) => (Some(text), files, aim),
        (Pasted::Files(files), Some(aim)) if collected::goes_apart(&aim, &files) => {
            (None, files, aim)
        }
        (content, aim) => {
            let from = one_press::origin(from.as_ref(), at);
            return paste_one(content, aim, passing, &from, used).await;
        }
    };
    let from = one_press::origin(from.as_ref(), at);
    let all = Collected { text, files, texts };
    let aim = match (aim, passing.take()) {
        (Ok(focus), Some(passing)) => Ok((focus, passing)),
        (Ok(_), None) => return Err(unexpected()),
        (Err(why), _) => Err(why),
    };
    let told = block_in_place(|| all.paste(aim, &from))?;
    tell(told, used).await;
    Ok(exit::OK)
}

/// What one paste can give.
async fn paste_one(
    content: Pasted,
    aim: Option<Aim>,
    passing: Option<Passing>,
    from: &str,
    used: &mut ClipboardUse,
) -> Outcome {
    let what = aim.as_ref().map(|aim| one_press::what(aim, &content));
    if what == Some(What::Picture) {
        used.found = "1 picture".into();
    }
    let about = format!("{} {from}", used.found);
    let by_hand = match (&aim, what) {
        (Some(aim), Some(what)) => one_press::by_hand(aim, what, &about),
        _ => None,
    };
    let told = match (aim, passing) {
        (Some(Ok(focus)), Some(passing)) if by_hand.is_none() => {
            let paste = || one_press::paste(&focus, passing, &content, &about);
            Some(block_in_place(paste)?)
        }
        (_, passing) => {
            if let Some(passing) = passing {
                passing.end();
            }
            let as_picture = what == Some(What::Picture);
            keep(&content, if as_picture { &[AS_PICTURE] } else { &[] })?;
            let what = one_press::what(&Err(Unpressed::Off), &content);
            println!(
                "What you copied last is on this machine's clipboard. {}.",
                step(None, what)
            );
            by_hand
        }
    };
    if let Some(told) = told {
        tell(told, used).await;
    }
    Ok(exit::OK)
}

async fn tell(told: one_press::Told, used: &mut ClipboardUse) {
    used.keys = told.keys;
    let heard = match told.offers {
        true => {
            let without = |text: &str| text.replacen(SAVE, SAVE_BY_COMMAND, 1);
            let others = (without(&told.title), without(&told.body));
            companion::offer_files((&told.title, &told.body), (&others.0, &others.1)).await
        }
        false => companion::tell_if_wanted(&told.title, |_| told.body.clone()).await,
    };
    words::note(used, heard);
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
