//! A network between test daemons that counts what passes, and can be slow,
//! narrow or lossy. Every machine sees the others only through it.

use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

use murmur_daemon::Speaker;
use tokio::{
    net::UdpSocket,
    sync::mpsc,
    time::{Instant, sleep, sleep_until},
};

use super::{Addresses, Machine, PASSWORD, all_online};

/// What an IPv4 and UDP header add to each packet.
const HEADERS: u64 = 28;
/// A narrow link keeps packets this long before it drops them.
const QUEUE: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, Default)]
pub struct Line {
    /// In each direction.
    pub delay: Duration,
    /// Every packet with this number is lost. 0 loses none.
    pub lose: u64,
    /// Bytes per second in each direction. 0 has no limit.
    pub rate: u64,
}

#[derive(Default)]
pub struct Wire {
    pub line: Line,
    packets: AtomicU64,
    bytes: AtomicU64,
    /// Addresses of this wire, as opposed to those of machines.
    fronts: Mutex<HashSet<SocketAddr>>,
    /// Pairs of machines, by their ports, between which nothing passes.
    cut: Mutex<HashSet<(u16, u16)>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Traffic {
    pub packets: u64,
    pub bytes: u64,
}

impl Wire {
    pub fn new(line: Line) -> Arc<Self> {
        Arc::new(Self {
            line,
            ..Self::default()
        })
    }

    pub fn traffic(&self) -> Traffic {
        Traffic {
            packets: self.packets.load(Relaxed),
            bytes: self.bytes.load(Relaxed),
        }
    }

    pub fn since(&self, before: Traffic) -> Traffic {
        let now = self.traffic();
        Traffic {
            packets: now.packets - before.packets,
            bytes: now.bytes - before.bytes,
        }
    }

    /// Waits until nothing but keep-alives passes, and returns the traffic.
    pub async fn settled(&self) -> Traffic {
        let mut last = self.traffic();
        loop {
            sleep(Duration::from_millis(1500)).await;
            let more = self.since(last);
            last = self.traffic();
            // Keep-alives are far smaller than anything else.
            if more.bytes <= more.packets * 80 {
                return last;
            }
        }
    }

    /// As `settled`, but returns what passed since `before`.
    pub async fn settled_since(&self, before: Traffic) -> Traffic {
        self.settled().await;
        self.since(before)
    }

    /// Loses everything between two machines from now on.
    pub fn cut(&self, one: &Machine, other: &Machine) {
        let (one, other) = (self.newest(one).port(), self.newest(other).port());
        let mut cut = self.cut.lock().unwrap();
        cut.extend([(one, other), (other, one)]);
    }

    /// Everything passes between all machines again.
    pub fn heal(&self) {
        self.cut.lock().unwrap().clear();
    }

    /// An address that leads to `target` through this wire.
    pub async fn to(self: &Arc<Self>, target: SocketAddr) -> SocketAddr {
        let front = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let address = front.local_addr().unwrap();
        self.fronts.lock().unwrap().insert(address);
        let wire = self.clone();
        tokio::spawn(async move {
            let mut buffer = vec![0; 65536];
            let mut lanes = HashMap::new();
            loop {
                let Ok((length, from)) = front.recv_from(&mut buffer).await else {
                    continue;
                };
                let lane = match lanes.entry(from) {
                    Entry::Occupied(lane) => lane.into_mut(),
                    Entry::Vacant(place) => {
                        place.insert(wire.open(front.clone(), from, target).await)
                    }
                };
                let _ = lane.send(buffer[..length].to_vec());
            }
        });
        address
    }

    /// Both directions between two machines. Returns the one to `target`.
    async fn open(
        self: &Arc<Self>,
        front: Arc<UdpSocket>,
        from: SocketAddr,
        target: SocketAddr,
    ) -> mpsc::UnboundedSender<Vec<u8>> {
        let back = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        back.connect(target).await.unwrap();
        let there = self.lane(back.clone(), None, (from.port(), target.port()));
        let here = self.lane(front, Some(from), (target.port(), from.port()));
        tokio::spawn(async move {
            let mut buffer = vec![0; 65536];
            loop {
                if let Ok(length) = back.recv(&mut buffer).await {
                    let _ = here.send(buffer[..length].to_vec());
                }
            }
        });
        there
    }

    /// One direction between two machines.
    fn lane(
        self: &Arc<Self>,
        socket: Arc<UdpSocket>,
        to: Option<SocketAddr>,
        ends: (u16, u16),
    ) -> mpsc::UnboundedSender<Vec<u8>> {
        let (sender, mut packets) = mpsc::unbounded_channel::<Vec<u8>>();
        let (timed, mut due) = mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
        let wire = self.clone();
        tokio::spawn(async move {
            let mut free = Instant::now();
            while let Some(packet) = packets.recv().await {
                let line = wire.line;
                let size = packet.len() as u64 + HEADERS;
                let number = wire.packets.fetch_add(1, Relaxed) + 1;
                wire.bytes.fetch_add(size, Relaxed);
                if wire.cut.lock().unwrap().contains(&ends) {
                    continue;
                }
                if line.lose > 0 && number.is_multiple_of(line.lose) {
                    continue;
                }
                let now = Instant::now();
                if let Some(nanos) = (size * 1_000_000_000).checked_div(line.rate) {
                    free = free.max(now);
                    if free - now > QUEUE {
                        continue;
                    }
                    free += Duration::from_nanos(nanos);
                }
                let _ = timed.send((free.max(now) + line.delay, packet));
            }
        });
        tokio::spawn(async move {
            while let Some((at, packet)) = due.recv().await {
                if at > Instant::now() {
                    sleep_until(at).await;
                }
                let _ = match to {
                    Some(to) => socket.send_to(&packet, to).await,
                    None => socket.send(&packet).await,
                };
            }
        });
        sender
    }

    /// Starts a machine that no other one can find yet.
    pub async fn machine(self: &Arc<Self>) -> Machine {
        Machine::start(&Addresses::default()).await
    }

    /// Lets `from` find `to`, at its newest address.
    pub async fn show(self: &Arc<Self>, from: &Machine, to: &Machine) {
        let address = self.to(self.newest(to)).await;
        from.addresses.lock().unwrap().push(address);
    }

    fn newest(&self, machine: &Machine) -> SocketAddr {
        let fronts = self.fronts.lock().unwrap();
        let addresses = machine.addresses.lock().unwrap();
        let mut own = addresses.iter().filter(|a| !fronts.contains(a));
        *own.next_back().unwrap()
    }

    /// Machines `m0`, `m1` and so on, all connected to each other.
    pub async fn fleet(self: &Arc<Self>, count: usize) -> Vec<Machine> {
        self.fleet_with(count, |_| None).await
    }

    /// As `fleet`, with what plays the sounds on each.
    pub async fn fleet_with(
        self: &Arc<Self>,
        count: usize,
        speaker: impl Fn(usize) -> Option<Speaker>,
    ) -> Vec<Machine> {
        let new = async |index| {
            let mut machine = self.machine().await;
            if let Some(speaker) = speaker(index) {
                machine.stop().await;
                machine.speaker = Some(speaker);
                machine.resume().await;
            }
            machine
        };
        let first = new(0).await;
        first.create("m0").await;
        let mut fleet = vec![first];
        for index in 1..count {
            let new = new(index).await;
            let through = self.to(self.newest(&fleet[0])).await;
            let name = format!("m{index}");
            new.join_at(through, &name, PASSWORD).await.unwrap();
            for other in &fleet {
                self.show(&new, other).await;
                self.show(other, &new).await;
            }
            fleet.push(new);
            for machine in &fleet {
                machine.until("all online", all_online(index + 1)).await;
            }
        }
        fleet
    }
}
