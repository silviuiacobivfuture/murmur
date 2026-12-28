//! Connections that only read what an agent did. Waiting for something new
//! takes long, and nothing else the Human does may wait for that.
//!
//! With a PIN such a connection has to be unlocked, which needs the PIN itself.
//! Since that is never kept, they are made at the moment it is given.

use std::sync::Arc;

use murmur_client::{Client, ClientError};
use murmur_proto::{Reply, Request, Secret};
use tokio::{
    select,
    sync::{Mutex, watch},
};

use crate::target::{Target, on};

/// Set while unlocked. Requests on it are answered one after the other.
type Place = Arc<Mutex<Option<Client>>>;

pub struct WorkLink {
    target: Arc<Target>,
    /// For what waits, and for what is answered at once.
    waiting: Place,
    reading: Place,
    /// Whether somebody looks at the work of an agent.
    seen: watch::Sender<bool>,
    /// Goes up when the Human looks at another agent, which ends the waiting for
    /// the one before.
    passed: watch::Sender<u64>,
    /// Goes up with every lock, which ends whatever runs.
    turn: watch::Sender<u64>,
}

impl WorkLink {
    pub fn new(target: Arc<Target>) -> Self {
        Self {
            target,
            waiting: Place::default(),
            reading: Place::default(),
            seen: watch::Sender::new(false),
            passed: watch::Sender::new(0),
            turn: watch::Sender::new(0),
        }
    }

    /// Tells whether somebody looks. Requests end at once if nobody does, except
    /// on an unlocked connection: closing that would ask for the PIN again. So
    /// nothing should wait long on those.
    pub fn show(&self, seen: bool) {
        self.seen
            .send_if_modified(|known| std::mem::replace(known, seen) != seen);
    }

    /// Ends what waits for news, as `show` does, but somebody still looks.
    pub fn skip(&self) {
        self.passed.send_modify(|passed| *passed += 1);
    }

    pub async fn ask(&self, request: &Request) -> Result<Reply, ClientError> {
        let mut turn = self.turn.subscribe();
        let place = if waits(request) {
            &self.waiting
        } else {
            &self.reading
        };
        select! {
            result = self.ask_in(place, request) => result,
            // The connection in use ends here as well.
            _ = turn.changed() => Err(ClientError::Disconnected),
        }
    }

    async fn ask_in(&self, place: &Place, request: &Request) -> Result<Reply, ClientError> {
        let mut kept = place.lock().await;
        // Whatever ends this early, the connection is out of step then.
        let Some(mut client) = kept.take() else {
            drop(kept);
            let mut seen = self.seen.subscribe();
            let mut passed = self.passed.subscribe();
            return select! {
                result = self.target.send(request) => result,
                _ = seen.wait_for(|seen| !seen) => Err(ClientError::Disconnected),
                _ = passed.changed(), if waits(request) => Err(ClientError::Disconnected),
            };
        };
        let result = on(&mut client, request).await;
        if matches!(result, Ok(_) | Err(ClientError::Refused(_))) {
            *kept = Some(client);
        }
        result
    }

    /// Makes both connections in the background. Whoever asks waits for them.
    pub async fn unlock(&self, pin: &Secret) {
        self.lock();
        let began = *self.turn.borrow();
        for place in [&self.waiting, &self.reading] {
            let mut kept = place.clone().lock_owned().await;
            let (target, pin, turn) = (self.target.clone(), pin.clone(), self.turn.subscribe());
            tokio::spawn(async move {
                let client = target.unlocked(&pin).await.ok();
                *kept = client.filter(|_| *turn.borrow() == began);
            });
        }
    }

    /// Closes the connections. What still runs on them ends.
    pub fn lock(&self) {
        self.turn.send_modify(|turn| *turn += 1);
        for place in [&self.waiting, &self.reading] {
            if let Ok(mut kept) = place.try_lock() {
                *kept = None;
            }
        }
    }
}

fn waits(request: &Request) -> bool {
    matches!(request, Request::Work(ask) if ask.wait_ms > 0)
}
