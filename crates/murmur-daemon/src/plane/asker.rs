//! When this machine asks Plane, and what it says if Plane is silent.
//!
//! It writes what was done here, by itself and at once. What was done on a machine that
//! cannot write, because it is gone or has no key or no answer, is written by the one
//! that reads, see `elect`. If a machine was not gone after all, both may write the
//! same. That does no harm, see `write`.

use std::{
    collections::BTreeMap,
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

use murmur_core::MachineId;
use murmur_plane::PlaneError;
use murmur_proto::{Failure, PlaneKey};

use super::{
    aside, budget,
    desk::{Desk, Step, is_final},
    orders::Orders,
    port,
    publish::publish,
};
use crate::{
    DaemonError, Timing,
    house::House,
    hub::{Hub, lock, now},
    log::events,
    tasks::chosen,
};

/// Several things often change at once.
const TOGETHER: Duration = Duration::from_millis(50);
/// The codes of what passes by itself.
const OUTAGES: [&str; 3] = ["plane.unreachable", "plane.timeout", "plane.server"];
/// After so many failures another machine may read.
const GIVES_UP: u32 = 2;
/// Others learn at least this often that Plane still answers.
const SIGN_OF_LIFE: u64 = 5 * 60 * 1000;

/// What this machine keeps in mind between two rounds.
#[derive(Default)]
pub(super) struct Asker {
    /// Since when each machine is away.
    pub(super) gone: BTreeMap<MachineId, Instant>,
    /// Since when nobody reads, as far as this machine sees.
    pub(super) quiet: Option<Instant>,
    /// With what it was made for.
    desk: Option<(Used, Desk)>,
    /// This key is of no use until somebody did something.
    halted: Option<u64>,
    failures: u32,
    failing: Option<Instant>,
    retry: Option<Instant>,
    is_alarmed: bool,
    /// When an agent last worked.
    worked: Option<Instant>,
}

/// A key with its stamp.
pub(super) type Used = (u64, PlaneKey);

pub(super) async fn run(house: Arc<House>, hub: Arc<Hub>) {
    let mut asker = Asker::default();
    let mut changes = hub.changes.subscribe();
    loop {
        changes.borrow_and_update();
        // What cannot be read now, such as a room that is being left, is no
        // reason to stop.
        let round = asker.round(&house, &hub).await;
        let pause = round.unwrap_or(house.timing.look);
        tokio::select! {
            () = tokio::time::sleep(pause.min(house.timing.look)) => {}
            _ = changes.changed() => tokio::time::sleep(TOGETHER).await,
            () = hub.plane.poke.notified() => {}
        }
    }
}

impl Asker {
    /// Returns when to come again, if nothing happens before.
    async fn round(&mut self, house: &House, hub: &Hub) -> Result<Duration, DaemonError> {
        let timing = &house.timing;
        let soon = timing.look.min(timing.plane.lease);
        let Some(facts) = self.learn(hub, timing)? else {
            self.desk = None;
            return Ok(soon);
        };
        let total = timing.plane.per_minute;
        let mut orders = facts.orders;
        orders.share = budget::allowed(&hub.fleet, &facts.account, total);
        let stamp = facts.used.0;
        if hub.plane.at_once.swap(false, Ordering::Relaxed) {
            (self.halted, self.retry) = (None, None);
            return self.work(hub, timing, facts.used, orders, true).await;
        }
        if self.halted == Some(stamp) {
            return Ok(soon);
        }
        if let Some(at) = self.retry.filter(|at| *at > Instant::now()) {
            return Ok((at - Instant::now()).min(soon));
        }
        // It only writes, and has nothing to write.
        if !orders.reads && orders.acts.iter().all(|(id, _)| !orders.is_mine(*id)) {
            let old = lock(&hub.plane.live).problem.take();
            if old.is_some() {
                hub.changed();
            }
            return Ok(soon);
        }
        orders.pause = self.pause(timing, facts.is_busy);
        let next = self.work(hub, timing, facts.used, orders, false).await?;
        Ok(next.min(soon))
    }

    fn pause(&mut self, timing: &Timing, is_busy: bool) -> Duration {
        let now = Instant::now();
        if is_busy || self.worked.is_none() {
            self.worked = Some(now);
        }
        let is_quiet = self
            .worked
            .is_some_and(|at| now.duration_since(at) >= timing.plane.quiet);
        match is_quiet {
            true => timing.plane.idle,
            false => timing.plane.poll,
        }
    }

    /// Lets the desk do one thing, and notes what came of it.
    async fn work(
        &mut self,
        hub: &Hub,
        timing: &Timing,
        used: Used,
        mut orders: Orders,
        at_once: bool,
    ) -> Result<Duration, DaemonError> {
        orders.at_once = at_once;
        let reads = orders.reads;
        if orders.pause.is_zero() {
            orders.pause = timing.plane.poll;
        }
        let (stamp, key) = &used;
        let known = self.desk.take().filter(|(old, _)| *old == used);
        if known.is_none() {
            (self.failures, self.failing, self.is_alarmed) = (0, None, false);
        }
        let mut desk = match known {
            Some((_, desk)) => desk,
            None => match Desk::new(key, timing.plane) {
                Ok(desk) => desk,
                Err(error) => return self.fail(hub, timing, *stamp, key, error, false),
            },
        };
        let asked = orders.clone();
        let (desk, worked) = aside(move || {
            let worked = desk.step(&asked);
            (desk, worked)
        })
        .await?;
        match worked {
            Ok(step) => {
                let next = step.next;
                let desk = self.note(hub, key, desk, step, reads)?;
                self.desk = Some((used, desk));
                Ok(next)
            }
            Err(error) => {
                let pause = self.fail(hub, timing, *stamp, key, error, reads);
                self.desk = Some((used, desk));
                pause
            }
        }
    }

    /// Writes down what came of a step, for the engine and the other machines.
    fn note(
        &mut self,
        hub: &Hub,
        key: &PlaneKey,
        mut desk: Desk,
        step: Step,
        reads: bool,
    ) -> Result<Desk, DaemonError> {
        if step.heard {
            if let Some(failing) = self.failing {
                events::plane_back(hub, failing.elapsed());
            }
            (self.failures, self.failing, self.is_alarmed) = (0, None, false);
            let mut live = lock(&hub.plane.live);
            (live.at, live.fails) = (Some(now()), None);
        }
        if let Some(done) = step.done {
            let told =
                hub.update(|engine| port::carried(engine, done.entry, done.task, done.refused))?;
            if let Some(told) = told {
                desk.has_written(told);
            }
        }
        let ordered = std::mem::take(&mut desk.orderly.news);
        if !ordered.is_empty() {
            hub.update(|engine| {
                ordered
                    .iter()
                    .try_for_each(|one| engine.ordered_in_plane(one, now()))
            })?;
        }
        let problem = desk.trouble();
        let is_told = {
            let mut live = lock(&hub.plane.live);
            let is_same = live.problem == problem;
            live.problem.clone_from(&problem);
            is_same
        };
        let is_due = lock(&hub.plane.live).list.as_ref().is_none_or(|list| {
            let told = list.list.plane.at.unwrap_or(0);
            now().saturating_sub(told) >= SIGN_OF_LIFE
        });
        if !reads {
            if step.is_new {
                lock(&hub.plane.live).refresh = Some(now());
            }
            if !is_told || step.is_new {
                hub.changed();
            }
            return Ok(desk);
        }
        if desk.is_ready() && (step.is_new || is_due || !is_told) {
            let wishes = desk.wishes.clone();
            publish(hub, key, Some(&mut desk), problem)?;
            if !wishes.is_empty() && desk.wishes.is_empty() {
                chosen::gather(hub)?;
                desk.keep(&wishes);
            }
        }
        Ok(desk)
    }

    /// Decides whether to try again, when, and whether to tell the Human.
    fn fail(
        &mut self,
        hub: &Hub,
        timing: &Timing,
        stamp: u64,
        key: &PlaneKey,
        error: PlaneError,
        reads: bool,
    ) -> Result<Duration, DaemonError> {
        // The desk looks by itself whether it was done, so nobody else has to.
        let error = match error {
            PlaneError::Unsure(_) => PlaneError::Timeout {
                address: key.address.clone(),
            },
            error => error,
        };
        // It is there, and only wants a pause.
        if let PlaneError::RateLimit { seconds } = error {
            let pause = Duration::from_secs(seconds.clamp(1, 120));
            self.retry = Some(Instant::now() + pause);
            return Ok(pause);
        }
        if self.failing.is_none() {
            events::plane_lost(hub, &Failure::from(&error));
        }
        let failing = *self.failing.get_or_insert_with(Instant::now);
        let timing = &timing.plane;
        let longer = timing.retry.saturating_mul(1 << self.failures.min(8));
        let pause = longer.min(timing.longest_retry);
        self.failures += 1;
        if self.failures >= GIVES_UP && !is_final(&error) {
            // The others look whether one of them gets an answer.
            let is_first = lock(&hub.plane.live)
                .fails
                .replace(Instant::now())
                .is_none();
            if is_first {
                hub.changed();
            }
        }
        let silent = {
            let live = lock(&hub.plane.live);
            let told = live.list.as_ref().and_then(|list| list.list.plane.at);
            // Also from before this machine asked, or was started.
            let since = live.at.max(told).map(|at| now().saturating_sub(at));
            since.map_or(failing.elapsed(), Duration::from_millis)
        };
        let is_outage = matches!(
            error,
            PlaneError::Unreachable { .. } | PlaneError::Timeout { .. } | PlaneError::Server { .. }
        );
        let is_final = is_final(&error);
        if is_final {
            self.halted = Some(stamp);
        } else {
            self.retry = Some(Instant::now() + pause);
        }
        if (!is_outage || silent >= timing.alarm) && !self.is_alarmed {
            self.is_alarmed = true;
            hub.problem(&DaemonError::Plane(error.clone()));
        }
        // A short outage is nobody's business, since nothing is lost.
        if !is_outage || silent >= timing.silent {
            let failure = Failure::from(&error);
            let is_new = {
                let mut live = lock(&hub.plane.live);
                let known = live.problem.as_ref().map(|one| one.code.as_str());
                // While it is away, each attempt can fail in another way.
                let is_same = known == Some(failure.code.as_str())
                    || is_outage && known.is_some_and(|code| OUTAGES.contains(&code));
                if !is_same {
                    live.problem = Some(failure.clone());
                }
                !is_same
            };
            if is_new {
                if reads {
                    publish(hub, key, None, Some(failure))?;
                }
                hub.changed();
            }
        }
        Ok(pause)
    }
}
