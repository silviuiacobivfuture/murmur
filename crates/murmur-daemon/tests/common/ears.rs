//! Loudspeakers that write down what they play, and machines that have them.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

use murmur_core::{Diagnostic, Sound};
use murmur_daemon::{SoundError, Speaker};
use murmur_proto::{
    Reply, Request, Sender, SoundAsk, SoundChange, SoundKind, SoundReply, SoundState, Status,
    TurnEnd,
};
use tokio::time::{Instant, sleep};

use super::{
    Machine, PATIENCE,
    wire::{Line, Wire},
};

/// Longer than one machine asks the others, and longer than the wait after it.
pub const QUIET: Duration = Duration::from_secs(4);
/// What happens within 10 seconds of a sound belongs to it.
pub const APART: Duration = Duration::from_secs(11);

type Heard = Arc<Mutex<Vec<(usize, Sound, u8)>>>;

/// What the machines have instead of loudspeakers.
#[derive(Default)]
pub struct Ears {
    pub heard: Heard,
    /// By the number of the machine: nothing plays there.
    pub muted: [Arc<AtomicBool>; 3],
    /// It says that it can play, and then it fails.
    pub broken: [Arc<AtomicBool>; 3],
}

pub fn failure() -> murmur_proto::Failure {
    let error = SoundError::Nothing;
    murmur_proto::Failure {
        code: error.code().into(),
        message: error.to_string(),
        why: error.why(),
        fix: error.fix(),
    }
}

impl Ears {
    pub fn speaker(&self, machine: usize) -> Option<Speaker> {
        let heard = self.heard.clone();
        let muted = self.muted[machine].clone();
        let broken = self.broken[machine].clone();
        Some(Speaker {
            check: Arc::new(move || match muted.load(Relaxed) {
                true => Err(failure()),
                false => Ok("a test".into()),
            }),
            play: Arc::new(move |sound, volume| {
                if broken.load(Relaxed) {
                    return Err(failure());
                }
                heard.lock().unwrap().push((machine, sound, volume));
                Ok(())
            }),
        })
    }

    pub fn all(&self) -> Vec<(usize, Sound, u8)> {
        self.heard.lock().unwrap().clone()
    }

    /// Waits for the next sound, and then long enough for a wrong second one.
    pub async fn next(&self, before: usize) -> (usize, Sound, u8) {
        let end = Instant::now() + PATIENCE;
        while self.all().len() == before {
            assert!(Instant::now() < end, "silence");
            sleep(Duration::from_millis(20)).await;
        }
        sleep(QUIET).await;
        let all = self.all();
        assert_eq!(all.len(), before + 1, "{all:?}");
        all[before]
    }

    pub async fn silence(&self, before: usize) {
        sleep(QUIET + Duration::from_secs(2)).await;
        assert_eq!(self.all().len(), before, "{:?}", self.all());
    }
}

/// `m0`, which is the main machine, and others, with the agents `one` on `m0` and `two`
/// on `m1`.
pub async fn fleet(count: usize) -> (Arc<Wire>, Vec<Machine>, Ears) {
    let wire = Wire::new(Line::default());
    let ears = Ears::default();
    let fleet = wire.fleet_with(count, |index| ears.speaker(index)).await;
    fleet[0].enable("sa", "One").await;
    fleet[1].enable("sb", "Two").await;
    let agents = |status: &Status| {
        let agents = status.machines.iter().map(|machine| machine.agents.len());
        agents.sum::<usize>() == 2
    };
    for machine in &fleet {
        machine.until("both agents", agents).await;
        let main = |status: &Status| status.roles.main.is_some();
        machine.until("a main machine", main).await;
    }
    // The group of the own machines comes together a moment after the room.
    for machine in &fleet {
        let answers = |state: &SoundState| {
            let there = state.machines.iter().filter(|one| one.volume.is_some());
            there.count() == count
        };
        until_state(machine, "all machines answer", answers).await;
    }
    // This computer may be hot or its disk full, and machines go away on purpose here.
    let (kind, sound) = (SoundKind::Machines, None);
    set(&fleet[0], SoundChange::Kind { kind, sound }).await;
    for machine in &fleet {
        let is_off = |state: &SoundState| state.settings.of(kind).is_none();
        until_state(machine, "no sound for machines", is_off).await;
    }
    (wire, fleet, ears)
}

pub fn waiting(count: usize) -> impl Fn(&Status) -> bool {
    move |status| status.approvals.len() == count
}

/// So many machines are online.
pub fn sees(count: usize) -> impl Fn(&Status) -> bool {
    move |status| status.machines.iter().filter(|m| m.online).count() == count
}

/// The Human touches the window of murmur there.
pub async fn touch(machine: &Machine, seconds_ago: u64) {
    here(machine, "", false, seconds_ago * 1000).await;
}

pub async fn here(machine: &Machine, place: &str, front: bool, ago: u64) {
    let ask = SoundAsk::Here {
        place: place.into(),
        name: "phone".into(),
        front,
        ago,
        ready: true,
    };
    machine.ask(Request::Sounds(ask)).await.unwrap();
}

/// The agent `one` writes to `two`, which needs a yes.
pub async fn needs(machine: &Machine, text: &str) {
    let one = Sender::Agent("one".parse().unwrap());
    let message = Request::Send {
        from: one,
        to: "two@m1".parse().unwrap(),
        text: text.into(),
        files: vec![],
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: false,
    };
    machine.ask(message).await.unwrap();
}

/// The agent `one` asks the Human.
pub async fn asks(machine: &Machine, text: &str) {
    let ask = Request::AskUser {
        claude_session: "sa".into(),
        text: text.into(),
        why: String::new(),
        options: vec![],
    };
    machine.ask(ask).await.unwrap();
}

/// The agent `one` works for a moment.
pub async fn ends_turn(machine: &Machine, end: Option<TurnEnd>) {
    for (working, end) in [(true, None), (false, end)] {
        let turn = Request::Turn {
            claude_session: "sa".into(),
            working,
            by_user: false,
            activity: None,
            title: None,
            answer: None,
            end,
        };
        machine.ask(turn).await.unwrap();
        // The daemon looks at what changed a moment later.
        sleep(Duration::from_secs(1)).await;
    }
}

pub async fn set(machine: &Machine, change: SoundChange) {
    let ask = SoundAsk::Set { change };
    machine.ask(Request::Sounds(ask)).await.unwrap();
}

pub async fn set_kind(machine: &Machine, kind: SoundKind, sound: Option<Sound>) {
    set(machine, SoundChange::Kind { kind, sound }).await;
}

pub async fn state(machine: &Machine) -> SoundState {
    match machine.ask(Request::Sounds(SoundAsk::Show)).await.unwrap() {
        Reply::Sounds(SoundReply::State(state)) => *state,
        other => panic!("unexpected {other:?}"),
    }
}

pub async fn until_state(machine: &Machine, what: &str, done: impl Fn(&SoundState) -> bool) {
    let end = Instant::now() + PATIENCE;
    loop {
        let state = state(machine).await;
        if done(&state) {
            return;
        }
        assert!(Instant::now() < end, "never happened: {what}; {state:#?}");
        sleep(Duration::from_millis(50)).await;
    }
}
