//! Finds out what fills a disk. It looks at names and sizes, never at contents, and
//! changes nothing. One scan runs at a time, on a thread of its own that lets
//! everything else go first.

mod kinds;
mod place;
#[cfg(test)]
mod tests;
mod tree;
mod walk;

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Instant,
};

use murmur_proto::{DiskScan, Found, Measure, Progress};

use self::{place::Place, walk::Outcome};

/// Results that are kept, one for each place.
const KEPT: usize = 3;

pub(crate) const MEASURE: Measure = match cfg!(unix) {
    true => Measure::OnDisk,
    false => Measure::Length,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Another scan runs.
    Running,
    /// There is no such folder.
    NoFolder,
    /// It is on a network drive, or the system only pretends that it is there.
    NotHere,
    /// There is no result with this in it.
    NoResult,
}

#[derive(Default)]
pub(crate) struct Counters {
    pub stop: AtomicBool,
    pub files: AtomicU64,
    pub size: AtomicU64,
}

struct Running {
    place: Place,
    since: u64,
    counters: Arc<Counters>,
}

struct Done {
    place: Place,
    at: u64,
    took_ms: u64,
    outcome: Outcome,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    /// The newest first.
    done: Vec<Done>,
}

/// The scans of this machine.
#[derive(Default, Clone)]
pub struct Scans(Arc<Mutex<State>>);

impl Scans {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_running(&self) -> bool {
        self.state().running.is_some()
    }

    /// Begins at `place`, or at the disk with the Human's files. `own` are folders of
    /// murmur. `now` gives the time in Unix milliseconds.
    pub fn start(
        &self,
        place: Option<&str>,
        own: Vec<PathBuf>,
        now: fn() -> u64,
    ) -> Result<(), Problem> {
        let place = Place::find(place)?;
        let counters = Arc::new(Counters::default());
        {
            let mut state = self.state();
            if state.running.is_some() {
                return Err(Problem::Running);
            }
            state.running = Some(Running {
                place: place.clone(),
                since: now(),
                counters: counters.clone(),
            });
        }
        let scans = self.clone();
        let run = move || {
            let began = Instant::now();
            walk::step_back();
            let work = || walk::walk(&place, &own, &counters);
            // Whatever happens, the next scan must be able to start.
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
            let took = began.elapsed().as_millis();
            let place = place.again();
            let mut state = scans.state();
            state.running = None;
            // Somebody can stop it in the moment in which it ends.
            let is_stopped = counters.stop.load(Ordering::Relaxed);
            if let Ok(Some(outcome)) = outcome
                && !is_stopped
            {
                state.done.retain(|done| done.place.name != place.name);
                state.done.insert(
                    0,
                    Done {
                        place,
                        at: now(),
                        took_ms: u64::try_from(took).unwrap_or(u64::MAX),
                        outcome,
                    },
                );
                state.done.truncate(KEPT);
            }
        };
        let started = std::thread::Builder::new().name("disk".into()).spawn(run);
        if started.is_err() {
            self.state().running = None;
            return Err(Problem::Running);
        }
        Ok(())
    }

    /// What was found by then is thrown away. An older result stays.
    /// `false` if none runs.
    pub fn stop(&self) -> bool {
        let state = self.state();
        if let Some(running) = &state.running {
            running.counters.stop.store(true, Ordering::Relaxed);
        }
        state.running.is_some()
    }

    /// A part of a result, and how far a scan is.
    pub fn show(
        &self,
        place: Option<&str>,
        under: &[String],
        levels: u8,
    ) -> Result<DiskScan, Problem> {
        let state = self.state();
        let running = state.running.as_ref().map(|running| Progress {
            place: running.place.name.clone(),
            since: running.since,
            files: running.counters.files.load(Ordering::Relaxed),
            size: running.counters.size.load(Ordering::Relaxed),
            of: running.place.used,
        });
        let places = state.done.iter().map(|done| done.place.name.clone());
        let places: Vec<_> = places.collect();
        let mut done = state.done.iter();
        let done = match place {
            Some(place) => done.find(|done| {
                // With and without a separator at the end.
                std::path::Path::new(&done.place.name) == std::path::Path::new(place)
            }),
            None => done.next(),
        };
        let found = match done {
            Some(done) => {
                let part = tree::at(&done.outcome.root, under).ok_or(Problem::NoResult)?;
                Some(Found {
                    place: done.place.name.clone(),
                    at: done.at,
                    took_ms: done.took_ms,
                    measure: MEASURE,
                    used: done.place.used,
                    part: tree::cut(part, levels),
                    unreadable: done.outcome.unreadable,
                    unreadable_places: done.outcome.unreadable_places.clone(),
                    groups: done.outcome.groups.clone(),
                })
            }
            None if !under.is_empty() => return Err(Problem::NoResult),
            // Perhaps the first scan of this place runs now.
            None => None,
        };
        Ok(DiskScan {
            running,
            places,
            found,
        })
    }
}
