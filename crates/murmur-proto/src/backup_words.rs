//! What screens say about a backup and about a lost machine, as titles with lines. The
//! terminal and the window show the same. The page has it in `page/backup/words.js`.

use murmur_core::Label;

use crate::{
    BackupHas, BackupState, LostPreview, NOT_IN_BACKUP, RestorePreview, Restored, RoomFate,
    THIEF_READS,
};

/// A title and its lines. None without lines.
pub type Sections = Vec<(&'static str, Vec<String>)>;

/// How a screen writes a time and a size.
#[derive(Clone, Copy)]
pub struct Forms<'a> {
    pub at: &'a dyn Fn(u64) -> String,
    pub size: &'a dyn Fn(u64) -> String,
}

pub fn names_of(all: &[Label]) -> String {
    let names: Vec<_> = all.iter().map(Label::as_str).collect();
    names.join(", ")
}

fn count(number: u64, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

fn whole(mut all: Sections) -> Sections {
    all.retain(|(_, lines)| !lines.is_empty());
    all
}

impl BackupHas {
    /// What is in it, in one sentence.
    pub fn words(&self) -> String {
        let own = self.rooms.iter().filter(|room| room.is_own);
        let entries = own.clone().map(|room| room.entries).sum();
        let files = match self.files {
            Some(files) => count(files.into(), "file", "files"),
            None => "no files".into(),
        };
        format!(
            "It has {}, {}, {} and {files}.",
            count(own.count() as u64, "room", "rooms"),
            count(entries, "log entry", "log entries"),
            count(self.plane.into(), "Plane account", "Plane accounts"),
        )
    }
}

impl BackupState {
    /// How the automatic ones are.
    pub fn words(&self, forms: Forms<'_>) -> Vec<String> {
        let mut lines = vec![format!("Folder: {}", self.folder.display())];
        if self.auto.on {
            lines.push(match self.last {
                Some(last) => format!("Last one: {}", (forms.at)(last)),
                None => "There is none yet.".into(),
            });
        }
        if !self.copied.is_empty() {
            let names = names_of(&self.copied);
            lines.push(format!("The newest one is also on {names}."));
        }
        if !self.not_copied.is_empty() {
            let names = names_of(&self.not_copied);
            lines.push(format!(
                "Not on {names} yet. It goes there when they are on."
            ));
        }
        lines
    }
}

impl RestorePreview {
    /// `is_through`: this machine logs in through another one.
    pub fn words(&self, forms: Forms<'_>, is_through: bool) -> Sections {
        let has = &self.has;
        let about = vec![
            format!("Made: {} on {}", (forms.at)(has.at), has.machine),
            format!("By murmur {} on {}", has.version, has.system),
            format!("Size: {}. {}", (forms.size)(self.bytes), has.words()),
            format!("Your machines at that time: {}", names_of(&has.machines)),
        ];
        let rooms = has.rooms.iter().zip(&self.rooms).map(|(room, fate)| {
            let fate = match fate {
                RoomFate::Back if is_through => RoomFate::FromOthers,
                other => *other,
            };
            let agents: Vec<_> = room.agents.iter().map(|one| one.name.as_str()).collect();
            let agents = match agents.is_empty() {
                true => String::new(),
                false => format!(" Agents: {}.", agents.join(", ")),
            };
            let newest = (forms.at)(room.newest);
            format!(
                "{} (newest entry {newest}) {}.{agents}",
                room.name,
                fate.words()
            )
        });
        let away = self.no_folder.iter();
        let away = away.map(|one| format!("{}: {}", one.name, one.folder));
        let mut missing = vec![match is_through {
            true => "Nothing of the rooms: your other machines have what is newer.".to_owned(),
            false => format!("Everything that is newer than {}.", (forms.at)(has.at)),
        }];
        if has.files.is_none() {
            let files = "Files that only the lost machine had. They are not in this backup.";
            missing.push(files.into());
        }
        missing.extend(NOT_IN_BACKUP.map(str::to_owned));
        whole(vec![
            ("What is in the backup", about),
            ("Rooms", rooms.collect()),
            ("What it replaces on this machine", self.replaces.clone()),
            (
                "Agents that stay away, because their folder is not here",
                away.collect(),
            ),
            ("What it cannot bring back", missing),
        ])
    }
}

impl Restored {
    /// What is left to do afterwards.
    pub fn words(&self, is_alone: bool) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(before) = &self.before {
            let before = before.display();
            lines.push(format!("The state from before is in {before}."));
        }
        if !self.waiting.is_empty() {
            let names = names_of(&self.waiting);
            lines.push(format!(
                "These rooms come when one of their machines is on: {names}."
            ));
        }
        if !self.invite.is_empty() {
            let names = names_of(&self.invite);
            lines.push(format!(
                "These rooms belong to somebody else: {names}. Ask for a new invitation."
            ));
        }
        for agent in &self.no_folder {
            lines.push(format!(
                "The agent {} stays away, because {} is not on this computer. Open its project \
                 here, then run `/murmur` in Claude Code.",
                agent.name, agent.folder
            ));
        }
        if let Some(still) = &self.still {
            lines.push(format!(
                "{still} is still one of your machines. If it is gone, run `murmur machines lost \
                 {still}`."
            ));
        }
        if is_alone {
            lines.push(
                "The murmur password is the one from the time of the backup. If a machine was \
                 lost, change it now."
                    .into(),
            );
        }
        lines
    }
}

impl LostPreview {
    pub fn words(&self, forms: Forms<'_>) -> Sections {
        let name = &self.machine;
        let rooms = count(self.rooms.len() as u64, "room", "rooms");
        let mut lines = vec![format!(
            "{name} leaves {rooms} and is not one of your machines any more."
        )];
        if self.online {
            lines.push(format!("{name} is on now. Are you sure that it is lost?"));
        }
        if self.serves_page {
            lines.push("It serves the web page. Another machine takes that over.".into());
        }
        for lead in &self.leads {
            lines.push(format!("The lead {lead} runs there. A new one is needed."));
        }
        let mut only = Vec::new();
        if !self.only_there.is_empty() {
            only.push(format!("These rooms: {}", names_of(&self.only_there)));
        }
        if self.plane {
            only.push("The key of a Plane account".into());
        }
        let backups = self.backups.iter().map(|file| {
            let at = (forms.at)(file.at);
            format!("{at}: {}", file.file.display())
        });
        whole(vec![
            ("What happens", lines),
            ("What only that machine has", only),
            ("Backups of it on this machine", backups.collect()),
            (
                "What somebody who has it can still read",
                THIEF_READS.map(str::to_owned).to_vec(),
            ),
        ])
    }
}
