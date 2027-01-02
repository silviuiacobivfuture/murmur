//! Somebody who took a machine of the Human: they have its key, and they follow no
//! rules. They do not know the PIN, nor the password.

use std::time::{Duration, Instant};

use murmur_core::{MachineId, Policy, PolicySource, Resolved, VersionVector};
use murmur_net::Peer;
use murmur_pair::{Asking, Joiner, Verifier, hash_pin};
use murmur_proto::{
    AgentInfo, AgentStatus, Event, FileAnswer, Knows, Opening, PeerAnswer, PeerAsk, PeerAsked,
    PeerMessage, PinMark, ProofStep, Request, Secret, Status,
};
use quinn::{RecvStream, SendStream};

use super::{
    Machine, PATIENCE,
    raw::{Raw, entries, hear, now, room, say, try_hello},
};

pub struct Thief {
    _raw: Raw,
    peer: Peer,
    room: [u8; 16],
    asker: MachineId,
    asked: MachineId,
    send: SendStream,
    _receive: RecvStream,
    versions: VersionVector,
    heard: u64,
}

impl Thief {
    /// Stops `machine`, takes its place and connects to `to`.
    pub async fn takes(machine: &mut Machine, to: &Machine) -> Self {
        machine.stop().await;
        Self::connects(machine, to).await
    }

    /// As one that was taken before.
    pub async fn connects(machine: &Machine, to: &Machine) -> Self {
        let raw = Raw::instead_of(machine);
        let end = Instant::now() + PATIENCE;
        let (peer, (send, receive, first)) = loop {
            let peer = raw.find(to).await;
            if let Some(heard) = try_hello(&peer).await {
                break (peer, heard);
            }
            assert!(Instant::now() < end, "it lets nobody in");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let PeerMessage::Hello { versions, .. } = first else {
            panic!("no hello");
        };
        Self {
            room: room(machine),
            asker: Raw::id_of(machine),
            asked: Raw::id_of(to),
            _raw: raw,
            peer,
            send,
            _receive: receive,
            versions,
            heard: 0,
        }
    }

    /// Waits until `to` has read all that was sent.
    pub async fn is_heard(&mut self, to: &Machine) {
        self.heard += 1;
        let marker = AgentInfo {
            name: format!("marker{}", self.heard).parse().unwrap(),
            title: String::new(),
            status: AgentStatus::Idle,
            policy: Resolved {
                policy: Policy::Ask,
                source: PolicySource::Default,
            },
            folder: String::new(),
            activity: String::new(),
            since: 0,
            joined: 0,
            hue: None,
        };
        let is_it = |s: &Status| {
            let mut agents = s.machines.iter().flat_map(|machine| &machine.agents);
            agents.any(|agent| agent.name == marker.name)
        };
        say(&mut self.send, &PeerMessage::Agents(vec![marker.clone()])).await;
        to.until("everything heard", is_it).await;
    }

    /// Replaces the PIN and the password of the room with their own.
    pub async fn forge(&mut self, to: &Machine, pin: &str, password: &str) -> PinMark {
        // Later than whatever the Human changed since.
        let changed = now() + 1000 + self.heard * 60_000;
        let hash = hash_pin(pin).unwrap();
        let bytes = Verifier::create(password).unwrap().to_bytes().to_vec();
        say(&mut self.send, &PeerMessage::Verifier { changed, bytes }).await;
        let hash_too = Some(hash.clone());
        let message = PeerMessage::Pin {
            changed,
            hash: hash_too,
        };
        say(&mut self.send, &message).await;
        self.is_heard(to).await;
        // It worked: this is what the whole room believes now.
        let pin_now = Request::Unlock {
            pin: Secret(pin.into()),
        };
        to.ask(pin_now).await.unwrap();
        PinMark {
            changed,
            hash,
            verifier: Verifier::of_pin(pin).unwrap().to_bytes().to_vec(),
        }
    }

    /// Replaces the password in the group of the machines, which has nothing else to forge.
    pub async fn replaces_password(&mut self, password: &str) {
        let bytes = Verifier::create(password).unwrap().to_bytes().to_vec();
        let changed = now() + 1000;
        say(&mut self.send, &PeerMessage::Verifier { changed, bytes }).await;
    }

    /// Writes into the log of the room.
    pub async fn writes(&mut self, machine: &Machine, to: &Machine, events: &[Event]) {
        let after = self.versions.seen(Raw::id_of(machine));
        self.writes_after(machine, after, events).await;
        self.is_heard(to).await;
    }

    /// The same number can be used for something else on another connection.
    pub async fn writes_after(&mut self, machine: &Machine, after: u64, events: &[Event]) {
        let entries = entries(machine, after, events);
        say(&mut self.send, &PeerMessage::Entries(entries)).await;
    }

    /// Waits until somebody fetches a file from it, begins to send it, and never goes on.
    pub async fn hangs_with_file(&self) -> SendStream {
        loop {
            let (mut send, mut receive) = self.peer.connection.accept_bi().await.unwrap();
            if !matches!(hear(&mut receive).await, Ok(PeerAsk::File(_))) {
                continue;
            }
            say(&mut send, &FileAnswer::Follows).await;
            // Screens hear of a file only once it takes a while.
            for _ in 0..3 {
                send.write_all(&[7; 600_000]).await.unwrap();
                tokio::time::sleep(Duration::from_millis(400)).await;
            }
            return send;
        }
    }

    /// The last entry of the machine in its place that the other side has.
    pub fn last(&self) -> u64 {
        self.versions.seen(self.asker)
    }

    pub async fn ask(&self, asked: &PeerAsked, typed: Option<(Knows, &str)>) -> PeerAnswer {
        let ask = serde_json::to_string(asked).unwrap();
        self.ask_with(ask.clone(), ask, typed).await
    }

    /// Asks for `sent`, with a proof for `proven`.
    pub async fn ask_with(
        &self,
        sent: String,
        proven: String,
        typed: Option<(Knows, &str)>,
    ) -> PeerAnswer {
        let (mut send, mut receive) = self.peer.connection.open_bi().await.unwrap();
        let started = typed.map(|(knows, secret)| (knows, Joiner::start(secret).unwrap()));
        let first = started
            .as_ref()
            .map(|(knows, (_, first))| (*knows, first.clone()));
        let opening = Opening {
            ask: sent,
            proof: first,
        };
        say(&mut send, &PeerAsk::Proven(opening)).await;
        let step = hear(&mut receive).await.unwrap();
        let answer = match (step, started) {
            (ProofStep::Answer(answer), _) => answer,
            (ProofStep::Prove(response), Some((knows, (joiner, _)))) => {
                let kind = match knows {
                    Knows::Pin => 0,
                    Knows::PinBefore => 1,
                    Knows::Password => 2,
                };
                let request = [&[kind], proven.as_bytes()].concat();
                let context = Asking {
                    room: self.room,
                    asker: self.asker,
                    asked: self.asked,
                    channel: self.peer.channel_binding().unwrap(),
                    request: *blake3::hash(&request).as_bytes(),
                };
                // They notice that it is wrong, and go on.
                let last = joiner.finish(&response, &context);
                let last = last.map_or_else(|_| vec![7; 64], |(_, last)| last);
                say(&mut send, &last).await;
                match hear(&mut receive).await.unwrap() {
                    ProofStep::Answer(answer) => answer,
                    ProofStep::Prove(_) => panic!("twice"),
                }
            }
            (ProofStep::Prove(_), None) => panic!("nothing to prove"),
        };
        serde_json::from_str(&answer).unwrap()
    }
}
