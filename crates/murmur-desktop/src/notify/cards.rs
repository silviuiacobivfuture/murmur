//! What murmur shows by itself: its own boxes, and the card with the files on their way.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use murmur_core::Popups;
use murmur_proto::{BoxStyle, Moving, ScreenSettings, Transfer, TransferAsk};

use super::{Decide, Decision, Missed, Notice, Notifier, OpenWindow, Subject};
use crate::{
    DesktopError,
    overlay::{BoxCard, CardOptions, Command, Overlay, Press, Progress},
    text::one_line,
};

/// A desktop that cannot show cards is not asked again and again.
const RETRY: Duration = Duration::from_secs(60);
/// How often a notification of the system says how far the files are.
const SAY: Duration = Duration::from_secs(3);

pub(super) trait CardChannel: Send {
    fn tell(&mut self, command: Command);
    /// Whether the box is on the screen now.
    fn show(&mut self, card: BoxCard) -> bool;
    fn is_away(&self) -> bool;
}

impl CardChannel for Overlay {
    fn tell(&mut self, command: Command) {
        Self::tell(self, command);
    }
    fn show(&mut self, card: BoxCard) -> bool {
        Self::show(self, card)
    }
    fn is_away(&self) -> bool {
        Self::is_away(self)
    }
}

/// Who tells the Human about a transfer.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Told {
    /// The card does, also how it ends.
    Card,
    /// This desktop has no card. A notification of the system may say this.
    Words(String, String),
    /// Nothing moves any more, so those words can go.
    Ended,
    Nobody,
}

pub(super) struct Cards {
    /// `None` in a process that ends at once, which would take its cards with it.
    options: Option<CardOptions>,
    display: Option<String>,
    pressed: Arc<dyn Fn(Press) + Send + Sync>,
    has_window: bool,
    pub settings: ScreenSettings,
    pub link: Option<Box<dyn CardChannel>>,
    failed: Option<Instant>,
    /// The room that the news is from.
    pub room: String,
    /// The same as on the card, to know what it tells.
    progress: Progress,
    said: Option<Instant>,
}

impl Cards {
    pub fn new(
        display: Option<String>,
        options: Option<CardOptions>,
        decide: Decide,
        window: Option<OpenWindow>,
    ) -> Self {
        let files = options.as_ref().map(|options| options.files.clone());
        let has_window = window.is_some();
        let pressed = move |press| match press {
            Press::Decide { subject, allow } => decide(Decision { subject, allow }),
            Press::Open => {
                if let Some(window) = &window {
                    window();
                }
            }
            Press::Stop(file) => {
                if let Some(files) = &files {
                    files(file.room, TransferAsk::Cancel { id: file.id });
                }
            }
            Press::Again(file) => {
                if let Some(files) = &files {
                    files(file.room, TransferAsk::Again { id: file.id });
                }
            }
            // These concern only the cards themselves.
            Press::Close { .. } | Press::StopAll | Press::Seen => {}
        };
        Self {
            settings: options.as_ref().map(|one| one.settings).unwrap_or_default(),
            options,
            display,
            pressed: Arc::new(pressed),
            has_window,
            link: None,
            failed: None,
            room: String::new(),
            progress: Progress::default(),
            said: None,
        }
    }

    pub fn set(&mut self, settings: ScreenSettings) {
        if self.settings == settings {
            return;
        }
        self.settings = settings;
        if let Some(link) = &mut self.link {
            link.tell(Command::Set { settings });
        }
    }

    fn link(&mut self) -> Result<&mut dyn CardChannel, DesktopError> {
        let none = || DesktopError::NoDisplay("this command ends at once".into());
        if self.link.is_none() {
            let options = self.options.as_ref().ok_or_else(none)?;
            if self.failed.is_some_and(|at| at.elapsed() < RETRY) {
                return Err(DesktopError::NoPlaces);
            }
            let options = CardOptions {
                settings: self.settings,
                ..options.clone()
            };
            let started = Overlay::start(self.display.as_deref(), &options, self.pressed.clone());
            match started {
                Ok(overlay) => self.link = Some(Box::new(overlay)),
                Err(error) => {
                    self.failed = Some(Instant::now());
                    return Err(error);
                }
            }
        }
        match &mut self.link {
            Some(link) => Ok(link.as_mut()),
            None => Err(none()),
        }
    }

    /// Returns whether the Human can see it. If not, the system has to show it.
    pub fn show(&mut self, notice: &Notice, popups: Popups) -> bool {
        self.settings.style == BoxStyle::Murmur && self.show_anyway(notice, popups)
    }

    /// Also if the Human chose the notifications of the system, for when those fail.
    pub fn show_anyway(&mut self, notice: &Notice, popups: Popups) -> bool {
        let subject = notice.approval;
        let buttons = subject.filter(|_| popups == Popups::Buttons);
        let buttons = buttons.and_then(Subject::labels);
        let card = BoxCard {
            title: notice.title.clone(),
            body: notice.body.clone(),
            subject,
            buttons: buttons.map(|(yes, no)| (yes.into(), no.into())),
            asks: notice.asks,
            opens: self.has_window,
        };
        self.link().is_ok_and(|link| link.show(card))
    }

    pub fn close(&mut self, subject: Subject) {
        if let Some(link) = &mut self.link {
            link.tell(Command::Close { subject });
        }
    }

    /// Takes everything away.
    pub fn clear(&mut self) {
        self.progress.clear();
        if let Some(link) = &mut self.link {
            link.tell(Command::Clear);
        }
    }

    pub fn sample(&mut self) -> Result<(), DesktopError> {
        // The Human waits for it, so it is tried again.
        self.failed = None;
        self.link()?.tell(Command::Sample);
        Ok(())
    }

    /// `quiet`: the Human does not want to hear about a fault.
    pub fn moved(&mut self, transfer: &Transfer, quiet: bool) -> Told {
        if transfer.what != Moving::File || !self.settings.progress || self.options_missing() {
            return Told::Nobody;
        }
        let now = Instant::now();
        let room = self.room.clone();
        self.progress.apply(&room, transfer, quiet, now);
        let is_shown = self.progress.is_shown(now);
        if transfer.failed {
            // It stays on the card until the Human saw it, but here it is told.
            self.progress.end(&room, transfer.id);
        }
        if let Ok(link) = self.link() {
            link.tell(Command::Moved {
                room,
                transfer: Box::new(transfer.clone()),
                quiet,
            });
            return match is_shown && !link.is_away() {
                true => Told::Card,
                false => Told::Nobody,
            };
        }
        if !self.progress.is_moving() {
            return match self.said.take() {
                Some(_) => Told::Ended,
                None => Told::Nobody,
            };
        }
        if !is_shown || self.said.is_some_and(|said| said.elapsed() < SAY) {
            return Told::Nobody;
        }
        self.said = Some(now);
        let (title, detail) = self.progress.words(now);
        Told::Words(title, detail)
    }

    fn options_missing(&self) -> bool {
        self.options.is_none() && self.link.is_none()
    }

    /// For `murmur doctor`.
    pub fn check(&mut self) -> Result<(), Missed> {
        if self.settings.style != BoxStyle::Murmur {
            return Err(Missed::new(
                "you chose the notifications of the system",
                "nothing to do; for murmur's own, run `murmur notifications style murmur`",
            ));
        }
        let possible = crate::overlay::is_possible(self.display.as_deref());
        possible.map_err(|error| Missed::from(&error))
    }
}

impl Notifier {
    /// Who shows the boxes, and where they and the files are on the screen.
    pub fn set_screen(&mut self, settings: ScreenSettings) {
        self.cards.set(settings);
    }

    /// The room that the next news is from, as the buttons need it.
    pub fn in_room(&mut self, room: &str) {
        self.cards.room = room.to_owned();
    }

    /// The daemon ended, so nobody tells how what moves now ends.
    pub fn lost(&mut self) {
        self.cards.clear();
        self.system.progress(None);
    }

    /// Shows for a moment where the boxes and the files are.
    pub fn sample(&mut self) -> Result<(), DesktopError> {
        self.cards.sample()
    }

    /// Shows a box of murmur for a program that ends at once. `false`: that program has to
    /// tell it in another way.
    /// `anyway`: also if the Human chose the notifications of the system, which failed.
    pub fn show_for(&mut self, title: &str, body: &str, anyway: bool) -> bool {
        let notice = Notice {
            news: None,
            title: one_line(title, 200),
            // Two lines at most come from there.
            body: one_line(body, 600),
            approval: None,
            asks: false,
        };
        if self.is_paused() {
            return false;
        }
        match anyway {
            true => self.cards.show_anyway(&notice, self.popups),
            false => self.cards.show(&notice, self.popups),
        }
    }

    /// Tells about a file on its way. Returns whether the card does it.
    pub(super) fn progress(&mut self, transfer: &Transfer, quiet: bool) -> bool {
        if self.is_paused() {
            self.cards.clear();
            self.system.progress(None);
            return false;
        }
        match self.cards.moved(transfer, quiet) {
            Told::Card => return true,
            Told::Words(title, detail) if self.popups != Popups::Off => {
                self.system.progress(Some((&title, &detail)));
            }
            Told::Ended => self.system.progress(None),
            Told::Words(..) | Told::Nobody => {}
        }
        false
    }
}
