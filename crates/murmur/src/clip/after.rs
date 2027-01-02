//! What became of the clipboard after a paste, in words.

use super::one_press::Told;

/// What became of the clipboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum After {
    /// It has the same as before, or something newer that murmur did not put there.
    Same,
    /// It has the new contents, and this says why.
    New(String),
    /// The same, since the program in front did not read it after its keys were pressed.
    Unread { program: String, keys: String },
    /// It has the new contents, as on every system where murmur cannot do better yet.
    Usual,
}

impl After {
    pub(super) fn add(&self, told: &mut Told) {
        if let Self::Unread { keys, .. } = self {
            let about = told.title.split_once(": ").map_or("", |(_, about)| about);
            told.title = format!("Now press {keys} if nothing came: {about}");
        }
        self.add_to(&mut told.body);
        self.log(&mut told.keys);
    }

    /// For the notice: one more sentence if there is something to say.
    pub(super) fn add_to(&self, body: &mut String) {
        match self {
            Self::New(why) => {
                body.push(' ');
                body.push_str(why);
            }
            Self::Unread { program, .. } => {
                let why = format!(" {program} did not ask for it, so it stays on your clipboard.");
                body.push_str(&why);
            }
            Self::Same | Self::Usual => {}
        }
    }

    pub(super) fn log(&self, keys: &mut String) {
        keys.push_str(match self {
            Self::Same => ", then the clipboard was as before",
            Self::New(_) | Self::Unread { .. } => ", and the clipboard has it now",
            Self::Usual => "",
        });
    }
}
