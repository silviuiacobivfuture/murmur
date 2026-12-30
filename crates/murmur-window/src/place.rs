//! Remembers what was on screen, so the window opens again where it was left.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

use murmur_core::{Address, Recipient};
use serde::{Deserialize, Serialize};

use crate::{
    app::{App, View},
    views::talk::Talk,
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub view: View,
    /// The ID of the room that was shown. The file keeps the word from before
    /// 0.4.0, so that going back to an older version finds its place.
    #[serde(rename = "session")]
    pub room: Option<String>,
    /// The open conversation of each room.
    pub talks: BTreeMap<String, Recipient>,
    /// Whom the Human had open last, in any room. Earlier versions did not
    /// note it.
    #[serde(default)]
    pub recent: Vec<Spot>,
}

/// A place in one of the rooms, where the Human can go.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    /// The ID of the room.
    #[serde(rename = "session")]
    pub room: String,
    pub view: View,
    /// The agent or group that is open there. The view alone if there is none.
    pub who: Option<Recipient>,
}

pub const MAX_RECENT: usize = 3;

fn beside(preferences: &Path) -> PathBuf {
    preferences.with_file_name("place.json")
}

impl Place {
    /// A missing or damaged file means the start.
    pub fn load(preferences: Option<&Path>) -> Self {
        preferences
            .and_then(|path| std::fs::read(beside(path)).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// The last places, newest first. From an earlier version there is only one
    /// conversation of each room, and not their order.
    pub fn recent(&self) -> Vec<Spot> {
        if !self.recent.is_empty() {
            return self.recent.clone();
        }
        let is_shown = |id: &String| Some(id) == self.room.as_ref();
        let spot = |(room, who): (&String, &Recipient)| Spot {
            room: room.clone(),
            view: View::Messages,
            who: Some(who.clone()),
        };
        let mut recent: Vec<_> = self.talks.iter().map(spot).collect();
        recent.sort_by_key(|spot| !is_shown(&spot.room));
        recent.truncate(MAX_RECENT);
        recent
    }

    /// The agent whose work was open. It opens once the agents are known.
    pub fn opening(&self) -> Option<Address> {
        let last = (self.view == View::Work).then(|| self.recent.first())??;
        match &last.who {
            Some(Recipient::Agent(agent)) => Some(agent.clone()),
            _ => None,
        }
    }

    /// Opens the conversations again and takes the one of the shown room.
    pub fn open(&self, rooms: &mut HashMap<String, Talk>) -> Talk {
        for (room, with) in &self.talks {
            let talk = rooms.entry(room.clone()).or_default();
            talk.selected = Some(with.clone());
        }
        let shown = self.room.as_ref();
        let mut talk = shown.and_then(|id| rooms.remove(id)).unwrap_or_default();
        talk.focus = self.view == View::Messages;
        talk
    }

    fn save(&self, preferences: &Path) -> std::io::Result<()> {
        let path = beside(preferences);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = path.with_extension("new");
        std::fs::write(&new, serde_json::to_vec(self)?)?;
        std::fs::rename(new, path)
    }
}

impl App {
    /// Notes every change at once, since the window can end at any time.
    pub(crate) fn note_place(&mut self) {
        // Until the daemon has answered, the place from before still counts.
        let (Some(preferences), Some(room)) = (&self.options.preferences, &self.room) else {
            return;
        };
        if self.model.status.is_none() {
            return;
        }
        let known = self.rooms();
        let others = self.elsewhere.iter();
        let others = others.filter(|(id, _)| known.iter().any(|room| room.id == **id));
        let talks = others.chain([(room, &self.talk)]);
        let mut recent = self.recent.clone();
        recent.retain(|spot| known.iter().any(|room| room.id == spot.room));
        let place = Place {
            view: self.view,
            room: Some(room.clone()),
            talks: talks
                .filter_map(|(id, talk)| Some((id.clone(), talk.selected.clone()?)))
                .collect(),
            recent,
        };
        if place != self.place {
            // It is a convenience, so a full disk is no reason to complain.
            let _ = place.save(preferences);
            self.place = place;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.3.0 reads the same file, if the Human goes back to it.
    #[test]
    fn the_file_keeps_its_names() {
        let kept = r#"{"view":"Messages","session":"2b","talks":{"2b":"docs@desk"},"recent":[{"session":"1a","view":"Work","who":"@web"}]}"#;
        let place: Place = serde_json::from_str(kept).unwrap();
        assert_eq!(serde_json::to_string(&place).unwrap(), kept);
    }

    #[test]
    fn what_an_earlier_version_noted_still_leads_to_the_same_place() {
        let shared = "2b".repeat(16);
        let old = format!(
            r#"{{"view":"Conversations","session":"{shared}","talks":{{"1a":"docs@desk","{shared}":"@web"}}}}"#
        );
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("window.json");
        std::fs::write(beside(&path), &old).unwrap();
        let place = Place::load(Some(&path));
        assert_eq!(place.view, View::Messages);
        let names: Vec<_> = place.recent().into_iter().map(|spot| spot.who).collect();
        let who = |name: &str| Some(name.parse().unwrap());
        assert_eq!(
            names,
            [who("@web"), who("docs@desk")],
            "the shown one first"
        );
        for (before, now) in [("Overview", View::Agents), ("Approvals", View::Home)] {
            let old = old.replace("Conversations", before);
            assert_eq!(serde_json::from_str::<Place>(&old).unwrap().view, now);
        }
    }
}
