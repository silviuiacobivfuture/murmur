//! The one password of the Human and their machines: what is done about them, and what
//! becomes of it.

use eframe::egui::Context;
use murmur_client::ClientError;
use murmur_core::Label;
use murmur_proto::{Failure, LoginAsk, LoginInfo, LoginReply, Reply, Request, Status};

use crate::{
    action::Action,
    app::{App, View},
    kit,
    overlays::{
        Overlay,
        own::{OwnSheet, What},
    },
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Own {
    /// Ends the login of this window, or every one on this machine.
    Out {
        everywhere: bool,
    },
    Find,
    Join,
    Rooms,
    Enter,
    Remove(Label),
    Forgot,
    Stop,
}

impl Own {
    pub fn failed(&self) -> String {
        match self {
            Self::Out { .. } => "You are still logged in".into(),
            Self::Find => "Your other machines were not found".into(),
            Self::Join => "This machine is not one of your machines yet".into(),
            Self::Rooms => "Your rooms are not known".into(),
            Self::Enter => "This machine did not come into the rooms".into(),
            Self::Remove(machine) => format!("{machine} was not removed"),
            Self::Forgot => "The password is unchanged".into(),
            Self::Stop => "The new password still waits".into(),
        }
    }

    pub fn succeeded(&self) -> String {
        match self {
            Self::Out { everywhere: false } => "You are logged out in this window".into(),
            Self::Out { .. } => {
                "You are logged out in every terminal and window of this machine".into()
            }
            Self::Forgot => {
                "The new password counts in 24 hours. Leave murmur running until then".into()
            }
            Self::Stop => "No new password waits any more. The one of now stays".into(),
            // Only if their sheet was closed before, and else that says it.
            Self::Join => "This machine is one of your machines now".into(),
            Self::Enter => "The rooms of this machine are chosen".into(),
            Self::Remove(machine) => format!("{machine} left all your machines and rooms"),
            Self::Find | Self::Rooms => String::new(),
        }
    }
}

pub fn login(status: Option<&Status>) -> Option<&LoginInfo> {
    status?.login.as_ref()
}

/// Whether the login of this window may have ended with a request.
pub fn ends_login(request: &Request, result: &Result<Reply, ClientError>) -> bool {
    matches!(request, Request::Login(LoginAsk::Out { .. })) && result.is_ok()
}

impl App {
    pub(crate) fn open_own(&mut self, what: What) {
        let sheet = OwnSheet::new(what, self.model.status.as_deref());
        self.overlay = Some(Overlay::Own(Box::new(sheet)));
    }

    /// The part of the settings about it.
    pub(crate) fn open_password(&mut self, ctx: &Context) {
        self.overlay = None;
        self.go(View::Settings);
        kit::go_to(ctx, "settings", "password");
    }

    pub(crate) fn log_out(&mut self, everywhere: bool) {
        let ask = Request::Login(LoginAsk::Out { everywhere });
        self.act(Action::Own(Own::Out { everywhere }), ask);
    }

    /// Returns what is left to tell where problems are told.
    pub(crate) fn own_refused(&mut self, own: &Own, failure: Failure) -> Option<Failure> {
        let Some(Overlay::Own(sheet)) = &mut self.overlay else {
            // The sheet was closed before the answer came.
            return (!matches!(own, Own::Find | Own::Rooms)).then_some(failure);
        };
        match own {
            Own::Out { .. } | Own::Stop => Some(failure),
            _ => {
                sheet.refused(own, failure);
                None
            }
        }
    }

    /// Returns whether there is something to say.
    pub(crate) fn own_done(&mut self, own: &Own, reply: Reply) -> bool {
        if matches!(own, Own::Out { .. }) {
            self.model.unlocked = false;
        }
        if *own == Own::Forgot {
            self.overlay.take_if(|open| matches!(open, Overlay::Own(_)));
        }
        let Some(Overlay::Own(sheet)) = &mut self.overlay else {
            return !own.succeeded().is_empty();
        };
        let ask = match (own, reply) {
            (Own::Find, Reply::Login(LoginReply::Found { humans, silent })) => {
                sheet.found(humans, silent.len());
                None
            }
            (Own::Join, _) => Some(sheet.joined()),
            (Own::Rooms, Reply::Login(LoginReply::Rooms { rooms })) => {
                sheet.learn_rooms(rooms);
                None
            }
            (Own::Enter, Reply::Login(LoginReply::Rooms { rooms })) => {
                sheet.entered(rooms);
                None
            }
            (Own::Remove(_), Reply::Login(LoginReply::Removed { missed })) => {
                sheet.removed(missed);
                None
            }
            _ => None,
        };
        if let Some((own, request)) = ask {
            self.act(Action::Own(own), request);
        }
        matches!(own, Own::Out { .. } | Own::Forgot | Own::Stop)
    }
}
