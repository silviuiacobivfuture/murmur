//! A message without an address. murmur chooses who gets it, in any room of this
//! machine, and the Human only if that is unclear.

use std::path::{Path, PathBuf};

use murmur_core::{Address, Recipient};
use murmur_proto::{Delivery, Failure, Reply, Request, RouteAsk, RoutePlace, Routed, Sender};
use serde::{Deserialize, Serialize};

use crate::{
    action::Action,
    app::{App, View},
    kit::Undo,
    overlays::{Overlay, router::Unaddressed},
    place::Spot,
    router_talk::RouterTalk,
    text,
    views::talk::Draft,
};

/// What was asked for on the way of such a message.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Routing {
    Find,
    Send(RoutePlace),
    AlwaysAsk(bool),
    /// Its model and effort.
    Tune,
    /// To the router, which finds who gets it.
    Say,
    Turn(bool),
    /// Another agent gets a message that the router had.
    Elsewhere(Address),
}

impl Routing {
    pub fn failed(&self) -> String {
        match self {
            Self::Find => "Nothing was sent. Your text is kept".into(),
            Self::Send(place) => {
                let to = named(&place.to, place.room_name.as_str());
                format!("The message to {to} was not sent. Your text is kept")
            }
            Self::Tune => "The router is unchanged".into(),
            Self::AlwaysAsk(_) => "When murmur asks you is unchanged".into(),
            Self::Say => "The router did not get your message. Your text is kept".into(),
            Self::Turn(true) => "The router was not turned on".into(),
            Self::Turn(false) => "The router was not turned off".into(),
            Self::Elsewhere(to) => format!("{to} did not get the message"),
        }
    }

    pub fn succeeded(&self) -> String {
        match self {
            Self::Find | Self::Send(_) => String::new(),
            Self::Tune => "The router uses another model or effort now".into(),
            Self::AlwaysAsk(true) => "murmur always asks who gets a message".into(),
            Self::AlwaysAsk(false) => "murmur asks only when it is not sure".into(),
            Self::Say => "The router has your message".into(),
            Self::Turn(true) => "The router is on".into(),
            Self::Turn(false) => "The router is off".into(),
            Self::Elsewhere(to) => format!("{to} has the message now"),
        }
    }
}

fn named(to: &Address, room: &str) -> String {
    format!("{to} in {room}")
}

/// Who could get the message. The Human chooses.
pub struct Choice {
    pub places: Vec<RoutePlace>,
    /// Why murmur could not choose.
    pub failure: Option<Failure>,
    pub selected: usize,
}

/// The message that is being written, whichever room is shown.
#[derive(Default)]
pub struct Router {
    pub draft: Draft,
    pub looking: bool,
    pub choice: Option<Choice>,
    /// Why the last attempt failed.
    pub failure: Option<Failure>,
    /// Where the last one went, for a moment.
    pub sent: Option<(Undo, Spot)>,
    /// What the agent of that name and the Human wrote.
    pub talk: RouterTalk,
}

impl Router {
    pub fn is_busy(&self) -> bool {
        self.looking || self.draft.sending
    }

    /// The next message begins. What was said to the router stays.
    pub fn clear(&mut self) {
        let talk = std::mem::take(&mut self.talk);
        *self = Self {
            talk,
            ..Self::default()
        };
    }

    /// Whether there is something that would be lost.
    pub fn is_unsent(&self) -> bool {
        !self.draft.sending && !self.draft.is_empty()
    }

    /// What was kept when the window closed.
    pub fn load(preferences: &Path) -> Self {
        let path = beside(preferences);
        let kept = std::fs::read(&path).unwrap_or_default();
        let _ = std::fs::remove_file(path);
        let kept: Kept = serde_json::from_slice(&kept).unwrap_or_default();
        Self {
            draft: Draft {
                text: kept.text,
                files: kept.files,
                ask_each: kept.ask_each,
                ..Draft::default()
            },
            ..Self::default()
        }
    }

    pub fn keep(&self, preferences: &Path) {
        let path = beside(preferences);
        let _ = std::fs::remove_file(&path);
        if self.is_unsent() {
            let kept = Kept {
                text: self.draft.text.clone(),
                files: self.draft.files.clone(),
                ask_each: self.draft.ask_each,
            };
            // The window is closing, so there is nobody to tell if this fails.
            let _ = crate::drafts::write(&path, &kept);
        }
    }
}

/// Apart from the other drafts, whose file older versions read.
fn beside(preferences: &Path) -> PathBuf {
    preferences.with_file_name("new_message.json")
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    text: String,
    files: Vec<PathBuf>,
    ask_each: bool,
}

impl App {
    /// Goes on with the message without an address. More files or words join it.
    pub(crate) fn write_unaddressed(&mut self, files: Vec<PathBuf>, words: &str) {
        let router = &mut self.router;
        if !router.is_busy() {
            router.draft.add(files);
            if router.draft.text.trim().is_empty() {
                router.draft.text = words.to_owned();
            }
            router.choice = None;
        }
        if self.is_changing_file() {
            return;
        }
        self.overlay = Some(Overlay::Router(Unaddressed::default()));
    }

    /// Unless something else was opened.
    pub(crate) fn back_to_message(&mut self) {
        if self.overlay.is_none() {
            self.overlay = Some(Overlay::Router(Unaddressed::default()));
        }
    }

    /// Gives it to the router if one runs, and asks who gets it if not.
    pub(crate) fn route(&mut self) {
        let router = &self.router;
        if router.is_busy() || router.draft.is_empty() {
            return;
        }
        match self.takes_router() {
            true => self.say_to_router(),
            false => self.look_for_agent(),
        }
    }

    /// The quick way, which needs no router.
    pub(crate) fn look_for_agent(&mut self) {
        let router = &mut self.router;
        if router.is_busy() || router.draft.is_empty() {
            return;
        }
        let name = |path: &PathBuf| {
            let name = path.file_name().unwrap_or(path.as_os_str());
            text::one_line(&name.to_string_lossy(), 200)
        };
        let ask = RouteAsk::Find {
            text: router.draft.text.trim_end().to_owned(),
            files: router.draft.files.iter().map(name).collect(),
        };
        router.failure = None;
        router.choice = None;
        router.looking = true;
        self.act(Action::Router(Routing::Find), Request::Route(ask));
    }

    /// Sends it in the room of this place, with the PIN of that one.
    pub(crate) fn send_routed(&mut self, place: RoutePlace) {
        let router = &mut self.router;
        if router.is_busy() || router.draft.is_empty() {
            return;
        }
        let request = Request::Send {
            from: Sender::User,
            to: Recipient::Agent(place.to.clone()),
            text: router.draft.text.trim_end().to_owned(),
            files: router.draft.files.clone(),
            reply_to: None,
            why: String::new(),
            next: String::new(),
            together: !router.draft.ask_each,
        };
        router.failure = None;
        router.draft.sending = true;
        let room = place.room.clone();
        self.act_in(&room, Action::Router(Routing::Send(place)), request);
    }

    /// Returns the failure if it was not shown yet.
    pub(crate) fn route_refused(&mut self, routing: &Routing, failure: Failure) -> Option<Failure> {
        match routing {
            Routing::Find => self.router.looking = false,
            Routing::Send(_) => self.router.draft.sending = false,
            Routing::AlwaysAsk(_) | Routing::Tune | Routing::Turn(_) => return Some(failure),
            Routing::Elsewhere(_) => return self.elsewhere_refused(failure),
            Routing::Say => {
                self.router.draft.sending = false;
                // It went away meanwhile, so the quick way does it.
                if failure.code == "route.away" {
                    self.route_quickly();
                    return None;
                }
            }
        }
        self.router.failure = Some(failure.clone());
        let is_shown = matches!(self.overlay, Some(Overlay::Router(_)));
        (!is_shown).then_some(failure)
    }

    /// Returns whether there is more to say about it.
    pub(crate) fn routed(&mut self, routing: Routing, reply: Reply) -> bool {
        match routing {
            Routing::Find => {
                self.router.looking = false;
                if let Reply::Routed(routed) = reply {
                    self.chosen(routed);
                }
                false
            }
            Routing::Send(place) => {
                self.sent_to(place, &reply);
                false
            }
            Routing::AlwaysAsk(_) | Routing::Tune => {
                self.loaded.want_router();
                true
            }
            Routing::Say => {
                self.said_to_router();
                true
            }
            Routing::Turn(_) => true,
            Routing::Elsewhere(to) => {
                self.went_elsewhere(&to, &reply);
                false
            }
        }
    }

    fn chosen(&mut self, routed: Routed) {
        let Routed {
            places,
            sure,
            failure,
        } = routed;
        // Whoever closed it meanwhile did not want it to be sent.
        if !matches!(self.overlay, Some(Overlay::Router(_))) {
            let kept = "Your message was not sent. It is kept in New message";
            self.notices.done(kept.into(), None);
            return;
        }
        if sure && let Some(first) = places.first() {
            return self.send_routed(first.clone());
        }
        self.router.choice = Some(Choice {
            places,
            failure,
            selected: 0,
        });
    }

    fn sent_to(&mut self, place: RoutePlace, reply: &Reply) {
        self.router.clear();
        self.overlay
            .take_if(|open| matches!(open, Overlay::Router(_)));
        let to = named(&place.to, place.room_name.as_str());
        let state = match reply {
            Reply::Sent { messages } => messages.first().map(|sent| sent.state),
            _ => None,
        };
        let words = match state {
            Some(Delivery::Rejected) => format!("Rejected by {to}: it blocks messages"),
            _ => format!("Sent to {to}"),
        };
        let spot = Spot {
            room: place.room,
            view: View::Messages,
            who: Some(Recipient::Agent(place.to)),
        };
        self.router.sent = Some((Undo::to_open(words), spot));
    }

    /// The Human knows better who gets it, and goes on writing there.
    pub(crate) fn give_unaddressed(&mut self, to: Recipient) {
        let draft = std::mem::take(&mut self.router.draft);
        self.router.clear();
        self.talk.give(&to, draft);
        self.write_to(to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_written_is_there_again_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("window.json");
        let mut router = Router::default();
        router.draft.text = "half a sent".into();
        router.draft.files.push("/a".into());
        router.keep(&path);
        let found = Router::load(&path);
        assert_eq!(found.draft.text, "half a sent");
        assert_eq!(found.draft.files, router.draft.files);
        assert!(!Router::load(&path).is_unsent());
        router.draft.sending = true;
        router.keep(&path);
        assert!(!Router::load(&path).is_unsent());
    }
}
