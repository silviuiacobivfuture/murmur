//! The way to share a room, in four steps: who, what and where, how long, and what can go
//! wrong. Nothing happens before the last one, and that needs the murmur password.

mod last;
mod steps;

use std::collections::BTreeSet;

use eframe::egui::{Key, ScrollArea, Ui};
use murmur_core::Label;
use murmur_proto::{
    Danger, Failure, LoginAsk, MachineInfo, Request, Secret, ShareAsk, ShareInfo, ShareLevel,
};

pub(super) use self::{
    last::{explain, has_password, refusal},
    steps::{about, choice, one, tick},
};
use super::{Next, Overlay, length, pin};
use crate::{
    app::App,
    kit::{self, Button},
    overlays::invite::Invite,
    share::Sharing,
    theme,
    views::humans,
};

const LAST: u8 = 4;
const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;

/// For whom it is.
#[derive(Clone, PartialEq, Eq)]
enum Whom {
    Known(Label),
    /// They are invited first.
    New,
}

/// For how long.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Time {
    /// As it is now.
    Kept,
    Hour,
    Hours,
    Week,
    Open,
    /// As it is written in the field.
    Other,
}

impl Time {
    const ALL: [Self; 5] = [Self::Hour, Self::Hours, Self::Week, Self::Open, Self::Other];

    fn millis(self) -> Option<u64> {
        match self {
            Self::Hour => Some(HOUR),
            Self::Hours => Some(8 * HOUR),
            Self::Week => Some(7 * 24 * HOUR),
            Self::Open | Self::Kept | Self::Other => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Hour => "1 hour",
            Self::Hours => "8 hours",
            Self::Week => "7 days",
            Self::Open | Self::Kept => "Until I end it",
            Self::Other => length::OTHER,
        }
    }

    /// At the end of what the button does.
    fn words(self) -> &'static str {
        match self {
            Self::Hour => "for 1 hour",
            Self::Hours => "for 8 hours",
            Self::Week => "for 7 days",
            Self::Open => "until you end it",
            Self::Kept => "until the same time",
            Self::Other => "for another time",
        }
    }
}

pub struct Give {
    step: u8,
    /// Where it began: after the first one if the person is known already.
    first: u8,
    whom: Option<Whom>,
    /// The access that they have now.
    from: Option<ShareInfo>,
    level: ShareLevel,
    /// Ticked one by one. Only where there is no choice, it is made already.
    machines: BTreeSet<Label>,
    time: Time,
    /// Another time, as it was typed.
    other: String,
    trusted: Vec<Danger>,
    typed: String,
    password: String,
    failure: Option<Failure>,
    is_waiting: bool,
    /// What is chosen gets the keys once it is drawn.
    focus: bool,
}

/// The machines of this Human in the shown room.
fn own(app: &App) -> Vec<&MachineInfo> {
    let status = app.model.status.as_ref();
    let all = status.into_iter().flat_map(|status| &status.machines);
    all.filter(|one| !one.is_foreign).collect()
}

impl Give {
    /// With a name it begins at what they may do.
    pub fn new(app: &App, name: Option<&Label>) -> Self {
        let from = name.and_then(|name| app.shares.given_to(&app.here(), name));
        let own: BTreeSet<_> = own(app).iter().map(|one| one.name.clone()).collect();
        let machines = match from {
            Some(from) => {
                let all = from.machines.iter().filter(|one| own.contains(*one));
                all.cloned().collect()
            }
            None if own.len() == 1 => own,
            None => BTreeSet::new(),
        };
        let step = if name.is_some() { 2 } else { 1 };
        Self {
            step,
            first: step,
            whom: name.cloned().map(Whom::Known),
            level: from.map_or_else(ShareLevel::default, |from| from.level),
            machines,
            time: if from.is_some() {
                Time::Kept
            } else {
                Time::Hours
            },
            other: String::new(),
            trusted: from.map(|from| from.trusted.clone()).unwrap_or_default(),
            from: from.cloned(),
            typed: String::new(),
            password: String::new(),
            failure: None,
            is_waiting: false,
            focus: true,
        }
    }

    fn name(&self) -> &str {
        match &self.whom {
            Some(Whom::Known(name)) => name.as_str(),
            _ => "",
        }
    }

    fn is_serious(&self) -> bool {
        self.level != ShareLevel::View
    }

    /// Whether the name of the person was typed, which only full access asks for.
    fn is_named(&self) -> bool {
        self.level != ShareLevel::Full
            || self.typed.trim().to_lowercase() == self.name().to_lowercase()
    }

    /// What is missing before the next step.
    fn missing(&self) -> Option<String> {
        match self.step {
            _ if self.is_waiting => Some("Working on it".into()),
            1 if self.whom.is_none() => Some("Choose a person first".into()),
            2 if self.machines.is_empty() => Some("Choose at least one machine".into()),
            3 if self.time == Time::Other && length::read(&self.other).is_none() => {
                Some(length::MISSING.into())
            }
            LAST if !self.is_named() => Some(format!("Type {} first", self.name())),
            LAST if self.password.is_empty() => Some("Enter your murmur password first".into()),
            _ => None,
        }
    }

    fn turn(&mut self, step: u8) {
        self.step = step;
        self.failure = None;
        self.typed.clear();
        self.password.clear();
        self.focus = true;
    }

    /// What the last button does, in words.
    fn label(&self) -> String {
        let name = self.name();
        let gives = match self.level {
            ShareLevel::View => format!("Let {name} view"),
            ShareLevel::Answer => format!("Let {name} view and answer"),
            ShareLevel::Full => format!("Give {name} full access"),
        };
        let is_open = self.from.as_ref().is_some_and(|from| from.until.is_none());
        let time = match self.time {
            Time::Kept if is_open => Time::Open,
            time => time,
        };
        match length::read(&self.other).filter(|_| time == Time::Other) {
            Some((_, words)) => format!("{gives} for {words}"),
            None => format!("{gives} {}", time.words()),
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let title = match &self.from {
            Some(_) => format!("Change the access of {}", self.name()),
            None => "Share this room".into(),
        };
        let (at, all) = (self.step - self.first + 1, LAST - self.first + 1);
        let room = app.room_called(&app.here());
        kit::details(ui, format!("Step {at} of {all} · room {room}"));
        if super::title(ui, &title) {
            return Next::Close;
        }
        let is_last = self.step == LAST;
        let is_small = theme::is_small(ui);
        let rows = if is_last && is_small { 2.0 } else { 1.0 };
        let below = rows * (theme::control(ui) + 8.0) + 20.0;
        let mut goes_on =
            ui.input(|input| input.key_pressed(Key::Enter) && input.modifiers.is_none() && is_last);
        ScrollArea::vertical()
            .id_salt(("give", self.step))
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                // Rings and surfaces go a little beyond the words.
                kit::indented(ui, 8.0, |ui| {
                    ui.set_max_width(ui.available_width() - 8.0);
                    match self.step {
                        1 => self.persons(app, ui),
                        2 => self.levels(app, ui),
                        3 => self.times(ui),
                        _ => goes_on &= self.last(app, ui),
                    }
                });
            });
        let missing = self.missing();
        let blocked = app.model.blocked().or(missing.as_deref());
        let label = if is_last { self.label() } else { "Next".into() };
        let mut next = Button::new(&label).primary().blocked(blocked);
        if is_last && self.is_serious() {
            next = next.grave();
        }
        if is_last && is_small {
            next = next.wide();
        }
        let back = match self.step > self.first {
            true => Button::new("Back").blocked(self.is_waiting.then_some("Working on it")),
            false => Button::new("Cancel"),
        };
        let (is_on, is_back) = match is_last && is_small {
            true => (ui.add(next).clicked(), ui.add(back).clicked()),
            false => kit::controls(ui, |ui| {
                kit::right(ui, |ui| (ui.add(next).clicked(), ui.add(back).clicked()))
            }),
        };
        if is_back {
            if self.step == self.first {
                return Next::Close;
            }
            self.turn(self.step - 1);
        } else if (is_on || goes_on) && blocked.is_none() {
            self.go_on(app, ui);
        }
        Next::Stay
    }

    fn go_on(&mut self, app: &mut App, ui: &Ui) {
        if self.whom == Some(Whom::New) {
            let own = humans::own_name(app);
            pin::before(app, Overlay::Invite(Invite::human(own)));
            return;
        }
        if self.step < LAST {
            self.turn(self.step + 1);
            return ui.ctx().request_repaint();
        }
        let Some(Whom::Known(with)) = self.whom.clone() else {
            return;
        };
        // It is held no longer than needed.
        let password = Secret(std::mem::take(&mut self.password));
        (self.failure, self.is_waiting) = (None, true);
        let proof = Request::Login(LoginAsk::In {
            password,
            once: false,
        });
        app.act(Sharing::Password(with).into(), proof);
    }

    /// `None` if the time is not clear. Without one, the access would have no end.
    fn ask(&self, with: Label) -> Option<ShareAsk> {
        let now = crate::text::now();
        let until = self.from.as_ref().and_then(|from| from.until);
        let trusted = match self.level {
            ShareLevel::Full => self.trusted.clone(),
            _ => Vec::new(),
        };
        Some(ShareAsk::Give {
            with,
            level: self.level,
            machines: self.machines.iter().cloned().collect(),
            millis: match self.time {
                Time::Kept => until.map(|until| until.saturating_sub(now)),
                Time::Other => Some(length::read(&self.other)?.0),
                time => time.millis(),
            },
            trusted,
        })
    }

    pub fn refused(&mut self, failure: Failure) {
        self.is_waiting = false;
        self.failure = Some(failure);
        self.focus = true;
    }
}

/// The password was right, so the access is given on the same connection.
pub fn proved(app: &mut App) {
    let Some(Overlay::Give(sheet)) = &app.overlay else {
        // The Human left the sheet meanwhile, so nothing is given.
        return;
    };
    let Some(Whom::Known(with)) = sheet.whom.clone().filter(|_| sheet.is_waiting) else {
        return;
    };
    let (level, Some(ask)) = (sheet.level, sheet.ask(with.clone())) else {
        return;
    };
    app.act(Sharing::Give(with, level).into(), Request::Share(ask));
}

impl App {
    pub(crate) fn open_give(&mut self, name: Option<&Label>) {
        self.overlay = Some(Overlay::Give(Box::new(Give::new(self, name))));
    }
}
