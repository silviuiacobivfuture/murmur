//! What the commands of the clipboard say about what they did.

use std::path::PathBuf;

use murmur_cli::exit;
use murmur_desktop::press::Unpressed;
use murmur_proto::{ClipboardUse, Status};

use crate::{
    Outcome,
    companion::{self, Heard},
};

/// For the log: how the Human was told.
pub(super) fn note(used: &mut ClipboardUse, heard: Heard) {
    (used.told, used.untold) = (heard.how, heard.why);
}

/// What a text is called in a notice, which never shows the text itself.
pub(super) fn characters(text: &str) -> String {
    match text.chars().count() {
        1 => "text, 1 character".into(),
        count => format!("text, {count} characters"),
    }
}

pub(super) fn counted(files: &[PathBuf]) -> String {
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
pub(super) async fn shared(
    what: &str,
    notify: bool,
    why: Option<Unpressed>,
    used: &mut ClipboardUse,
) -> Outcome {
    println!("Shared with your other machines: {what}.");
    if notify {
        let body = |status: Option<&Status>| match &why {
            Some(why) => format!("This is what you copied before. {why}"),
            None => whereto(status),
        };
        note(
            used,
            companion::tell_if_wanted(&format!("Shared: {what}"), body).await,
        );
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
