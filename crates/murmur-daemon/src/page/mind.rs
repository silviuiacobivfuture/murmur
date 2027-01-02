//! What this machine keeps in mind about the page between two looks.

use std::{
    collections::BTreeMap,
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

use murmur_core::{Label, MachineId};
use murmur_proto::PageChoice;

use super::Other;
use crate::{
    DaemonError, PageError, Timing,
    house::House,
    hub::{Hub, now},
    shared,
    web::{self, Show},
};

/// Kept in the group: this machine served the page. So a restart does not move it.
const SERVES: &str = "page_serves";
/// The Human was told what became of a role that was about to move.
const TOLD: &str = "page_told_of_roles";
/// A role that nobody gave by then did not move. So nobody waits for an older one.
const ROLE_MILLIS: u64 = 10 * 60 * 1000;

#[derive(Default)]
pub(super) struct Mind {
    /// Where all this is from.
    hub: Weak<Hub>,
    /// Since when it runs without a longer break, by both clocks.
    up: Option<Instant>,
    pub(super) up_at: u64,
    /// The last look, by both clocks.
    last: Option<(Instant, u64)>,
    /// Since when nobody serves the page.
    quiet: Option<Instant>,
    /// Since when none of the other machines is there, by both clocks.
    alone: Option<(Instant, u64)>,
    /// Since when this machine serves the page.
    pub(super) since: Option<u64>,
    kept: bool,
    pub(super) portable: bool,
    pub(super) able: bool,
    pub(super) url: Option<String>,
    /// The Human was told that the page cannot start.
    is_told: bool,
    /// Who served it before.
    last_holder: Option<MachineId>,
}

impl Mind {
    /// The page is only in one place. This machine may have left the group of the last look,
    /// and the address must be free before the page starts again.
    pub(super) async fn stop_others(&self, house: &House, hub: &Arc<Hub>) {
        let places = house.rooms().into_iter().chain(house.own.places());
        for other in places
            .map(|place| place.hub.clone())
            .chain(self.hub.upgrade())
        {
            if !Arc::ptr_eq(&other, hub) {
                web::stop(&other).await;
            }
        }
    }

    /// Begins again if the page is kept somewhere else now.
    pub(super) fn enter(&mut self, house: &House, hub: &Arc<Hub>) -> Result<(), DaemonError> {
        if self.hub.as_ptr() == Arc::as_ptr(hub) {
            return Ok(());
        }
        let kept = hub.with(|active| shared::load::<bool>(&active.engine, SERVES))?;
        let kept = kept.is_some_and(|(_, serves)| serves) || self.since.is_some();
        *self = Self {
            hub: Arc::downgrade(hub),
            up: Some(Instant::now()),
            up_at: now(),
            since: kept.then(now),
            ..Self::default()
        };
        for room in house.rooms() {
            close_roles(&room.hub)?;
        }
        Ok(())
    }

    /// Notices that this machine was asleep. Others may serve the page since then, and it
    /// does not take it from them.
    pub(super) fn wake(&mut self, timing: &Timing, instant: Instant) {
        let wall = now();
        let Some((then, wall_then)) = self.last.replace((instant, wall)) else {
            return;
        };
        // The steady clock may stand still during sleep. The other one may be set
        // at any time, and then this does no harm either.
        let slept = Duration::from_millis(wall.saturating_sub(wall_then));
        if slept.max(instant.duration_since(then)) >= timing.asleep {
            (self.up, self.up_at) = (Some(instant), wall);
            self.quiet = Some(instant);
            self.alone = None;
            self.since = self.since.map(|_| wall);
        }
    }

    pub(super) fn up(&self, instant: Instant) -> Duration {
        self.up
            .map_or(Duration::ZERO, |up| instant.duration_since(up))
    }

    /// Whoever was cut off from all others for a while begins anew once one is there, and so
    /// gives way to those that were not. Of two machines nobody knows which one was cut off,
    /// so the page stays with the one that had it first. And one that took the page over
    /// while it was alone keeps it: the other one was off, and only leads there when it is
    /// back.
    pub(super) fn meet(
        &mut self,
        others: &BTreeMap<MachineId, Other>,
        timing: &Timing,
        instant: Instant,
    ) {
        if others.values().any(|other| other.is_there) {
            let alone = self.alone.take();
            if let (Some((since, wall)), Some(serves)) = (alone, self.since)
                && instant.duration_since(since) >= timing.page_gone
                && others.len() > 1
                && serves <= wall
            {
                self.since = Some(now());
            }
        } else if !others.is_empty() {
            self.alone.get_or_insert_with(|| (instant, now()));
        }
    }

    /// For how long nobody has been serving the page.
    pub(super) fn quiet(&mut self, is_served: bool, instant: Instant) -> Duration {
        if is_served {
            self.quiet = None;
            return Duration::ZERO;
        }
        let since = *self.quiet.get_or_insert(instant);
        instant.duration_since(since)
    }

    /// Why this machine would begin to serve the page now, for the log.
    pub(super) fn why(
        &self,
        choice: &PageChoice,
        own: MachineId,
        names: &BTreeMap<MachineId, Label>,
    ) -> String {
        let before = self.last_holder.and_then(|id| names.get(&id));
        match (choice.machine == Some(own), before) {
            (true, _) => "you picked it".into(),
            (false, Some(before)) => format!("{before} does not serve it any more"),
            (false, None) => "no other machine serves it".into(),
        }
    }

    /// Makes this machine do its part. An error if the page could not start.
    pub(super) async fn show(
        &mut self,
        house: &House,
        hub: &Hub,
        what: Show,
    ) -> Result<(), DaemonError> {
        let is_page = matches!(what, Show::Page);
        if let Show::Signpost(to) = &what {
            let holder = to.machine.as_ref().map(|name| {
                hub.with(|active| Ok::<_, DaemonError>(active.engine.own_machine(name)?))
            });
            self.last_holder = holder.and_then(Result::ok).or(self.last_holder);
        }
        let shown = web::show(hub, what).await;
        let tried = match &shown {
            Ok(()) => web::try_out(hub).await,
            Err(error) => Err(error.clone()),
        };
        self.able = tried.is_ok();
        self.url = tried.ok().flatten().or(self.url.take());
        if !is_page || shown.is_err() {
            self.since = None;
        }
        if !is_page {
            self.is_told = false;
            // The Human looks for the page on another machine.
            return Ok(());
        }
        match &shown {
            Ok(()) => {
                self.since.get_or_insert_with(now);
                self.last_holder = None;
                self.is_told = false;
            }
            Err(error) if !std::mem::replace(&mut self.is_told, true) => {
                web::room(house).hub.problem(error);
            }
            Err(_) => {}
        }
        shown
    }

    /// Keeps what a restart must not change.
    pub(super) fn remember(&mut self, hub: &Hub) -> Result<(), DaemonError> {
        let serves = self.since.is_some();
        if serves != self.kept {
            hub.with(|active| shared::save_here(&active.engine, SERVES, &serves))?;
            self.kept = serves;
        }
        Ok(())
    }
}

/// Versions before 0.9 asked the Human whether a role may move. One that was still open
/// when murmur was updated is over, and the Human hears why.
fn close_roles(hub: &Hub) -> Result<(), DaemonError> {
    if !hub.is_in_room() {
        return Ok(());
    }
    let is_open = hub.with(|active| {
        let engine = &active.engine;
        if shared::load::<bool>(engine, TOLD)?.is_some_and(|(_, told)| told) {
            return Ok::<_, DaemonError>(false);
        }
        shared::save_here(engine, TOLD, &true)?;
        Ok(engine.asked_for_role(now().saturating_sub(ROLE_MILLIS)))
    })?;
    if is_open {
        hub.problem(&PageError::NoRoles.into());
    }
    Ok(())
}
