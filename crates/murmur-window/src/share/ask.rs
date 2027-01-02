//! Asks the daemon about shared rooms: the shown one after each change and every few
//! seconds, the others too while something is shared there, and else now and then.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use eframe::egui::Context;
use murmur_core::Label;
use murmur_proto::{
    Failure, GuestAnswer, GuestAsk, GuestView, Reply, Request, ShareAsk, ShareReply,
};

use super::{
    Did,
    rooms::{PAGE, Told},
    words,
};
use crate::{app::App, text};

/// While something is shared in a room, and how often the page looks too.
const SHARED: Duration = Duration::from_secs(5);
/// For a room in which nothing is shared.
const QUIET: Duration = Duration::from_secs(30);
/// An answer that did not come by then does not come any more.
const LOST: usize = 64;

pub enum Read {
    Room(String),
    Done(String, Label),
    Older(String, Label),
}

impl App {
    /// The shown room changed, so it is asked at once.
    pub(crate) fn share_is_stale(&mut self) {
        let here = self.here();
        self.shares.asked.remove(&here);
    }

    /// The daemon says more to a Human who is logged in.
    pub(crate) fn shares_are_stale(&mut self) {
        self.shares.asked.clear();
    }

    /// Runs in every frame.
    pub(crate) fn tend_shares(&mut self, ctx: &Context) {
        let is_hidden = ctx.input(|input| input.viewport().visible() == Some(false));
        if is_hidden || !self.model.is_online() || self.model.status.is_none() {
            return;
        }
        let here = self.here();
        let others = self.rooms().iter().map(|room| room.id.clone());
        let mut all: Vec<_> = others.filter(|id| *id != here).collect();
        all.insert(0, here);
        self.shares.told.retain(|id, _| all.contains(id));
        let is_shared = |room: &String| self.shares.told.get(room).is_some_and(Told::is_shared);
        let mut soonest = QUIET;
        let mut due = Vec::new();
        for room in all {
            let rest = if is_shared(&room) { SHARED } else { QUIET };
            let waited = self.shares.asked.get(&room).map(Instant::elapsed);
            match waited.filter(|waited| *waited < rest) {
                Some(waited) => soonest = soonest.min(rest - waited),
                None => due.push(room),
            }
        }
        for room in due {
            self.shares.asked.insert(room.clone(), Instant::now());
            let request = Request::Share(ShareAsk::Show);
            self.read_share(&room.clone(), Read::Room(room), request);
        }
        ctx.request_repaint_after(soonest);
    }

    fn read_share(&mut self, room: &str, what: Read, request: Request) -> bool {
        let room = (!self.is_here(room)).then(|| room.to_owned());
        let id = self.link.ask_in(room, request);
        if let Some(id) = id {
            self.shares.reads.retain(|old, _| old + (LOST as u64) > id);
            self.shares.reads.insert(id, what);
        }
        id.is_some()
    }

    /// Returns the answer if it belongs to somebody else.
    pub(crate) fn share_answered(
        &mut self,
        id: u64,
        result: Result<Reply, Failure>,
    ) -> Option<Result<Reply, Failure>> {
        let Some(what) = self.shares.reads.remove(&id) else {
            return Some(result);
        };
        match (what, result) {
            (Read::Room(room), Ok(Reply::Share(ShareReply::State { given, got, views }))) => {
                let told = Told {
                    given,
                    got,
                    views,
                    at: text::now(),
                };
                self.shares.told.insert(room, told);
                self.settle_shares();
            }
            // What was known stays. The status says whether the daemon is there.
            (Read::Room(_), _) => {}
            (Read::Done(room, name), result) => {
                let did = self.shares.done.entry((room, name)).or_default();
                match result {
                    Ok(Reply::Share(ShareReply::Done(list))) => {
                        (did.list, did.failure) = (list, None);
                    }
                    Ok(_) => {}
                    Err(failure) => did.failure = Some(failure),
                }
            }
            (Read::Older(key, machine), result) => self.older_came(&key, &machine, result),
        }
        None
    }

    /// Asks what a person had done here, while that is looked at.
    pub(crate) fn want_done(&mut self, name: &Label) {
        let room = self.here();
        let did = self.shares.done.entry((room.clone(), name.clone()));
        let did: &mut Did = did.or_default();
        if did.at.is_some_and(|at| at.elapsed() < SHARED) {
            return;
        }
        did.at = Some(Instant::now());
        let request = Request::Share(ShareAsk::Done { by: name.clone() });
        self.read_share(&room.clone(), Read::Done(room, name.clone()), request);
    }

    /// Asks the machines of an owner for the messages before those that are known.
    pub(crate) fn want_older_shared(&mut self, key: &str, machine: Option<&Label>) {
        let Some(one) = self.shares.known.get_mut(key) else {
            return;
        };
        let may = |view: &&GuestView| one.may_have_older(Some(&view.machine));
        let pages = one.on(machine).filter(may);
        let pages: Vec<_> = pages
            .map(|view| (view.machine.clone(), one.oldest(view)))
            .collect();
        let room = one.room.clone();
        let mut asks = Vec::new();
        let one = Arc::make_mut(one);
        for (machine, before) in pages {
            let older = one.older.entry(machine.clone()).or_default();
            if !older.is_loading {
                (older.is_loading, older.failure) = (true, None);
                asks.push((machine, before));
            }
        }
        for (machine, before) in asks {
            let request = Request::Share(ShareAsk::Guest {
                machine: machine.clone(),
                guest: GuestAsk::Look { before },
            });
            let what = Read::Older(key.to_owned(), machine.clone());
            if !self.read_share(&room, what, request)
                && let Some(one) = self.shares.known.get_mut(key)
                && let Some(older) = Arc::make_mut(one).older.get_mut(&machine)
            {
                older.is_loading = false;
            }
        }
    }

    fn older_came(&mut self, key: &str, machine: &Label, result: Result<Reply, Failure>) {
        let Some(one) = self.shares.known.get_mut(key) else {
            return;
        };
        let (owner, room) = (one.owner(), one.room_name.clone());
        // It ended meanwhile.
        let Some(older) = Arc::make_mut(one).older.get_mut(machine) else {
            return;
        };
        older.is_loading = false;
        match result {
            Ok(Reply::Share(ShareReply::Answer(GuestAnswer::View(view)))) => {
                older.is_all = view.history.len() < PAGE;
                older.items.extend(view.history);
            }
            Ok(Reply::Share(ShareReply::Answer(GuestAnswer::Refused(refused)))) => {
                older.failure = Some(words::refused(refused, &owner, &room));
            }
            Ok(_) => {}
            Err(failure) => older.failure = Some(failure),
        }
    }
}
