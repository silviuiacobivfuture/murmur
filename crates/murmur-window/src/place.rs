//! Remembers what was on screen, so the window opens again where it was left.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

use murmur_core::Recipient;
use serde::{Deserialize, Serialize};

use crate::{
    app::{App, View},
    views::conversations::Talk,
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub view: View,
    /// The ID of the session that was shown.
    pub session: Option<String>,
    /// The open conversation of each session.
    pub talks: BTreeMap<String, Recipient>,
}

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

    /// Opens the conversations again and takes the one of the shown session.
    pub fn open(&self, sessions: &mut HashMap<String, Talk>) -> Talk {
        for (session, with) in &self.talks {
            let talk = sessions.entry(session.clone()).or_default();
            talk.selected = Some(with.clone());
        }
        let shown = self.session.as_ref();
        let mut talk = shown.and_then(|id| sessions.remove(id)).unwrap_or_default();
        talk.focus = self.view == View::Conversations;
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
        let (Some(preferences), Some(session)) = (&self.options.preferences, &self.session) else {
            return;
        };
        if self.model.status.is_none() {
            return;
        }
        let known = self.sessions();
        let others = self.elsewhere.iter();
        let others = others.filter(|(id, _)| known.iter().any(|session| session.id == **id));
        let talks = others.chain([(session, &self.talk)]);
        let place = Place {
            view: self.view,
            session: Some(session.clone()),
            talks: talks
                .filter_map(|(id, talk)| Some((id.clone(), talk.selected.clone()?)))
                .collect(),
        };
        if place != self.place {
            // It is a convenience, so a full disk is no reason to complain.
            let _ = place.save(preferences);
            self.place = place;
        }
    }
}
