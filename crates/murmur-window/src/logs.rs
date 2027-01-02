//! What the window knows of the log: the records of all own machines, and how the machines
//! are. It is read while somebody looks, and forgotten when the screen is left. Nothing of
//! it is ever stored here.

mod answers;
pub mod list;
pub mod words;

use std::{
    collections::{BTreeSet, HashMap},
    time::{Duration, Instant},
};

use eframe::egui::Context;
use murmur_core::Label;
use murmur_proto::{Failure, LogAsk, LogLevel, LogLook, LogPart, LogWanted, Request, Secret};

use self::list::{Entry, Key, Kind, List, PAGE};
use crate::{
    app::{App, View},
    text,
};

const FOLLOW: Duration = Duration::from_secs(5);
const LOOK: Duration = Duration::from_secs(10);
/// Each letter would be a question to every machine.
const RESTED: Duration = Duration::from_millis(400);
/// Two machines never tell at the same moment.
const OVERLAP: u64 = 60_000;
/// Before and after an event.
pub const AROUND: u64 = 30_000;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Tab {
    #[default]
    Events,
    Machines,
    Reach,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Filter {
    pub machine: Option<Label>,
    pub part: Option<LogPart>,
    pub level: LogLevel,
    /// How far back, 0 for all.
    pub time: u64,
    pub text: String,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            machine: None,
            part: None,
            level: LogLevel::Info,
            time: words::TIMES[1].0,
            text: String::new(),
        }
    }
}

/// What all machines did around one event.
pub struct Around {
    pub at: u64,
    pub key: Key,
    pub list: List,
}

enum Asked {
    Open,
    Page(Option<u64>),
    Follow,
    Look,
    Nothing,
}

#[derive(Default)]
pub struct Logs {
    pub tab: Tab,
    room: Option<String>,
    pub is_open: bool,
    /// It was open, and the daemon closed it.
    pub is_over: bool,
    pub password: String,
    pub focus: bool,
    pub failure: Option<Failure>,
    pub filter: Filter,
    /// Every machine that was in an answer, to choose from.
    pub names: BTreeSet<Label>,
    list: List,
    pub around: Option<Around>,
    /// The list is not at its top.
    pub is_scrolled: bool,
    pub to_top: bool,
    /// This one is brought into view once it is there.
    pub reveal: Option<Key>,
    pub look: Option<LogLook>,
    pub look_failure: Option<Failure>,
    pub day: bool,
    looked: Option<Instant>,
    followed: Option<Instant>,
    typed: Option<Instant>,
    /// By the clock: from when on something can be new.
    since: u64,
    asked: HashMap<u64, Asked>,
}

impl Logs {
    pub fn list(&self) -> &List {
        self.around
            .as_ref()
            .map_or(&self.list, |around| &around.list)
    }

    pub fn list_mut(&mut self) -> &mut List {
        match &mut self.around {
            Some(around) => &mut around.list,
            None => &mut self.list,
        }
    }

    pub fn is_opening(&self) -> bool {
        self.asked.values().any(|one| matches!(one, Asked::Open))
    }

    fn is_asked(&self, is_it: impl Fn(&Asked) -> bool) -> bool {
        self.asked.values().any(is_it)
    }

    /// Answers to earlier questions are of no use any more.
    fn drop_reads(&mut self) {
        for asked in self.asked.values_mut() {
            if matches!(asked, Asked::Page(_) | Asked::Follow) {
                *asked = Asked::Nothing;
            }
        }
    }

    fn shut(&mut self) {
        self.drop_reads();
        (self.is_open, self.is_over, self.focus) = (false, true, true);
        (self.list, self.around) = (List::default(), None);
    }

    pub fn show_held(&mut self) {
        self.list.show_held();
        (self.to_top, self.is_scrolled) = (true, false);
    }

    /// Another hour or day is shown from now on.
    pub fn choose_day(&mut self, day: bool) {
        (self.day, self.look, self.looked) = (day, None, None);
        self.look_failure = None;
        for asked in self.asked.values_mut() {
            if matches!(asked, Asked::Look) {
                *asked = Asked::Nothing;
            }
        }
    }

    pub fn look_again(&mut self) {
        (self.looked, self.look_failure) = (None, None);
    }
}

impl App {
    /// Opens the log at one of its parts. A machine shows its own records.
    pub(crate) fn open_log(&mut self, tab: Tab, machine: Option<Label>) {
        self.overlay = None;
        self.go(View::Log);
        self.logs.tab = tab;
        if let Some(machine) = machine {
            self.logs.filter.machine = Some(machine);
            self.read_log();
        }
    }

    /// Runs in every frame before it is drawn: forgets, and asks for what is missing.
    pub(crate) fn tend_logs(&mut self, ctx: &Context) {
        if self.view != View::Log || self.logs.room != self.room {
            self.leave_log();
            if self.view != View::Log {
                return;
            }
            self.logs.room.clone_from(&self.room);
        }
        let is_hidden = ctx.input(|input| input.viewport().visible() == Some(false));
        if is_hidden || !self.model.is_online() || self.model.status.is_none() || !self.has_view() {
            return;
        }
        let is_due = |last: Option<Instant>, pause| last.is_none_or(|at| at.elapsed() >= pause);
        let logs = &self.logs;
        if logs.tab != Tab::Events {
            let is_asked = logs.is_asked(|one| matches!(one, Asked::Look));
            let is_due = is_due(logs.looked, LOOK) && !is_asked && !self.model.is_locked();
            if is_due {
                let ask = LogAsk::Look { day: logs.day };
                self.logs.looked = Some(Instant::now());
                self.ask_log(ask, Asked::Look);
            }
            ctx.request_repaint_after(LOOK);
            return;
        }
        if !logs.is_open {
            return;
        }
        if let Some(typed) = logs.typed {
            match RESTED.checked_sub(typed.elapsed()) {
                Some(left) => ctx.request_repaint_after(left),
                None => self.read_log(),
            }
            return;
        }
        let list = &logs.list;
        let is_resting = logs.around.is_none() && list.is_loaded && list.busy.is_none();
        let is_asked = logs.is_asked(|one| matches!(one, Asked::Follow));
        if is_resting && !is_asked && is_due(logs.followed, FOLLOW) {
            let since = self
                .logs
                .since
                .saturating_sub(OVERLAP)
                .max(self.log_since());
            let wanted = LogWanted {
                since: since.max(1),
                ..self.log_wanted()
            };
            (self.logs.followed, self.logs.since) = (Some(Instant::now()), text::now());
            self.ask_read(wanted, true, Asked::Follow);
        }
        ctx.request_repaint_after(FOLLOW);
    }

    fn ask_log(&mut self, ask: LogAsk, asked: Asked) {
        if let Some(id) = self.link.ask(Request::Log(ask)) {
            self.logs.asked.insert(id, asked);
        }
    }

    /// Who leaves the screen has to type the password again.
    fn leave_log(&mut self) {
        let logs = &mut self.logs;
        // Whoever comes back types at once.
        logs.focus = true;
        let is_clean = !logs.is_open && logs.looked.is_none() && logs.asked.is_empty();
        if is_clean && logs.password.is_empty() && !logs.is_over && logs.failure.is_none() {
            return;
        }
        let must_close = logs.is_open || logs.is_opening();
        *logs = Logs {
            tab: logs.tab,
            filter: std::mem::take(&mut logs.filter),
            names: std::mem::take(&mut logs.names),
            day: logs.day,
            focus: true,
            ..Logs::default()
        };
        if must_close {
            self.ask_log(LogAsk::Close, Asked::Nothing);
        }
    }

    pub(crate) fn unlock_log(&mut self) {
        let password = Secret(std::mem::take(&mut self.logs.password));
        self.logs.failure = None;
        self.ask_log(LogAsk::Open { password }, Asked::Open);
    }

    fn log_wanted(&self) -> LogWanted {
        let logs = &self.logs;
        if logs.around.is_some() {
            return LogWanted {
                level: Some(LogLevel::Detail),
                limit: PAGE,
                ..LogWanted::default()
            };
        }
        LogWanted {
            parts: logs.filter.part.into_iter().collect(),
            level: Some(logs.filter.level),
            text: logs.filter.text.trim().to_owned(),
            limit: PAGE,
            ..LogWanted::default()
        }
    }

    fn log_since(&self) -> u64 {
        match (&self.logs.around, self.logs.filter.time) {
            (Some(around), _) => around.at.saturating_sub(AROUND),
            (None, 0) => 0,
            (None, time) => text::now().saturating_sub(time),
        }
    }

    fn ask_read(&mut self, wanted: LogWanted, follow: bool, asked: Asked) {
        let machine = self.logs.filter.machine.clone();
        let machines = machine.filter(|_| self.logs.around.is_none());
        let ask = LogAsk::Read {
            machines: machines.into_iter().collect(),
            wanted,
            follow,
        };
        self.ask_log(ask, asked);
    }

    /// From the start, with the filters of now.
    pub(crate) fn read_log(&mut self) {
        self.logs.typed = None;
        if !self.logs.is_open {
            return;
        }
        self.logs.drop_reads();
        *self.logs.list_mut() = List::default();
        (self.logs.since, self.logs.followed) = (text::now(), Some(Instant::now()));
        let until = self.logs.around.as_ref().map(|around| around.at + AROUND);
        self.read_page(Kind::First, until);
    }

    pub(crate) fn read_older(&mut self) {
        let list = self.logs.list();
        let is_ready = list.is_loaded && !list.is_end && list.busy.is_none();
        if self.logs.is_open && is_ready && self.model.is_online() {
            self.read_page(Kind::Older, Some(self.logs.list().horizon));
        }
    }

    fn read_page(&mut self, kind: Kind, until: Option<u64>) {
        let wanted = LogWanted {
            since: self.log_since(),
            until: until.unwrap_or(0),
            ..self.log_wanted()
        };
        let list = self.logs.list_mut();
        (list.busy, list.failure) = (Some(kind), None);
        self.ask_read(wanted, false, Asked::Page(until));
    }

    /// Reads once nothing more was typed for a moment.
    pub(crate) fn log_typed(&mut self) {
        self.logs.typed = Some(Instant::now());
    }

    /// What all machines did at that moment. The list of before stays as it was.
    pub(crate) fn show_around(&mut self, entry: &Entry) {
        self.logs.around = Some(Around {
            at: entry.at,
            key: entry.key.clone(),
            list: List::default(),
        });
        self.logs.list.busy = None;
        self.logs.reveal = Some(entry.key.clone());
        self.read_log();
    }

    pub(crate) fn leave_around(&mut self) {
        self.logs.drop_reads();
        self.logs.reveal = self.logs.around.take().map(|around| around.key);
    }
}
