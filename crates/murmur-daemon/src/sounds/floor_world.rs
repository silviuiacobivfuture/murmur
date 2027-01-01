//! A made-up group of machines, whose messages take a while, get lost or cross each
//! other. The same seed always gives the same run.

use murmur_proto::SoundWhy;

use super::super::*;

pub(super) const PATIENCE: At = 1_000;
pub(super) const BATCH: At = 250;

pub(super) fn id(index: usize) -> MachineId {
    MachineId([index as u8 + 1; 32])
}

pub(super) fn call(key: u64, kind: SoundKind) -> SoundCall {
    SoundCall {
        key,
        kind,
        news: None,
        late: false,
        again: false,
    }
}

pub(super) struct Dice(pub(super) u64);

impl Dice {
    pub(super) fn roll(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % below
    }
}

#[allow(clippy::large_enum_variant)]
pub(super) enum What {
    Learns(SoundCall),
    Looks,
    Asked {
        from: usize,
        number: u64,
        ask: PeerSounds,
    },
    Answered {
        from: usize,
        number: u64,
        reply: PeerSoundsReply,
    },
    /// The asker waits no longer.
    Ends {
        number: u64,
    },
    Heard(Vec<SoundCall>),
}

pub(super) struct Running {
    pub(super) number: u64,
    pub(super) asked: Vec<SoundCall>,
    pub(super) peers: Vec<usize>,
    pub(super) answers: Vec<(MachineId, PeerSoundsReply)>,
}

pub(super) struct World {
    pub(super) floors: Vec<Floor>,
    /// When each was used last. `None` cannot play.
    pub(super) used: Vec<Option<At>>,
    pub(super) why: Vec<SoundWhy>,
    pub(super) links: Vec<Vec<bool>>,
    /// Is there, but says nothing.
    pub(super) asleep: Vec<bool>,
    pub(super) running: Vec<Option<Running>>,
    pub(super) events: Vec<(At, u64, usize, What)>,
    pub(super) order: u64,
    pub(super) dice: Dice,
    pub(super) slowest: At,
    pub(super) played: Vec<(At, usize, Vec<SoundCall>)>,
}

impl World {
    pub(super) fn new(count: usize, seed: u64) -> Self {
        Self {
            floors: (0..count).map(|_| Floor::default()).collect(),
            used: vec![Some(0); count],
            why: vec![SoundWhy::Used; count],
            links: vec![vec![true; count]; count],
            asleep: vec![false; count],
            running: (0..count).map(|_| None).collect(),
            events: Vec::new(),
            order: 0,
            dice: Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            slowest: 150,
            played: Vec::new(),
        }
    }

    pub(super) fn cut(&mut self, one: usize, other: usize) {
        self.links[one][other] = false;
        self.links[other][one] = false;
    }

    pub(super) fn at(&mut self, at: At, machine: usize, what: What) {
        self.order += 1;
        self.events.push((at, self.order, machine, what));
    }

    pub(super) fn rank(&self, now: At, machine: usize) -> Option<SoundRank> {
        Some(SoundRank {
            why: self.why[machine],
            used: now.saturating_sub(self.used[machine]?),
            machine: id(machine),
        })
    }

    /// One that cannot play still tells the others.
    pub(super) fn asks_with(&self, now: At, machine: usize) -> SoundRank {
        self.rank(now, machine).unwrap_or(SoundRank {
            why: SoundWhy::Mute,
            used: u64::MAX,
            machine: id(machine),
        })
    }

    pub(super) fn send(&mut self, now: At, machine: usize, number: u64, ask: PeerSounds) {
        let PeerSounds::May { calls, .. } = &ask else {
            panic!("no question");
        };
        let count = self.floors.len();
        let is_peer = |other: &usize| *other != machine && self.links[machine][*other];
        let peers: Vec<_> = (0..count).filter(is_peer).collect();
        self.running[machine] = Some(Running {
            number,
            asked: calls.clone(),
            peers: peers.clone(),
            answers: Vec::new(),
        });
        for peer in peers {
            let arrives = now + 1 + self.dice.roll(self.slowest);
            let ask = ask.clone();
            let from = machine;
            self.at(arrives, peer, What::Asked { from, number, ask });
        }
        self.at(now + PATIENCE, machine, What::Ends { number });
        self.settle(now, machine, false);
    }

    pub(super) fn settle(&mut self, now: At, machine: usize, is_over: bool) {
        let running = self.running[machine].as_ref();
        if !running.is_some_and(|run| is_over || run.answers.len() == run.peers.len()) {
            return;
        }
        let run = self.running[machine].take().unwrap();
        let floor = &mut self.floors[machine];
        match floor.answered(now, run.number, &run.asked, &run.answers) {
            Next::Play(calls) => {
                if self.used[machine].is_some() {
                    self.played.push((now, machine, calls.clone()));
                }
                for peer in 0..self.floors.len() {
                    if peer != machine && self.links[machine][peer] {
                        let arrives = now + 1 + self.dice.roll(self.slowest);
                        self.at(arrives, peer, What::Heard(calls.clone()));
                    }
                }
            }
            Next::Again(ask) => return self.send(now, machine, run.number, ask),
            Next::Wait => {}
        }
        self.look_later(now, machine);
    }

    pub(super) fn look_later(&mut self, now: At, machine: usize) {
        if let Some(next) = self.floors[machine].next(now) {
            self.at(next.max(now + 1), machine, What::Looks);
        }
    }

    pub(super) fn run(&mut self) {
        while let Some(first) = (0..self.events.len()).min_by_key(|index| {
            let (at, order, ..) = &self.events[*index];
            (*at, *order)
        }) {
            let (now, _, machine, what) = self.events.swap_remove(first);
            assert!(now < 120_000, "it never ends");
            if self.asleep[machine] {
                continue;
            }
            match what {
                What::Learns(call) => {
                    if self.floors[machine].want(now, &[call]) {
                        self.at(now + BATCH, machine, What::Looks);
                    }
                }
                What::Looks => {
                    if self.running[machine].is_some() {
                        continue;
                    }
                    let rank = self.asks_with(now, machine);
                    match self.floors[machine].begin(now, rank) {
                        Some((number, ask)) => self.send(now, machine, number, ask),
                        None => self.look_later(now, machine),
                    }
                }
                What::Asked { from, number, ask } => {
                    let PeerSounds::May {
                        rank,
                        calls,
                        instead,
                    } = ask
                    else {
                        continue;
                    };
                    let own = self.rank(now, machine);
                    let floor = &mut self.floors[machine];
                    let before = floor.number();
                    let reply = floor.asked(now, rank, &calls, &instead, own);
                    let resumed = floor.resume(before);
                    let arrives = now + 1 + self.dice.roll(self.slowest);
                    let back = What::Answered {
                        from: machine,
                        number,
                        reply,
                    };
                    self.at(arrives, from, back);
                    if let Some((number, ask)) = resumed {
                        self.send(now, machine, number, ask);
                    }
                }
                What::Answered {
                    from,
                    number,
                    reply,
                } => {
                    if let Some(run) = &mut self.running[machine]
                        && run.number == number
                    {
                        run.answers.push((id(from), reply));
                        self.settle(now, machine, false);
                    }
                }
                What::Ends { number } => {
                    let is_running = |run: &Running| run.number == number;
                    if self.running[machine].as_ref().is_some_and(is_running) {
                        self.settle(now, machine, true);
                    }
                }
                What::Heard(calls) => {
                    self.floors[machine].heard(now, &calls);
                }
            }
        }
    }
}
