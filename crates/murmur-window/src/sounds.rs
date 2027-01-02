//! Sounds, which the machine plays and not this window. The window says when the Human
//! is in it, and changes the settings.

use std::time::{Duration, Instant};

use eframe::egui::Context;
use jiff::{Timestamp, tz::TimeZone};
use murmur_proto::{Request, SoundAsk, SoundChange, tomorrow};

use crate::{action::Action, app::App, text};

/// What the Human changed, and what to say once it is so.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Sounding {
    Set(String),
    Test(String),
}

impl Sounding {
    pub fn failed(&self) -> String {
        match self {
            Self::Set(_) => "The sounds are unchanged".into(),
            Self::Test(machine) => format!("{machine} did not play a sound"),
        }
    }

    pub fn succeeded(&self) -> String {
        match self {
            Self::Set(done) => done.clone(),
            Self::Test(machine) => format!("{machine} played a sound"),
        }
    }
}

/// While the Human uses the window, the machine hears of it again after this long.
const AGAIN: Duration = Duration::from_secs(20);

/// What the machine was told about this window.
#[derive(Default)]
pub struct Presence {
    is_front: bool,
    told: Option<Instant>,
}

impl App {
    /// Only when somebody uses the window, or it comes to the front or leaves it. So a
    /// window that nobody uses says nothing.
    pub(crate) fn tell_presence(&mut self, ctx: &Context) {
        let (is_front, is_used) = ctx.input(|input| (input.focused, !input.raw.events.is_empty()));
        let is_known = self.presence.is_front == is_front;
        let is_due =
            is_front && is_used && self.presence.told.is_none_or(|at| at.elapsed() > AGAIN);
        if (is_known && !is_due) || !self.model.is_online() {
            return;
        }
        self.presence = Presence {
            is_front,
            told: Some(Instant::now()),
        };
        // Nobody waits for the answer, so it belongs to no action.
        self.link.ask(Request::Sounds(SoundAsk::Here {
            place: String::new(),
            name: String::new(),
            front: is_front,
            ago: 0,
            ready: true,
        }));
    }

    pub(crate) fn set_sounds(&mut self, change: SoundChange, done: impl Into<String>) {
        let request = Request::Sounds(SoundAsk::Set { change });
        self.act(Action::Sounds(Sounding::Set(done.into())), request);
    }

    /// For an hour, on all machines.
    pub(crate) fn pause_sounds(&mut self) {
        self.pause_until(text::now() + 60 * 60 * 1000);
    }

    pub(crate) fn pause_for(&mut self, minutes: u64) {
        self.pause_until(text::now() + minutes * 60_000);
    }

    pub(crate) fn pause_until_tomorrow(&mut self) {
        let now = Timestamp::now().to_zoned_datetime(TimeZone::system());
        let minute = now.hour() as u16 * 60 + now.minute() as u16;
        self.pause_until(tomorrow(text::now(), minute));
    }

    fn pause_until(&mut self, until: u64) {
        let done = format!("No sound until {}", crate::share::words::end(until));
        self.set_sounds(SoundChange::Pause { until }, done);
    }
}
