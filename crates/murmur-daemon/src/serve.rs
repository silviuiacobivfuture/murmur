//! Starts everything and keeps it running.

use std::{path::PathBuf, sync::Arc, time::Duration};

use murmur_client::{Lines, Listener, Stream};
use murmur_core::MachineId;
use murmur_net::{Accepted, Endpoint, Handshake, Members};
use murmur_proto::{Failure, Reply, Request};
use tokio::{
    sync::Semaphore,
    time::{sleep, timeout},
};

use crate::{
    DaemonError, Network, dial,
    fleet::{Fleet, Updater},
    host,
    hub::{Hub, Net, lock},
    link, nets,
    profile::Profile,
    requests,
    slots::Slots,
    upkeep, web,
};

const CLOSE_TIMEOUT: Duration = Duration::from_millis(250);
/// Local clients served at once. Each agent, window and phone needs a few.
const MAX_CLIENTS: usize = 256;
/// Clients told at once that there is no place. Further ones are just dropped.
const MAX_REFUSALS: usize = 16;
const ACCEPT_RETRIES: u32 = 100;
const ACCEPT_PAUSE: Duration = Duration::from_millis(200);
const REOPEN: Duration = Duration::from_secs(1);
/// Handshakes with other machines at once, for one address and for all.
const HANDSHAKES_EACH: usize = 16;
const HANDSHAKES: usize = 128;
/// With more than this many, machines must first prove their address.
const BUSY: usize = 32;

pub struct Config {
    /// Where keys, history and files are kept.
    pub folder: PathBuf,
    /// Where local clients connect.
    pub socket: PathBuf,
    pub network: Network,
    /// `None` where updates cannot be installed.
    pub updater: Option<Updater>,
}

/// What follows once the daemon has stopped its work.
enum Next {
    End,
    /// Begin without a session, after leaving one.
    Forget,
    /// The network socket failed, and nobody can reach this machine until it is
    /// opened again.
    Reopen,
    /// This machine is on another net now.
    Switched,
}

/// Runs the daemon until `shutdown` completes. Needs a multi-threaded runtime.
pub async fn run(config: Config, shutdown: impl Future<Output = ()>) -> Result<(), DaemonError> {
    let mut listener = Listener::bind(&config.socket).await?;
    tokio::pin!(shutdown);
    loop {
        let hub = Hub::open(
            Profile::open(&config.folder)?,
            config.network.clone(),
            config.socket.clone(),
            Fleet::new(config.updater.clone()),
        )?;
        let members = Arc::new(Membership(Arc::downgrade(&hub)));
        let address = config.network.listen_address();
        let net = Arc::new(Endpoint::bind(address, hub.key.clone(), members)?);
        config.network.bound(net.local_address()?);
        upkeep::apply_sending(&hub, &net)?;

        nets::refresh(&hub).await;
        hub.spawn(dial::connector(hub.clone(), net.clone()));
        hub.spawn(dial::watch_sleep(hub.clone()));
        hub.spawn(upkeep::run(hub.clone()));
        hub.spawn(web::resume(hub.clone()));
        let next = tokio::select! {
            () = &mut shutdown => Next::End,
            () = hub.restart.notified() => Next::Forget,
            () = hub.reopen.notified() => Next::Switched,
            () = accept_machines(hub.clone(), net.clone()) => Next::Reopen,
            error = accept_clients(&hub, &net, &mut listener) => {
                stop(&hub, &net).await;
                return Err(error);
            }
        };
        stop(&hub, &net).await;
        match next {
            Next::End => return Ok(()),
            Next::Forget => hub.profile.erase()?,
            Next::Switched => {}
            Next::Reopen => sleep(REOPEN).await,
        }
    }
}

/// Lets the endpoint ask about membership.
pub(crate) struct Membership(pub(crate) std::sync::Weak<Hub>);

impl Members for Membership {
    fn contains(&self, machine: &MachineId) -> bool {
        self.0.upgrade().is_some_and(|hub| hub.trusts(*machine))
    }
}

async fn stop(hub: &Arc<Hub>, net: &Net) {
    let mut tasks = std::mem::take(&mut *lock(&hub.tasks));
    tasks.shutdown().await;
    web::stop(hub).await;
    // Peers are told at once. Half-open connections would hold this up for
    // seconds, and nothing depends on them.
    let _ = timeout(CLOSE_TIMEOUT, net.close()).await;
    hub.deactivate();
}

/// Returns only if clients can no longer connect.
async fn accept_clients(hub: &Arc<Hub>, net: &Net, listener: &mut Listener) -> DaemonError {
    let places = Arc::new(Semaphore::new(MAX_CLIENTS));
    let refusals = Arc::new(Semaphore::new(MAX_REFUSALS));
    let mut failures = 0;
    loop {
        let stream = match listener.accept().await {
            Ok(stream) => stream,
            // Often passes, for example when too many files were open.
            Err(_) if failures < ACCEPT_RETRIES => {
                failures += 1;
                sleep(ACCEPT_PAUSE).await;
                continue;
            }
            Err(error) => return error.into(),
        };
        failures = 0;
        let Ok(place) = places.clone().try_acquire_owned() else {
            if let Ok(refusal) = refusals.clone().try_acquire_owned() {
                hub.spawn(async move {
                    turn_away(stream).await;
                    drop(refusal);
                });
            }
            continue;
        };
        let (hub, net) = (hub.clone(), net.clone());
        hub.clone().spawn(async move {
            requests::serve(hub, net, stream).await;
            drop(place);
        });
    }
}

/// Tells a client that there are too many.
async fn turn_away(stream: Stream) {
    let mut lines = Lines::new(stream);
    let reply = Reply::Failed(Failure::from(&DaemonError::Busy));
    let answer = async {
        // Closing before it has asked would look like a crash to it.
        let _ = lines.read::<Request>().await;
        lines.write(&reply).await
    };
    let _ = timeout(CLOSE_TIMEOUT, answer).await;
}

async fn accept_machines(hub: Arc<Hub>, net: Net) {
    let slots = Slots::new(HANDSHAKES_EACH, HANDSHAKES);
    while let Some(handshake) = net.accept().await {
        // Without a real address, a flood could use up all the places.
        let handshake = if slots.in_use() > BUSY {
            handshake.prove_address()
        } else {
            Some(handshake)
        };
        let Some(handshake) = handshake else { continue };
        // Dropping a handshake refuses it.
        if let Some(slot) = slots.take(handshake.address().ip()) {
            let task_hub = hub.clone();
            hub.spawn(async move { receive(task_hub, handshake, slot).await });
        }
    }
}

async fn receive<S>(hub: Arc<Hub>, handshake: Handshake, slot: S) {
    let limit = hub.network.guest_time();
    let accepted = timeout(limit, handshake.complete()).await;
    drop(slot);
    match accepted {
        Ok(Ok(Accepted::Member(peer))) => link::start(&hub, peer, false),
        Ok(Ok(Accepted::Joiner(peer))) => {
            let connection = peer.connection.clone();
            // One limit for everything, so that nobody can stay by being slow
            // at each step.
            let _ = timeout(limit, host::serve(hub, peer)).await;
            connection.close(0_u32.into(), b"");
        }
        // Refused or abandoned; the other side was told.
        Ok(Err(_)) | Err(_) => {}
    }
}
