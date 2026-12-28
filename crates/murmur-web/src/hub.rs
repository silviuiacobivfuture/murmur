//! One subscription to a room, shared by all open pages. It also remembers
//! recent problems, because nobody may be looking when one happens.

use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime},
};

use murmur_client::ClientError;
use murmur_proto::{Activity, Failure, Reply, Request, Status, Transfer};
use serde::Serialize;
use tokio::{sync::broadcast, time::Instant};

use crate::{
    codes::unix_millis,
    daemon::{Daemon, is_gone},
    respond::PAGE_CODES,
};

const MAX_PROBLEMS: usize = 20;
/// Updates a page may fall behind before it is told to load everything again.
const BACKLOG: usize = 64;
/// Progress is sent to pages at most this often for each transfer.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
const MAX_TRACKED: usize = 256;

/// What a page is told. `Activity` is passed on in the daemon's own form.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub(crate) enum Update {
    Activity(Box<Activity>),
    Connection(Connection),
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "activity", rename_all = "snake_case")]
pub(crate) enum Connection {
    DaemonLost(Failure),
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Problem {
    /// When it last happened, in Unix milliseconds.
    pub at: u64,
    pub times: u32,
    #[serde(flatten)]
    pub failure: Failure,
}

pub(crate) struct Hub {
    updates: broadcast::Sender<Update>,
    problems: Mutex<VecDeque<Problem>>,
    /// The room that the daemon chose, if none was asked for.
    room: Mutex<Option<String>>,
}

impl Hub {
    pub fn new() -> Self {
        Self {
            updates: broadcast::Sender::new(BACKLOG),
            problems: Mutex::default(),
            room: Mutex::default(),
        }
    }

    pub fn follow(&self) -> broadcast::Receiver<Update> {
        self.updates.subscribe()
    }

    /// Newest first.
    pub fn problems(&self) -> Vec<Problem> {
        lock(&self.problems).iter().cloned().collect()
    }

    pub fn room(&self) -> Option<String> {
        lock(&self.room).clone()
    }

    pub fn note_room(&self, status: &Status) {
        if let Some(shown) = status.rooms.iter().find(|one| one.is_shown) {
            *lock(&self.room) = Some(shown.id.clone());
        }
    }

    /// Stays subscribed, reconnecting for as long as the server runs, or until
    /// this machine is not in the room any more.
    pub async fn run(&self, daemon: Daemon) {
        let mut delay = Duration::from_millis(250);
        loop {
            let started = Instant::now();
            let error = self.subscribe(&daemon).await;
            let ends = is_gone(&error);
            let mut failure = error.failure();
            failure.use_codes(PAGE_CODES);
            self.send(Update::Connection(Connection::DaemonLost(failure)));
            if ends {
                return;
            }
            if started.elapsed() > Duration::from_secs(10) {
                delay = Duration::from_millis(250);
            }
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(Duration::from_secs(10));
        }
    }

    /// Passes activity on until the connection fails, and returns why.
    async fn subscribe(&self, daemon: &Daemon) -> ClientError {
        let mut client = match daemon.connect().await {
            Ok(client) => client,
            Err(error) => return error,
        };
        match client.request(&Request::Status).await {
            Ok(Reply::Status(status)) => self.note_room(&status),
            Ok(_) => return ClientError::Malformed,
            Err(error) => return error,
        }
        // Anything may have changed while there was no subscription.
        self.refresh();
        let mut progress = HashMap::new();
        let mut reply = client.request(&Request::Subscribe).await;
        loop {
            match reply {
                Ok(Reply::Activity(activity)) => self.pass_on(activity, &mut progress),
                Ok(Reply::Done) => self.refresh(),
                Ok(_) => return ClientError::Malformed,
                Err(error) => return error,
            }
            reply = client.next().await;
        }
    }

    fn pass_on(&self, mut activity: Activity, progress: &mut HashMap<u64, Instant>) {
        activity.use_codes(PAGE_CODES);
        match &activity {
            Activity::Moved(transfer) if !is_due(transfer, progress) => return,
            Activity::Problem(failure) => self.remember(failure.clone()),
            _ => {}
        }
        self.send(Update::Activity(activity.into()));
    }

    fn refresh(&self) {
        self.send(Update::Activity(Activity::StatusChanged.into()));
        self.send(Update::Activity(Activity::HistoryChanged.into()));
    }

    fn send(&self, update: Update) {
        // Fails only when no page is open.
        let _ = self.updates.send(update);
    }

    /// A repeated problem is counted, so it cannot push out the others.
    fn remember(&self, failure: Failure) {
        let mut problems = lock(&self.problems);
        let same = problems.iter().position(|p| p.failure == failure);
        let times = same
            .and_then(|index| problems.remove(index))
            .map_or(1, |problem| problem.times.saturating_add(1));
        problems.push_front(Problem {
            at: unix_millis(SystemTime::now()),
            times,
            failure,
        });
        problems.truncate(MAX_PROBLEMS);
    }
}

pub(crate) fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_due(transfer: &Transfer, progress: &mut HashMap<u64, Instant>) -> bool {
    if transfer.failed || transfer.done >= transfer.total {
        progress.remove(&transfer.id);
        return true;
    }
    let now = Instant::now();
    if let Some(last) = progress.get(&transfer.id)
        && now.duration_since(*last) < PROGRESS_EVERY
    {
        return false;
    }
    if progress.len() >= MAX_TRACKED {
        progress.clear();
    }
    progress.insert(transfer.id, now);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use murmur_proto::{Direction, Moving};

    fn failure(code: &str) -> Failure {
        Failure {
            code: code.into(),
            message: "m".into(),
            why: "w".into(),
            fix: "f".into(),
        }
    }

    #[test]
    fn repeated_problems_are_counted_and_the_list_is_bounded() {
        let hub = Hub::new();
        hub.remember(failure("first"));
        hub.remember(failure("other"));
        hub.remember(failure("first"));
        let problems = hub.problems();
        assert_eq!(problems.len(), 2);
        assert_eq!((problems[0].times, problems[1].times), (2, 1));
        for n in 0..100 {
            hub.remember(failure(&n.to_string()));
        }
        assert_eq!(hub.problems().len(), MAX_PROBLEMS);
    }

    #[tokio::test(start_paused = true)]
    async fn progress_is_thinned_but_the_end_is_always_sent() {
        let hub = Hub::new();
        let mut updates = hub.follow();
        let mut progress = HashMap::new();
        for done in 0..=100 {
            let transfer = Transfer {
                picture: None,
                id: 1,
                direction: Direction::Sending,
                what: Moving::File,
                machine: "laptop".parse().unwrap(),
                name: "a".into(),
                done,
                total: 100,
                failed: false,
            };
            hub.pass_on(Activity::Moved(transfer), &mut progress);
        }
        let mut seen = Vec::new();
        while let Ok(Update::Activity(activity)) = updates.try_recv() {
            if let Activity::Moved(transfer) = *activity {
                seen.push(transfer.done);
            }
        }
        assert_eq!(seen, [0, 100]);
        assert!(progress.is_empty());
    }
}
