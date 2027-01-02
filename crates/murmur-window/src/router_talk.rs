//! What the Human and the router wrote, and where each message went. It belongs to no
//! room. The daemon has it, and this is the newest part.

use std::{collections::HashMap, sync::Arc};

use murmur_core::Address;
use murmur_proto::{
    EntryId, Event, Failure, Handed, HandedOn, Item, Quick, Reply, Request, RouteAsk, RouteTarget,
    RouterInfo, RouterStep,
};

use crate::{
    action::Action,
    app::{App, View},
    link::Update,
    overlays::{Overlay, router::Unaddressed},
    router::Routing,
};

const SHOWN: u16 = 100;

enum Asked {
    Chat,
    Targets,
}

/// Another agent is being chosen for a message that the router had.
pub struct Elsewhere {
    pub message: EntryId,
    pub query: String,
    /// `None` until the daemon found them.
    pub targets: Option<Vec<RouteTarget>>,
    pub is_busy: bool,
    pub failure: Option<Failure>,
}

#[derive(Default)]
pub struct RouterTalk {
    /// The oldest first. `None` until they came.
    pub items: Option<Vec<Arc<Item>>>,
    pub failure: Option<Failure>,
    pub elsewhere: Option<Elsewhere>,
    /// Whether something happened since it was asked for.
    is_old: bool,
    asked: HashMap<u64, Asked>,
}

impl RouterTalk {
    pub(crate) fn heard(&mut self, update: &Update) {
        self.is_old |= matches!(update, Update::History { before: None, .. });
    }

    pub fn has(&self, id: EntryId) -> bool {
        self.items.iter().flatten().any(|item| item.id == id)
    }

    /// Where a message went last.
    pub fn handed(&self, message: EntryId) -> Option<Handed> {
        let items = self.items.iter().flatten().rev();
        let mut steps = items.filter_map(|item| step(item));
        steps.find(|handed| handed.message == message)
    }
}

/// What the Human wrote without an address, and murmur sent without the router.
pub fn quick(item: &Item) -> Option<Quick> {
    match &item.event {
        Event::Routed(step) => match step.read() {
            Ok(RouterStep::Quick(quick)) => Some(quick),
            _ => None,
        },
        _ => None,
    }
}

pub fn step(item: &Item) -> Option<Handed> {
    match &item.event {
        Event::Routed(step) => match step.read() {
            Ok(RouterStep::Handed(handed)) => Some(handed),
            _ => None,
        },
        _ => None,
    }
}

impl App {
    pub fn router_info(&self) -> RouterInfo {
        let status = self.model.status.as_ref();
        status.map_or_else(RouterInfo::default, |status| status.router.clone())
    }

    /// Whether the router gets the next message. Whoever wants to see the address first, or
    /// to allow each message, gets the quick way.
    pub(crate) fn takes_router(&self) -> bool {
        let asks_first = !matches!(self.loaded.router(), Some(Ok((false, _))));
        self.router_info().is_here() && !asks_first && !self.router.draft.ask_each
    }

    pub(crate) fn turn_router(&mut self, on: bool) {
        let ask = RouteAsk::Turn { on };
        self.act(Action::Router(Routing::Turn(on)), Request::Route(ask));
    }

    pub(crate) fn say_to_router(&mut self) {
        let draft = &mut self.router.draft;
        draft.sending = true;
        let ask = RouteAsk::Say {
            text: draft.text.trim_end().to_owned(),
            files: draft.files.clone(),
            reply_to: None,
        };
        self.act(Action::Router(Routing::Say), Request::Route(ask));
    }

    /// Its chat shows what becomes of it.
    pub(crate) fn said_to_router(&mut self) {
        self.router.clear();
        self.router.talk.is_old = true;
        self.overlay
            .take_if(|open| matches!(open, Overlay::Router(_)));
        if self.view != View::Router {
            self.go(View::Router);
        }
    }

    /// Without the router, which is not there any more.
    pub(crate) fn route_quickly(&mut self) {
        if self.overlay.is_none() {
            self.overlay = Some(Overlay::Router(Unaddressed::default()));
        }
        self.look_for_agent();
    }

    /// While its chat is shown.
    pub(crate) fn tend_router(&mut self) {
        let talk = &self.router.talk;
        let is_coming = talk.asked.values().any(|one| matches!(one, Asked::Chat));
        let is_wanted = talk.is_old || (talk.items.is_none() && talk.failure.is_none());
        if is_coming || !is_wanted || !self.model.is_online() {
            return;
        }
        self.load_router_talk();
    }

    pub(crate) fn load_router_talk(&mut self) {
        let chat = RouteAsk::Chat {
            before: None,
            limit: SHOWN,
        };
        if let Some(id) = self.link.ask(Request::Route(chat)) {
            let talk = &mut self.router.talk;
            (talk.is_old, talk.failure) = (false, None);
            talk.asked.insert(id, Asked::Chat);
        }
    }

    pub(crate) fn choose_elsewhere(&mut self, message: EntryId) {
        let places = RouteAsk::Places {
            claude_session: None,
        };
        let Some(id) = self.link.ask(Request::Route(places)) else {
            return;
        };
        self.router.talk.asked.insert(id, Asked::Targets);
        self.router.talk.elsewhere = Some(Elsewhere {
            message,
            query: String::new(),
            targets: None,
            is_busy: false,
            failure: None,
        });
        self.overlay = Some(Overlay::Elsewhere);
    }

    pub(crate) fn send_elsewhere(&mut self, target: &RouteTarget) {
        let Some(open) = &mut self.router.talk.elsewhere else {
            return;
        };
        if open.is_busy {
            return;
        }
        (open.is_busy, open.failure) = (true, None);
        let ask = RouteAsk::Elsewhere {
            message: open.message,
            room: target.room.clone(),
            to: target.to.clone(),
        };
        let routing = Routing::Elsewhere(target.to.clone());
        self.act(Action::Router(routing), Request::Route(ask));
    }

    pub(crate) fn elsewhere_refused(&mut self, failure: Failure) -> Option<Failure> {
        let is_shown = matches!(self.overlay, Some(Overlay::Elsewhere));
        match &mut self.router.talk.elsewhere {
            Some(open) if is_shown => {
                open.is_busy = false;
                open.failure = Some(failure);
                None
            }
            _ => Some(failure),
        }
    }

    pub(crate) fn went_elsewhere(&mut self, to: &Address, reply: &Reply) {
        self.router.talk.elsewhere = None;
        self.router.talk.is_old = true;
        self.overlay
            .take_if(|open| matches!(open, Overlay::Elsewhere));
        let words = match reply {
            Reply::Handed(HandedOn {
                kept_by: Some(kept),
                ..
            }) => format!("{to} has the message now. {kept} keeps it too"),
            _ => format!("{to} has the message now"),
        };
        self.notices.done(words, None);
    }

    /// Returns the answer if it belongs to somebody else.
    pub(crate) fn router_answered(
        &mut self,
        id: u64,
        result: Result<Reply, Failure>,
    ) -> Option<Result<Reply, Failure>> {
        let talk = &mut self.router.talk;
        match (talk.asked.remove(&id), result) {
            (None, result) => return Some(result),
            (Some(Asked::Chat), Ok(Reply::Items { items })) => {
                talk.items = Some(items.into_iter().rev().map(Arc::new).collect());
            }
            (Some(Asked::Chat), Err(failure)) => talk.failure = Some(failure),
            (Some(Asked::Targets), result) => {
                if let Some(open) = &mut talk.elsewhere {
                    match result {
                        Ok(Reply::RouteTargets { targets }) => open.targets = Some(targets),
                        Err(failure) => open.failure = Some(failure),
                        Ok(_) => {}
                    }
                }
            }
            _ => {}
        }
        None
    }
}
