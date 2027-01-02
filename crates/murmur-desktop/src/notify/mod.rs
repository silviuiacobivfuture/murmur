//! Telling the Human what happened, through the best channel that works:
//! cursor badge, system notification, status bar, then the next CLI command.

mod cards;
mod channel;
mod dialogs;
mod limits;
mod notice;
mod pending;
mod people;
mod report;
mod roles;
mod shared;
#[cfg(target_os = "linux")]
mod system_linux;
#[cfg(any(not(target_os = "linux"), test))]
#[cfg_attr(target_os = "linux", allow(dead_code))]
mod system_other;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use murmur_core::Popups;
use murmur_proto::{Activity, Failure, Item, NewsKind, PasteInfo, Status};

use crate::{DesktopError, overlay::CardOptions, text::one_line};
use cards::Cards;
#[cfg(not(target_os = "linux"))]
use channel::NoBadge;
use channel::{BadgeChannel, Decide, Missed, SystemChannel};
pub use channel::{Channel, ChannelReport, CursorMode, Decision, OpenWindow, Subject};
use dialogs::Dialogs;
pub(crate) use notice::Notice;
use notice::Titles;
pub(crate) use pending::Pending;

#[cfg(target_os = "linux")]
use system_linux::System;
#[cfg(not(target_os = "linux"))]
use system_other::System;

/// Repeats of one problem within this time are not shown again.
const QUIET: Duration = Duration::from_secs(60);
/// How long the answer to "are notifications paused?" is reused.
const PAUSE_CHECK: Duration = Duration::from_secs(1);

pub struct Options {
    /// The X display for the badge. `None` uses the current one.
    pub display: Option<String>,
    pub cursor: CursorMode,
    /// A private folder shared with [`crate::bar`] and [`take_pending`].
    pub folder: PathBuf,
    /// Opens murmur's window, if this desktop can show it.
    pub window: Option<OpenWindow>,
    /// For murmur's own cards. `None` in a program that ends at once.
    pub cards: Option<CardOptions>,
}

/// Sends every event to the best channel. Calls can take a moment.
pub struct Notifier {
    badge: Box<dyn BadgeChannel>,
    system: Box<dyn SystemChannel>,
    cards: Cards,
    pending: Pending,
    cursor: CursorMode,
    popups: Popups,
    /// Types that the Human turned off.
    hidden: Vec<NewsKind>,
    paused: bool,
    pause_checked: Option<(Instant, bool)>,
    titles: Titles,
    dialogs: Dialogs,
    roles: roles::Told,
    shared: shared::Shared,
    people: people::Told,
    limits: limits::Told,
    /// When each problem was last shown.
    problems: HashMap<String, Instant>,
    /// Why the last pop-up did not come. The notice itself waits elsewhere then.
    missed: Option<Failure>,
}

impl Notifier {
    /// `decide` is called from another thread when the Human answers an approval
    /// request in a system notification.
    pub fn new(options: Options, decide: impl Fn(Decision) + Send + Sync + 'static) -> Self {
        let decide: Decide = Arc::new(decide);
        let window = options.window;
        Self::with(
            platform_badge(options.display.as_deref()),
            Box::new(System::new(decide.clone(), window.clone())),
            Cards::new(options.display, options.cards, decide, window),
            options.cursor,
            &options.folder,
        )
    }

    fn with(
        badge: Box<dyn BadgeChannel>,
        system: Box<dyn SystemChannel>,
        cards: Cards,
        cursor: CursorMode,
        folder: &Path,
    ) -> Self {
        Self {
            badge,
            system,
            cards,
            pending: Pending::new(folder),
            cursor,
            popups: Popups::default(),
            hidden: Vec::new(),
            paused: false,
            pause_checked: None,
            titles: Titles::default(),
            dialogs: Dialogs::default(),
            roles: roles::Told::default(),
            shared: shared::Shared::default(),
            people: people::Told::default(),
            limits: limits::Told::default(),
            problems: HashMap::new(),
            missed: None,
        }
    }

    pub fn set_cursor(&mut self, mode: CursorMode) {
        self.cursor = mode;
        if mode == CursorMode::Off {
            self.badge.hide();
        }
    }

    /// While paused, events wait in the status bar and for the next command.
    /// Approval requests are still sent to the system's notification service,
    /// which applies its own rules.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if paused {
            self.badge.hide();
            self.cards.clear();
        }
    }

    /// Learns the agents' titles and how to notify. Call it whenever the status changed.
    pub fn set_status(&mut self, status: &Status) {
        self.titles = Titles::new(status);
        self.popups = status.popups;
        self.hidden.clone_from(&status.hidden);
    }

    /// Tells the Human about an activity and returns the channels used. Empty if
    /// there is nothing to tell yet.
    pub fn notify(&mut self, activity: &Activity) -> Result<Vec<Channel>, DesktopError> {
        match activity {
            Activity::StatusChanged
            | Activity::HistoryChanged
            | Activity::ContinuePaste
            | Activity::OpenSsh { .. }
            | Activity::Sound { .. } => Ok(Vec::new()),
            Activity::Moved(transfer) if self.hidden.contains(&notice::of_transfer(transfer)) => {
                if transfer.failed {
                    // What is on the card already still has to end.
                    self.progress(transfer, true);
                }
                Ok(Vec::new())
            }
            Activity::Moved(transfer) => {
                let is_on_card = self.progress(transfer, false);
                if self.cursor.covers(transfer.what)
                    && !self.is_paused()
                    && self.badge.moved(transfer).is_ok()
                {
                    return Ok(vec![Channel::CursorBadge]);
                }
                if is_on_card {
                    return Ok(vec![Channel::Card]);
                }
                match notice::transfer(transfer) {
                    Some(notice) => Ok(self.fall_back(&notice)?.into_iter().collect()),
                    None => Ok(Vec::new()),
                }
            }
            Activity::Problem(failure) => {
                let now = Instant::now();
                self.problems
                    .retain(|_, shown| now.duration_since(*shown) < QUIET);
                if self.problems.insert(failure.code.clone(), now).is_some() {
                    return Ok(Vec::new());
                }
                let used = self.fall_back(&notice::problem(failure))?;
                Ok(used.into_iter().collect())
            }
            Activity::ApprovalNeeded(item) => {
                let notice = notice::approval(item, &self.titles, self.popups)
                    .or_else(|| notice::question(item, &self.titles));
                let Some(notice) = notice.map(|notice| self.titles.place(notice)) else {
                    return Ok(Vec::new());
                };
                if self.is_hidden(&notice) {
                    return Ok(Vec::new());
                }
                let mut used = Vec::new();
                if self.cursor == CursorMode::All
                    && !self.is_paused()
                    && self.badge.approval(&item.machine).is_ok()
                {
                    used.push(Channel::CursorBadge);
                }
                // The badge disappears, so it is not enough on its own.
                used.push(match self.pop_up(&notice) {
                    Some(channel) => channel,
                    None => self.leave(&notice)?,
                });
                Ok(used)
            }
        }
    }

    /// Tells the Human that an agent answered them.
    pub fn answer(&mut self, item: &Item) -> Result<Option<Channel>, DesktopError> {
        match notice::answer(item, &self.titles) {
            Some(notice) => self.fall_back(&self.titles.place(notice)),
            None => Ok(None),
        }
    }

    /// Tells the Human that the router answered them or asks back.
    pub fn router(&mut self, item: &Item) -> Result<Option<Channel>, DesktopError> {
        match notice::router(item) {
            Some(notice) => self.fall_back(&notice),
            None => Ok(None),
        }
    }

    /// Asks whether an interrupted paste should continue.
    pub fn paste(&mut self, paste: &PasteInfo) -> Result<Option<Channel>, DesktopError> {
        self.fall_back(&notice::paste(paste))
    }

    /// Tells the Human something that needs no answer.
    pub fn tell(&mut self, title: &str, body: &str) -> Result<Option<Channel>, DesktopError> {
        self.fall_back(&Notice {
            news: None,
            title: title.into(),
            body: one_line(body, 200),
            approval: None,
            asks: false,
        })
    }

    /// As [`Self::tell`], with buttons that save the pasted files.
    pub fn offer_files(
        &mut self,
        title: &str,
        body: &str,
    ) -> Result<Option<Channel>, DesktopError> {
        self.fall_back(&Notice {
            news: None,
            title: one_line(title, 200),
            body: one_line(body, 600),
            approval: Some(Subject::Files),
            asks: true,
        })
    }

    /// Withdraws a question that was answered, here or elsewhere.
    pub fn answered(&mut self, subject: Subject) {
        self.system.close(subject);
        self.cards.close(subject);
    }

    fn is_paused(&mut self) -> bool {
        if self.paused {
            return true;
        }
        if let Some((at, paused)) = self.pause_checked
            && at.elapsed() < PAUSE_CHECK
        {
            return paused;
        }
        let paused = self.system.is_paused();
        self.pause_checked = Some((Instant::now(), paused));
        if paused {
            self.badge.hide();
        }
        paused
    }

    fn pop_up(&mut self, notice: &Notice) -> Option<Channel> {
        if self.popups == Popups::Off {
            return None;
        }
        // While paused, the system applies its own rules, which a box of murmur has not.
        if !self.is_paused() && self.cards.show(notice, self.popups) {
            return Some(Channel::Card);
        }
        match self.system.send(notice, self.popups) {
            Ok(_) => Some(Channel::SystemNotification),
            Err(error) => {
                self.missed = Some(Failure::from(&error));
                // Better in another look than not at all.
                let is_shown = !self.is_paused() && self.cards.show_anyway(notice, self.popups);
                is_shown.then_some(Channel::Card)
            }
        }
    }

    /// Whether the system can show notifications now. Shows none.
    pub fn check_system(&mut self) -> Result<(), DesktopError> {
        self.system.check()
    }

    /// For the log of murmur. Takes it.
    pub fn take_missed(&mut self) -> Option<Failure> {
        self.missed.take()
    }

    fn is_hidden(&self, notice: &Notice) -> bool {
        notice.news.is_some_and(|news| self.hidden.contains(&news))
    }

    /// `None` if the Human does not want this type.
    fn fall_back(&mut self, notice: &Notice) -> Result<Option<Channel>, DesktopError> {
        if self.is_hidden(notice) {
            return Ok(None);
        }
        if !self.is_paused()
            && let Some(channel) = self.pop_up(notice)
        {
            return Ok(Some(channel));
        }
        self.leave(notice).map(Some)
    }

    /// Leaves a notice where the Human will find it.
    fn leave(&self, notice: &Notice) -> Result<Channel, DesktopError> {
        let line = notice.line();
        if self.pending.has_bar() && self.pending.tell_bar(&line).is_ok() {
            return Ok(Channel::StatusBar);
        }
        self.pending.add(&line)?;
        Ok(Channel::NextCommand)
    }
}

/// Title and text about a problem, as a notification has them.
pub fn words(failure: &Failure) -> (String, String) {
    let notice = notice::problem(failure);
    (notice.title, notice.body)
}

/// Takes the notices that no other channel could show. Every CLI command should
/// print them, on standard error, before its own output.
pub fn take_pending(folder: &Path) -> Result<Vec<String>, DesktopError> {
    Pending::new(folder).take()
}

#[cfg(target_os = "linux")]
mod badge_x11;
#[cfg(target_os = "linux")]
use badge_x11::platform_badge;

#[cfg(not(target_os = "linux"))]
fn platform_badge(_display: Option<&str>) -> Box<dyn BadgeChannel> {
    Box::new(NoBadge)
}

#[cfg(test)]
mod tests;
