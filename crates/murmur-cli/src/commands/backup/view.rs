//! What the commands about backups print.

use jiff::Timestamp;
use murmur_core::Label;
use murmur_proto::{
    BackupHas, BackupMade, BackupState, LostPreview, NOT_IN_BACKUP, RestorePreview, RoomFate,
    THIEF_READS,
};

use crate::{
    look::{Look, Tone},
    text::{bytes, clean, count},
};

fn at(look: &Look, millis: u64) -> String {
    let at = i64::try_from(millis).unwrap_or(i64::MAX);
    let at = Timestamp::from_millisecond(at).unwrap_or_default();
    let at = look.zone.to_datetime(at);
    at.strftime("%Y-%m-%d %H:%M").to_string()
}

pub(super) fn names(all: &[Label]) -> String {
    let names: Vec<_> = all.iter().map(|name| clean(name.as_str())).collect();
    names.join(", ")
}

fn number(number: u64) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX)
}

pub(super) fn made(made: &BackupMade) -> String {
    format!(
        "The backup is ready: {} ({}). {}",
        made.file.display(),
        bytes(made.bytes),
        short(&made.has)
    )
}

/// What is in it, in one sentence.
fn short(has: &BackupHas) -> String {
    let own = has.rooms.iter().filter(|room| room.is_own);
    let entries: u64 = own.clone().map(|room| room.entries).sum();
    let files = match has.files {
        Some(files) => count(files as usize, "file", "files"),
        None => "no files".into(),
    };
    format!(
        "It has {}, {}, {} and {files}.",
        count(own.count(), "room", "rooms"),
        count(number(entries), "log entry", "log entries"),
        count(has.plane as usize, "Plane account", "Plane accounts"),
    )
}

fn list(look: &Look, title: &str, lines: impl IntoIterator<Item = String>) -> String {
    let lines: Vec<_> = lines.into_iter().collect();
    if lines.is_empty() {
        return String::new();
    }
    let mut text = format!("{}\n", look.heading(title));
    for line in lines {
        text += &format!("  {}\n", look.commands(Tone::Plain, &line));
    }
    text + "\n"
}

pub(super) fn state(look: &Look, state: &BackupState) -> String {
    let auto = &state.auto;
    let mut lines = vec![match auto.on {
        true => "On: murmur makes one each day. `murmur backup auto off` stops it.".to_owned(),
        false => "Off. `murmur backup auto on` turns them on.".to_owned(),
    }];
    lines.push(format!("Folder: {}", state.folder.display()));
    if auto.on {
        lines.push(match state.last {
            Some(last) => format!("Last one: {}", at(look, last)),
            None => "There is none yet.".into(),
        });
        lines.push(match auto.files {
            true => "With sent and received files".into(),
            false => "Without sent and received files".into(),
        });
    }
    if !state.copied.is_empty() {
        lines.push(format!(
            "The newest one is also on {}",
            names(&state.copied)
        ));
    }
    if !state.not_copied.is_empty() {
        lines.push(format!(
            "Not on {} yet. They get it when they are on.",
            names(&state.not_copied)
        ));
    }
    let files = state.files.iter().map(|file| {
        let of = file.of.as_ref();
        let of = of.map_or_else(String::new, |of| format!("  of {}", clean(of.as_str())));
        format!(
            "{}  {}  {}{of}",
            at(look, file.at),
            bytes(file.bytes),
            file.file.display()
        )
    });
    let mut text = list(look, "Automatic backups", lines);
    text += &list(look, "Backups on this machine", files);
    text
}

/// What is in the file, and what a restore does here.
pub(super) fn preview(look: &Look, preview: &RestorePreview) -> String {
    let has = &preview.has;
    let mut text = list(
        look,
        "What is in the backup",
        [
            format!(
                "Made: {} on {}",
                at(look, has.at),
                clean(has.machine.as_str())
            ),
            format!("murmur {} on {}", clean(&has.version), clean(&has.system)),
            format!("Size: {}. {}", bytes(preview.bytes), short(has)),
            format!("Your machines at that time: {}", names(&has.machines)),
        ],
    );
    let is_alone = preview.there.is_none();
    let rooms = has.rooms.iter().zip(&preview.rooms).map(|(room, fate)| {
        // Another machine that answers has them, if this one logs in there.
        let words = match fate {
            RoomFate::Back if !is_alone => RoomFate::FromOthers.words(),
            other => other.words(),
        };
        let agents: Vec<_> = room
            .agents
            .iter()
            .map(|one| clean(one.name.as_str()))
            .collect();
        let agents = match agents.is_empty() {
            true => String::new(),
            false => format!(" Agents: {}.", agents.join(", ")),
        };
        format!(
            "{} (newest entry {}) {words}.{agents}",
            clean(room.name.as_str()),
            at(look, room.newest)
        )
    });
    text += &list(look, "Rooms", rooms);
    text += &list(
        look,
        "What it replaces on this machine",
        preview.replaces.iter().map(|words| clean(words)),
    );
    text += &list(
        look,
        "Agents that stay away, because their folder is not here",
        preview
            .no_folder
            .iter()
            .map(|one| format!("{}  {}", clean(one.name.as_str()), clean(&one.folder))),
    );
    let newer = match is_alone {
        true => format!("Everything that is newer than {}.", at(look, has.at)),
        false => "Nothing of the rooms: your other machines have what is newer.".into(),
    };
    let files = has
        .files
        .is_none()
        .then(|| "Files that only the lost machine had. They are not in this backup.".to_owned());
    let never = NOT_IN_BACKUP.iter().map(|line| (*line).to_owned());
    text + &list(
        look,
        "What it cannot bring back",
        [newer].into_iter().chain(files).chain(never),
    )
}

pub(super) fn lost(look: &Look, lost: &LostPreview) -> String {
    let name = clean(lost.machine.as_str());
    let mut lines = vec![format!(
        "{name} leaves {} and is not one of your machines any more.",
        count(lost.rooms.len(), "room", "rooms")
    )];
    if lost.online {
        lines.push(format!("{name} is on now. Are you sure that it is lost?"));
    }
    if lost.serves_page {
        lines.push("It serves the web page. Another machine takes that over.".into());
    }
    for lead in &lost.leads {
        lines.push(format!(
            "The lead {} runs there. A new one is needed.",
            clean(lead)
        ));
    }
    let mut text = list(look, "What happens", lines);
    let mut only = Vec::new();
    if !lost.only_there.is_empty() {
        only.push(format!("The rooms {}", names(&lost.only_there)));
    }
    if lost.plane {
        only.push("The key of a Plane account".into());
    }
    text += &list(look, "What only that machine has", only);
    let backups = lost
        .backups
        .iter()
        .map(|file| format!("{}  {}", at(look, file.at), file.file.display()));
    text += &list(look, "Backups of it on this machine", backups);
    let reads = THIEF_READS.iter().map(|line| (*line).to_owned());
    text + &list(look, "What somebody who has it can still read", reads)
}
