//! The one list of nets, and moving a room: what was asked, and what becomes of it.

use std::time::{Duration, Instant};

use murmur_core::Label;
use murmur_proto::{Failure, LoginAsk, LoginReply, NetList, Reply, Request, SignedIn};

use crate::{
    action::Action,
    app::App,
    overlays::{Overlay, net_move::MoveSheet},
};

/// Each look asks Tailscale, so it is not done all the time.
const FRESH: Duration = Duration::from_secs(15);
const WHILE_MOVING: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Netting {
    Show,
    Ignore(String),
    /// What a move would do, with the machines that stay.
    Preview(Vec<Label>),
    /// To this net.
    Move(Label),
    Back(Label),
}

impl Netting {
    pub fn failed(&self) -> String {
        match self {
            Self::Show => "The list of nets is not known".into(),
            Self::Ignore(_) => "The net is still offered".into(),
            Self::Preview(_) => "What the move does is not known".into(),
            Self::Move(net) => format!("The room did not move to {net}"),
            Self::Back(net) => format!("The room did not go back to {net}"),
        }
    }

    /// Of a move, only if the sheet was closed before the answer came.
    pub fn succeeded(&self) -> String {
        match self {
            Self::Show | Self::Preview(_) => String::new(),
            Self::Ignore(net) => format!("murmur does not offer {net} again"),
            Self::Move(net) => format!("The room moves to {net}. Settings shows how far it is"),
            Self::Back(net) => format!("The room goes back to {net}"),
        }
    }
}

/// What the settings show of them.
#[derive(Default)]
pub struct Nets {
    pub list: Option<NetList>,
    pub failure: Option<Failure>,
    asked: Option<Instant>,
}

impl Nets {
    /// The next look asks again.
    pub fn is_stale(&mut self) {
        self.asked = None;
    }

    fn is_moving(&self) -> bool {
        let moving = self.list.as_ref().and_then(|list| list.moving.as_ref());
        moving.is_some_and(|moving| !moving.is_over)
    }
}

impl App {
    /// Asks for the nets, but not in each frame.
    pub(crate) fn look_at_nets(&mut self, ctx: &eframe::egui::Context) {
        let counts = match self.nets.is_moving() {
            true => WHILE_MOVING,
            false => FRESH,
        };
        if self.nets.is_moving() {
            ctx.request_repaint_after(WHILE_MOVING);
        }
        let is_fresh = self.nets.asked.is_some_and(|at| at.elapsed() < counts);
        if is_fresh || self.model.blocked().is_some() {
            return;
        }
        self.nets.asked = Some(Instant::now());
        self.act(Action::Nets(Netting::Show), Request::Login(LoginAsk::Nets));
    }

    pub(crate) fn ignore_net(&mut self, net: SignedIn) {
        let name = crate::text::one_line(&net.tailnet, 60);
        self.act(
            Action::Nets(Netting::Ignore(name)),
            Request::Login(LoginAsk::IgnoreNet { net }),
        );
    }

    /// Whether the machines move with a room, since there is one list for all rooms.
    pub(crate) fn has_one_list(&self) -> bool {
        let status = self.model.status.as_ref();
        let login = status.and_then(|status| status.login.as_ref());
        login.is_some_and(|login| login.has_password) && self.model.guest().is_none()
    }

    pub(crate) fn open_nets(&mut self, ctx: &eframe::egui::Context) {
        self.go(crate::view::View::Settings);
        crate::views::settings::open_at(ctx, "nets");
    }

    pub(crate) fn move_to_net(&mut self, room: String, net: Label) {
        let sheet = MoveSheet::new(room, net);
        self.overlay = Some(Overlay::NetMove(Box::new(sheet)));
    }

    /// Returns what is left to tell where problems are told.
    pub(crate) fn nets_refused(&mut self, what: &Netting, failure: Failure) -> Option<Failure> {
        if *what == Netting::Show {
            // While a room moves, the daemon is away for a moment.
            if !self.nets.is_moving() {
                self.nets.failure = Some(failure);
            }
            return None;
        }
        self.nets.is_stale();
        match &mut self.overlay {
            Some(Overlay::NetMove(sheet)) if sheet.asked_for(what) => {
                sheet.refused(failure);
                None
            }
            _ => (!what.succeeded().is_empty()).then_some(failure),
        }
    }

    /// Returns whether there is something to say.
    pub(crate) fn nets_done(&mut self, what: &Netting, reply: Reply) -> bool {
        match reply {
            Reply::Login(LoginReply::Nets(list)) => {
                (self.nets.list, self.nets.failure) = (Some(list), None);
                *what != Netting::Show
            }
            Reply::Login(LoginReply::NetPreview(preview)) => {
                if let Some(Overlay::NetMove(sheet)) = &mut self.overlay
                    && sheet.asked_for(what)
                {
                    sheet.answered(preview);
                }
                false
            }
            _ => {
                self.nets.is_stale();
                self.loaded.want_nets();
                match &mut self.overlay {
                    Some(Overlay::NetMove(sheet)) if sheet.asked_for(what) => {
                        sheet.started();
                        false
                    }
                    _ => true,
                }
            }
        }
    }
}
