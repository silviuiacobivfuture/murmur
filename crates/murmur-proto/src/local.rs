//! What only the murmur program itself can do on its machine, beside the daemon: the
//! keys of the desktop, its own settings, the checks of `murmur doctor` and a restart.

use serde::{Deserialize, Serialize};

use crate::{Failure, KeyAct, LocalScreen, Pressed, ScreenChange};

/// The longest test of the keys that is asked for through the daemon.
pub const MAX_KEY_TEST: u16 = 40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum LocalAsk {
    /// `LocalReply::place`.
    Look,
    /// What the badge beside the pointer shows: off, files, clips or all.
    Cursor {
        shows: String,
    },
    /// What murmur shows on the screen by itself, and where.
    Screen {
        change: ScreenChange,
    },
    /// Shows a sample of it there, for a few seconds.
    TryScreen,
    /// The program for the windows of new agents. `None`: murmur finds one.
    Terminal {
        program: Option<String>,
    },
    /// Sets the keys up on the desktop. Those without a combination stay, or get a
    /// free one. It is also how they are repaired.
    InstallKeys {
        #[serde(default)]
        copy: Option<String>,
        #[serde(default)]
        add: Option<String>,
        #[serde(default)]
        paste: Option<String>,
        #[serde(default)]
        window: Option<String>,
    },
    RemoveKeys,
    /// Whether murmur starts when the Human logs in there. Neither ends it now.
    /// `LocalPlace::at_login` has the state.
    AtLogin {
        enabled: bool,
    },
    /// Says which keys reach murmur, while somebody presses them there.
    TestKeys {
        seconds: u16,
    },
    /// `murmur doctor`. `LocalReply::checks`.
    Check,
    /// Repairs what needs no answer from the Human, and checks again.
    Repair,
    /// Starts the daemon again. `LocalReply::begun`.
    Restart,
    /// Goes back to the version before the last update. `LocalReply::begun`.
    Rollback,
    /// Whether somebody sees this machine in a stream, and then what the key does.
    /// `LocalReply::pressed`. Only the daemon asks, see `PeerControl::Press`.
    InStream {
        #[serde(default)]
        act: Option<KeyAct>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalReply {
    /// What the program says about it, for people.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<LocalPlace>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<LocalCheck>,
    /// It goes on after this reply, and the daemon ends with it.
    #[serde(skip_serializing_if = "crate::room::is_false")]
    pub begun: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressed: Option<Pressed>,
}

/// The settings that the program keeps, and the state of the keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalPlace {
    pub cursor: String,
    pub terminal: Option<String>,
    /// `None` where there is no desktop, as on a server.
    pub keys: Option<LocalKeys>,
    /// `None` from a program that does not know it yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_login: Option<AtLogin>,
    /// The same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<LocalScreen>,
}

/// Whether murmur starts when the Human logs in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtLogin {
    pub enabled: bool,
    /// Why that system cannot do it or say it.
    pub problem: Option<Failure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalKeys {
    pub desktop: String,
    pub installed: bool,
    /// Whether the desktop uses them. `None` if that is not known.
    pub loaded: Option<bool>,
    pub keys: Vec<LocalKey>,
    /// Why they do not work, if murmur knows.
    pub problem: Option<Failure>,
    /// A second set works as well, and is for a stream of Moonlight.
    #[serde(default, skip_serializing_if = "crate::room::is_false")]
    pub second: bool,
    /// What to know about the keys, if Moonlight or Sunshine is used there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalKey {
    /// copy, add, paste or window.
    pub action: String,
    pub keys: String,
}

/// One line of `murmur doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalCheck {
    pub name: String,
    /// ok, warning or problem.
    pub level: String,
    pub found: String,
    pub lost: Option<String>,
    pub fix: Option<String>,
    pub code: Option<String>,
    /// `LocalAsk::Repair` can do it.
    pub can_repair: bool,
}
