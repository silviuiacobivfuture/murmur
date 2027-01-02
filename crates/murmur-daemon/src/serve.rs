//! Starts everything and keeps it running.

use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use murmur_client::{Listener, Stream};
use murmur_net::{Accepted, Handshake, NetError, Port};
use murmur_proto::{Failure, LogLevel, LogPart, Reply, Request};
use tokio::{
    sync::Semaphore,
    task::block_in_place,
    time::{Instant, sleep, timeout},
};

use crate::{
    DaemonError, FindClaude, FindPlace, FindTools, Network, Program, Starter, Timing, backup,
    clients::{Visitor, attend},
    fleet::Updater,
    host,
    house::House,
    lines::Lines,
    link,
    log::{self, Journal},
    news::Checker,
    slots::Slots,
    sounds::Speaker,
    start, vitals,
};

/// Time for a stranger to complete everything it may do. Joining includes stretching the
/// password, which a slow or busy machine needs seconds for. Tests have the same limit:
/// a shorter one ended their joins as soon as the computer was busy.
const GUEST_TIME: Duration = Duration::from_secs(10);
const CLOSE_TIMEOUT: Duration = Duration::from_millis(250);
/// Local clients served at once. Each agent, window and phone needs a few.
const MAX_CLIENTS: usize = 256;
/// Clients told at once that there is no place. Further ones are just dropped.
const MAX_REFUSALS: usize = 16;
const ACCEPT_RETRIES: u32 = 100;
const ACCEPT_PAUSE: Duration = Duration::from_millis(200);
const REOPEN: Duration = Duration::from_secs(1);
/// How long the port may take to be free once this daemon closed it.
const PORT_FREE: Duration = Duration::from_secs(20);
const PORT_PAUSE: Duration = Duration::from_millis(50);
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
    /// `None` where murmur cannot start a Claude.
    pub starter: Option<Starter>,
    /// The murmur that starts the shell of a terminal in the page, see
    /// `TERMINAL_HELPER`. `None` where there is none.
    pub terminal: Option<PathBuf>,
    /// Tells which Claudes are open. `None` where nobody can look for them.
    pub find_claude: Option<FindClaude>,
    /// Tells what is installed here, for the guide.
    pub find_tools: Option<FindTools>,
    pub timing: Timing,
    /// Which murmur this is: `VERSION`, except in tests.
    pub version: String,
    /// Looks for a new version. `None` where nobody can.
    pub news: Option<Checker>,
    /// Says where a client sits. `None` asks the system, as always except in tests.
    pub find_place: Option<FindPlace>,
    /// Does what only the program around the daemon can do. `None` where it is alone.
    pub program: Option<Program>,
    /// Plays sounds. `None` where nothing can.
    pub speaker: Option<Speaker>,
}

/// Runs the daemon until `shutdown` completes. Needs a multi-threaded runtime.
pub async fn run(config: Config, shutdown: impl Future<Output = ()>) -> Result<(), DaemonError> {
    run_shown(config, |_| {}, shutdown).await
}

/// Shows what is inside each time that it is opened, for tests.
pub(crate) async fn run_shown(
    config: Config,
    show: impl Fn(&Arc<House>),
    shutdown: impl Future<Output = ()>,
) -> Result<(), DaemonError> {
    let mut listener = Listener::bind(&config.socket).await?;
    tokio::pin!(shutdown);
    let (journal, mut no_log) = Journal::open(&config.folder);
    block_in_place(|| journal.started(&config.version));
    let mut patience = Duration::ZERO;
    loop {
        let port = listen(config.network.listen_address(), patience).await?;
        patience = PORT_FREE;
        // What came back from a backup goes into place while nothing is open.
        let settled = block_in_place(|| backup::settle(&config.folder));
        let house = House::open(&config, port, journal.clone()).await?;
        if let Err(problem) = settled {
            house.first().hub.problem(&problem);
        }
        if let Some(problem) = no_log.take() {
            house.first().hub.problem(&problem);
        }
        house.spawn(vitals::explain_end(journal.clone()));
        show(&house);
        let socket_failed = tokio::select! {
            () = &mut shutdown => {
                let is_shutdown = vitals::is_shutdown().await;
                block_in_place(|| {
                    journal.stopped(is_shutdown);
                    vitals::keep(&house);
                    start::keep_record(&house);
                });
                log::send_last(&house).await;
                house.close().await;
                return Ok(());
            }
            // This machine is on another net now, or a backup came back.
            () = house.reopen.notified() => {
                let text = "murmur opens its data and its connections again".into();
                journal.write(log::record(LogLevel::Info, LogPart::Nets, text));
                false
            }
            // Nobody can reach this machine until it is opened again.
            () = accept_machines(&house) => true,
            error = accept_clients(&house, &mut listener) => {
                house.close().await;
                return Err(error);
            }
        };
        house.close().await;
        if socket_failed {
            sleep(REOPEN).await;
        }
    }
}

/// Connections that just ended can hold the port for a moment. Without `patience`, opening
/// it again after a change of the net would end the daemon.
async fn listen(address: SocketAddr, patience: Duration) -> Result<Arc<Port>, DaemonError> {
    let started = Instant::now();
    loop {
        match Port::bind(address) {
            Err(NetError::Bind(_)) if started.elapsed() < patience => sleep(PORT_PAUSE).await,
            port => return Ok(port?),
        }
    }
}

/// Returns only if clients can no longer connect.
async fn accept_clients(house: &Arc<House>, listener: &mut Listener) -> DaemonError {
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
                house.spawn(async move {
                    turn_away(stream).await;
                    drop(refusal);
                });
            }
            continue;
        };
        attend(house, house.usual(), Visitor::new(stream, place), None);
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

async fn accept_machines(house: &Arc<House>) {
    let slots = Slots::new(HANDSHAKES_EACH, HANDSHAKES);
    while let Some(handshake) = house.port.accept().await {
        // Without a real address, a flood could use up all the places.
        let handshake = if slots.in_use() > BUSY {
            handshake.prove_address()
        } else {
            Some(handshake)
        };
        let Some(handshake) = handshake else { continue };
        // Dropping a handshake refuses it.
        if let Some(slot) = slots.take(handshake.address().ip()) {
            let task_house = house.clone();
            house.spawn(async move { receive(task_house, handshake, slot).await });
        }
    }
}

async fn receive<S>(house: Arc<House>, handshake: Handshake, slot: S) {
    let arrived = timeout(GUEST_TIME, handshake.complete()).await;
    drop(slot);
    // Otherwise refused or abandoned; the other side was told.
    let Ok(Ok(arrival)) = arrived else { return };
    let Some(room) = house.room_of(arrival.endpoint) else {
        return;
    };
    match arrival.accepted {
        Accepted::Member(peer) => link::start(&room.hub, peer, false),
        Accepted::Joiner(peer) => {
            let connection = peer.connection.clone();
            // One limit for everything, so that nobody can stay by being slow
            // at each step.
            let _ = timeout(GUEST_TIME, host::serve(&house, &room.hub, peer)).await;
            connection.close(0_u32.into(), b"");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, UdpSocket};

    use super::*;

    #[tokio::test]
    async fn a_port_that_is_still_held_is_waited_for() {
        let held = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = held.local_addr().unwrap();
        let refused = listen(address, Duration::ZERO).await;
        assert!(matches!(refused, Err(DaemonError::Net(NetError::Bind(_)))));
        tokio::spawn(async move {
            sleep(Duration::from_millis(300)).await;
            drop(held);
        });
        let port = listen(address, Duration::from_secs(20)).await.unwrap();
        assert_eq!(port.local_address().unwrap(), address);
    }
}
