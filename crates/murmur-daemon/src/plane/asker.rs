//! Which machine asks Plane, when it does, and what it says if Plane is silent.
//!
//! It is the main machine, or the first of those that stand in for it once all
//! before it were away for `Timing::missing`. Unlike the page, it goes back to the
//! main machine by itself: nobody sees that change. Two that ask for a while do no
//! harm, see `write`.

use std::{
    collections::BTreeMap,
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_plane::PlaneError;
use murmur_proto::{AgentStatus, EntryId, Failure, PlaneKey};

use super::{
    aside,
    desk::{Desk, Orders, Step, is_final},
    elect::{Elected, elect, is_there},
    keep::{self, What},
    port,
    publish::publish,
    share,
};
use crate::{
    DaemonError, Timing,
    house::House,
    hub::{Hub, is_removed, lock, now},
    log::events,
    main_role,
    tasks::chosen,
};

/// Several things often change at once.
const TOGETHER: Duration = Duration::from_millis(50);
/// The codes of what passes by itself.
const OUTAGES: [&str; 3] = ["plane.unreachable", "plane.timeout", "plane.server"];
/// Others learn at least this often that Plane still answers.
const SIGN_OF_LIFE: u64 = 5 * 60 * 1000;

/// What this machine keeps in mind between two rounds.
#[derive(Default)]
struct Asker {
    /// Since when each machine is away.
    gone: BTreeMap<MachineId, Instant>,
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
type Used = (u64, PlaneKey);

/// What a round needs from the engine.
struct Facts {
    stamp: u64,
    /// `None`: it is not here, or not for the Plane that the Human allowed.
    key: Option<PlaneKey>,
    orders: Orders,
    is_busy: bool,
}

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
        let keepers = main_role::keepers(house, hub);
        let Some(facts) = self.learn(hub, timing, keepers)? else {
            self.desk = None;
            return Ok(timing.look);
        };
        let Some(key) = facts.key else {
            self.desk = None;
            return Ok(timing.look);
        };
        if hub.plane.at_once.swap(false, Ordering::Relaxed) {
            (self.halted, self.retry) = (None, None);
            self.work(hub, timing, (facts.stamp, key), facts.orders, true)
                .await
        } else {
            if self.halted == Some(facts.stamp) {
                return Ok(timing.look);
            }
            if let Some(at) = self.retry.filter(|at| *at > Instant::now()) {
                return Ok(at - Instant::now());
            }
            let mut orders = facts.orders;
            orders.pause = self.pause(timing, facts.is_busy);
            self.work(hub, timing, (facts.stamp, key), orders, false)
                .await
        }
    }

    /// Finds out who asks. `None` if it is not this machine.
    fn learn(
        &mut self,
        hub: &Hub,
        timing: &Timing,
        keepers: Vec<MachineId>,
    ) -> Result<Option<Facts>, DaemonError> {
        let now = Instant::now();
        let own = hub.key.id();
        let mut is_gone = |id| match is_there(hub, id) {
            true => {
                self.gone.remove(&id);
                Some(false)
            }
            false => {
                let since = *self.gone.entry(id).or_insert(now);
                (now.duration_since(since) >= timing.missing).then_some(true)
            }
        };
        let seen: BTreeMap<_, _> = keepers
            .iter()
            .filter(|id| **id != own)
            .map(|id| (*id, is_gone(*id)))
            .collect();
        let (facts, is_new) = hub.with(|active| {
            let engine = &mut active.engine;
            #[cfg(test)]
            let is_changed = super::tests::log::prepare(engine);
            if is_removed(engine) || !engine.is_owners() {
                return Ok::<_, DaemonError>((None, false));
            }
            let mut live = lock(&hub.plane.live);
            share::load(engine, &mut live);
            let mut is_new = live.keepers != keepers;
            #[cfg(test)]
            {
                is_new |= is_changed;
            }
            keep::forget(engine, &live.keepers, &keepers)?;
            live.keepers = keepers;
            if let Some((peer, said)) = live.early.take() {
                is_new |= share::settle(engine, &mut live, peer, said)?;
            }
            is_new |= keep::release(engine, &live.keepers, live.confirmed)?;
            let (stamp, kept) = keep::read(engine)?;
            let has_key = kept.what.key().is_some();
            let elected = match kept.what {
                What::Off | What::Nothing => Elected::Waiting,
                _ => elect(&live.keepers, own, has_key, |id| {
                    // It waits for the key, so this one goes on.
                    let has_none = has_key && !kept.may_have(id);
                    has_none
                        .then_some(true)
                        .or_else(|| seen.get(&id).copied().flatten())
                }),
            };
            is_new |= live.elected != elected;
            live.elected = elected;
            if elected != Elected::Own {
                return Ok((None, is_new));
            }
            let facts = Facts {
                stamp,
                key: kept.what.key().and_then(|key| port::usable(engine, key)),
                orders: orders(engine),
                is_busy: is_busy(engine),
            };
            Ok((Some(facts), is_new))
        })?;
        if is_new {
            hub.changed();
        }
        Ok(facts)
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
                Err(error) => return self.fail(hub, timing, *stamp, key, error, None),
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
                let desk = self.note(hub, key, desk, step)?;
                self.desk = Some((used, desk));
                Ok(next)
            }
            Err(error) => {
                let pause = self.fail(hub, timing, *stamp, key, error, Some(&desk));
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
    ) -> Result<Desk, DaemonError> {
        if step.heard {
            if let Some(failing) = self.failing {
                events::plane_back(hub, failing.elapsed());
            }
            (self.failures, self.failing, self.is_alarmed) = (0, None, false);
            lock(&hub.plane.live).at = Some(now());
        }
        if let Some(done) = step.done {
            let told =
                hub.update(|engine| port::carried(engine, done.entry, done.task, done.refused))?;
            if let Some(told) = told {
                desk.has_written(told);
            }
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
        desk: Option<&Desk>,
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
                let has_list = lock(&hub.plane.live).list.is_some();
                if has_list || desk.is_some() {
                    publish(hub, key, None, Some(failure))?;
                }
                hub.changed();
            }
        }
        Ok(pause)
    }
}

fn is_busy(engine: &Engine) -> bool {
    let others = engine.machines().into_iter();
    let others = others.flat_map(|(id, _)| engine.agents_on(id));
    let mut all = engine.agents().into_iter().chain(others);
    all.any(|agent| agent.status == AgentStatus::Working)
}

fn orders(engine: &Engine) -> Orders {
    let versions = engine.versions();
    let seen = engine.machines().into_iter().map(|(id, _)| EntryId {
        author: id,
        sequence: versions.seen(id),
    });
    Orders {
        given: port::given(engine),
        acts: port::unsent(engine),
        workers: port::workers(engine),
        seen: seen.collect(),
        ..Orders::default()
    }
}
