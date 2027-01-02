//! Backups of this machine, bringing one back, and a machine that is lost: what was asked,
//! and what becomes of it.

use std::time::{Duration, Instant};

use murmur_core::Label;
use murmur_proto::{BackupAsk, BackupReply, BackupState, Failure, Reply, Request};

use crate::{
    action::Action,
    app::App,
    overlays::{
        Overlay,
        backup::{BackupSheet, What},
    },
};

/// How long the list in the settings counts.
const FRESH: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backing {
    Show,
    Make,
    Auto,
    Look,
    Restore,
    LookLost(Label),
    Lost(Label),
}

impl Backing {
    pub fn failed(&self) -> String {
        match self {
            Self::Show => "The backups are not known".into(),
            Self::Make => "No backup was made".into(),
            Self::Auto => "The automatic backups are unchanged".into(),
            Self::Look => "The backup was not read".into(),
            Self::Restore => "The backup was not brought back".into(),
            Self::LookLost(machine) => format!("What {machine} has is not known"),
            Self::Lost(machine) => format!("{machine} was not removed"),
        }
    }

    /// Said only if the sheet was closed before the answer came.
    pub fn succeeded(&self) -> String {
        match self {
            Self::Make => "The backup is ready".into(),
            Self::Auto => "The automatic backups are changed".into(),
            Self::Restore => "The backup is back".into(),
            Self::Lost(machine) => format!("{machine} left all your machines and rooms"),
            Self::Show | Self::Look | Self::LookLost(_) => String::new(),
        }
    }
}

/// What the settings show of them.
#[derive(Default)]
pub struct Backup {
    pub state: Option<BackupState>,
    pub failure: Option<Failure>,
    asked: Option<Instant>,
}

impl Backup {
    /// The next look asks again.
    pub fn is_stale(&mut self) {
        self.asked = None;
    }
}

impl App {
    /// Asks for the backups, but not in each frame.
    pub(crate) fn look_at_backups(&mut self) {
        let is_fresh = self.backup.asked.is_some_and(|at| at.elapsed() < FRESH);
        if is_fresh || self.model.blocked().is_some() {
            return;
        }
        self.backup.asked = Some(Instant::now());
        self.act(
            Action::Backup(Backing::Show),
            Request::Backup(BackupAsk::Show),
        );
    }

    pub(crate) fn open_backup(&mut self, what: What) {
        let sheet = BackupSheet::new(what, self);
        self.overlay = Some(Overlay::Backup(Box::new(sheet)));
    }

    /// Returns what is left to tell where problems are told.
    pub(crate) fn backup_refused(&mut self, what: &Backing, failure: Failure) -> Option<Failure> {
        if *what == Backing::Show {
            self.backup.failure = Some(failure);
            return None;
        }
        match &mut self.overlay {
            Some(Overlay::Backup(sheet)) if sheet.asked_for(what) => {
                sheet.refused(failure);
                None
            }
            _ => (!what.succeeded().is_empty()).then_some(failure),
        }
    }

    /// Returns whether there is something to say.
    pub(crate) fn backup_done(&mut self, what: &Backing, reply: Reply) -> bool {
        let Reply::Backup(reply) = reply else {
            return false;
        };
        if let BackupReply::State(state) = reply {
            (self.backup.state, self.backup.failure) = (Some(state), None);
            if *what != Backing::Auto {
                return false;
            }
            self.overlay
                .take_if(|open| matches!(open, Overlay::Backup(sheet) if sheet.asked_for(what)));
            return true;
        }
        self.backup.is_stale();
        match &mut self.overlay {
            Some(Overlay::Backup(sheet)) if sheet.asked_for(what) => {
                sheet.answered(reply);
                false
            }
            _ => !what.succeeded().is_empty(),
        }
    }
}
