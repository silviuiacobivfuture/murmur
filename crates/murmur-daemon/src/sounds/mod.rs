//! Sounds for what the Human should know, on exactly one of their machines.
//!
//! The rule: it plays where the Human used a machine or a page of murmur last. If they
//! used none in the last 5 minutes, it is the main machine. One that is off, muted or
//! without sound is passed over. The Human can also choose a machine.
//!
//! `calls` says what wants a sound, `places` where one can play here, `floor` who may
//! play, and `group` is the way to the other machines and to the settings, which are the
//! same on all of them.

mod borrowed;
mod calls;
mod clock;
mod floor;
mod group;
mod places;

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::Duration,
};

use jiff::{Timestamp, tz::TimeZone};
use murmur_core::{MachineId, Sound};
use murmur_proto::{
    Activity, Failure, LastSound, PeerSounds, Reply, Silence, SoundAsk, SoundCall, SoundChange,
    SoundKind, SoundSettings, SoundWhy, USUAL_VOLUME,
};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{Notify, watch},
    time::sleep,
};

use self::{
    calls::Watch,
    clock::Clock,
    floor::{At, Floor, Next},
    places::{Here, Place, Places},
};
pub(crate) use self::{
    group::{answer, facts, heard},
    places::desk,
};
use crate::{
    DaemonError, LoginError, SoundError,
    clients::By,
    house::House,
    hub::{lock, now},
    log::events,
};

/// Belongs to the machine and to no room.
pub(crate) const FILE: &str = "sounds.json";
/// What happens this close together is one sound. It also gives all machines the time to
/// hear of it.
const BATCH: Duration = Duration::from_millis(250);
const IDLE: Duration = Duration::from_secs(20);
/// `quiet` for a page. A late sound has half the volume.
const LOUD: u8 = 100;

type Check = Arc<dyn Fn() -> Result<String, Failure> + Send + Sync>;
type Play = Arc<dyn Fn(Sound, u8) -> Result<(), Failure> + Send + Sync>;

/// Plays sounds on this machine. Both parts block for a moment.
#[derive(Clone)]
pub struct Speaker {
    /// What plays them, or why nothing can now.
    pub check: Check,
    /// Returns once the sound is over.
    pub play: Play,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    volume: u8,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            volume: USUAL_VOLUME,
        }
    }
}

/// In `House`.
#[derive(Default)]
pub(crate) struct State {
    /// `None` where nothing can play a sound.
    speaker: Option<Speaker>,
    floor: Mutex<Floor>,
    clock: Mutex<Clock>,
    places: Mutex<Places>,
    /// What the desktop part measured, and how often it did.
    used: watch::Sender<(u64, Option<u64>)>,
    /// From activities, until the next look.
    told: Mutex<Vec<SoundCall>>,
    wake: Notify,
    last: Mutex<Option<LastSound>>,
}

impl State {
    pub(crate) fn new(speaker: Option<Speaker>) -> Self {
        Self {
            speaker,
            ..Self::default()
        }
    }

    /// Everything that screens are told comes by here.
    pub(crate) fn note(&self, activity: &Activity) {
        if let Some(call) = calls::of_activity(activity) {
            lock(&self.told).push(call);
            self.wake.notify_one();
        }
    }

    fn at(&self) -> At {
        lock(&self.clock).at()
    }

    fn last(&self) -> Option<LastSound> {
        lock(&self.last).clone()
    }

    fn keep_last(&self, new: Option<LastSound>) {
        let mut last = lock(&self.last);
        if new
            .as_ref()
            .is_some_and(|new| last.as_ref().is_none_or(|last| last.at < new.at))
        {
            *last = new;
        }
    }
}

fn nothing() -> Failure {
    Failure::from(&DaemonError::from(SoundError::Nothing))
}

fn own_id(house: &House) -> MachineId {
    let group = house.own.group();
    group.map_or_else(|| house.first().hub.key.id(), |group| group.key.id())
}

pub(crate) fn settings(house: &House) -> SoundSettings {
    group::settings(house)
}

fn minute() -> u16 {
    let now = Timestamp::now().to_zoned_datetime(TimeZone::system());
    now.hour() as u16 * 60 + now.minute() as u16
}

/// Follows everything that wants a sound for as long as murmur runs.
pub(crate) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    let mut watch = Watch::default();
    let mut away = HashSet::new();
    let mut since = None;
    loop {
        changes.borrow_and_update();
        let state = &house.sounds;
        let at = state.at();
        let settings = settings(&house);
        let mut found = tokio::task::block_in_place(|| watch.look(&house, at));
        found.calls.append(&mut lock(&state.told));
        let gone = group::away(&house);
        // Once, when it went, and not for as long as it is away.
        found
            .calls
            .extend(gone.iter().filter(|call| !away.contains(&call.key)));
        away = gone.iter().map(|call| call.key).collect();
        // The same everywhere, so nobody else plays them either.
        found
            .calls
            .retain(|call| settings.on && settings.of_call(call).is_some());
        let next = {
            let mut floor = lock(&state.floor);
            floor.withdraw(|key| found.over.contains(&key));
            floor.want(at, &found.calls);
            floor.next(at)
        };
        let settles = lock(&state.clock).settles();
        since = next.map(|_| since.unwrap_or(at));
        let batch = since.unwrap_or(at) + BATCH.as_millis() as At;
        let begins = next.map(|next| Duration::from_millis(next.max(batch).saturating_sub(at)));
        let begins = begins.map(|wait| wait.max(settles));
        let dialog = watch.next();
        let dialog = dialog.map(|due| Duration::from_millis(due.saturating_sub(at)));
        let pause = begins
            .into_iter()
            .chain(dialog)
            .min()
            .unwrap_or(IDLE)
            .min(IDLE);
        let is_due = tokio::select! {
            () = sleep(pause) => begins.is_some_and(|wait| wait <= pause),
            changed = changes.changed() => {
                if changed.is_err() { return }
                // Several things often change at once.
                sleep(BATCH).await;
                begins.is_some_and(|wait| wait <= BATCH)
            }
            () = state.wake.notified() => false,
        };
        if is_due {
            since = None;
            begin(&house).await;
        }
    }
}

/// Asks the others for what waits here.
async fn begin(house: &Arc<House>) {
    let state = &house.sounds;
    let places = places::all(house).await;
    let Some(best) = places.first() else { return };
    let begun = lock(&state.floor).begin(state.at(), best.rank);
    if let Some((number, ask)) = begun {
        go_on(house, &places, number, ask).await;
    }
}

/// Asks until it is clear who plays, and plays if it is this machine.
async fn go_on(house: &Arc<House>, places: &[Place], number: u64, mut ask: PeerSounds) {
    let state = &house.sounds;
    loop {
        let answers = group::ask_all(house, &ask).await;
        let PeerSounds::May { calls, .. } = &ask else {
            return;
        };
        let next = lock(&state.floor).answered(state.at(), number, calls, &answers);
        match next {
            Next::Again(more) => ask = more,
            Next::Wait => return,
            Next::Play(calls) => return play(house, places, calls).await,
        }
    }
}

async fn play(house: &Arc<House>, places: &[Place], calls: Vec<SoundCall>) {
    let state = &house.sounds;
    let settings = settings(house);
    let done = |last| PeerSounds::Done {
        calls: calls.clone(),
        last,
    };
    // The most urgent that is not off.
    let heard = calls
        .iter()
        .filter_map(|call| Some((call.kind, settings.of_call(call)?)));
    let first = heard.min_by_key(|(kind, _)| *kind);
    let is_mute = |place: &&Place| place.rank.why == SoundWhy::Mute;
    let places: Vec<_> = places.iter().filter(|place| !is_mute(place)).collect();
    let (Some((kind, usual)), Some(best), None) = (
        first,
        places.first(),
        silence(&settings, places.first().copied()),
    ) else {
        group::tell_all(house, &done(None)).await;
        return;
    };
    let is_late = calls.iter().all(|call| call.late);
    let (sound, share) = match is_late {
        true => (Sound::Soft, LOUD / 2),
        false => (usual, LOUD),
    };
    let volume = (u16::from(places::volume(house)) * u16::from(share) / 100) as u8;
    let mut played = None;
    for place in [*best].into_iter().chain(places.iter().skip(1).copied()) {
        let volume = match place.page {
            Some(_) => share,
            None => volume,
        };
        match places::play(house, place, sound, volume).await {
            Ok(()) => {
                played = Some(place);
                break;
            }
            Err(why) => events::not_shown(house, "A sound was not played", &why),
        }
    }
    let Some(place) = played else {
        lock(&state.floor).give_back(state.at(), calls.clone());
        group::tell_all(house, &PeerSounds::Failed { calls }).await;
        return;
    };
    let last = group::own_name(house).map(|machine| LastSound {
        at: now(),
        kind,
        machine,
        page: place.page.as_ref().map(|(_, name)| name.clone()),
    });
    state.keep_last(last.clone());
    group::tell_all(house, &done(last)).await;
}

fn silence(settings: &SoundSettings, place: Option<&Place>) -> Option<Silence> {
    let is_seen = settings.not_in_front && place.is_some_and(|place| place.front);
    let silence = settings.silence(now(), minute());
    silence.or(is_seen.then_some(Silence::InFront))
}

/// For the clients of this machine. `guard` and `login` let them in.
pub(crate) async fn handle(house: &House, ask: SoundAsk, by: &By) -> Result<Reply, DaemonError> {
    // Not even where an agent could do it because nobody uses the password yet.
    if by.is_agent && ask != SoundAsk::Show {
        return Err(LoginError::Agent.into());
    }
    match ask {
        SoundAsk::Show => return group::show(house).await,
        SoundAsk::Set { change } => {
            let machine = match &change {
                SoundChange::Machine {
                    machine: Some(name),
                } => Some(group::find(house, name)?),
                _ => None,
            };
            group::change(house, |settings| {
                if matches!(change, SoundChange::Machine { .. }) {
                    settings.machine = machine;
                }
                settings.change(change);
            })?;
        }
        SoundAsk::Volume { volume } => {
            places::set_volume(house, volume)?;
            house.tell_all(&Activity::StatusChanged);
        }
        SoundAsk::Test { sound } => {
            let sound = sound.or(settings(house).of(SoundKind::Needs));
            let sound = sound.unwrap_or(Sound::Call);
            let state = &house.sounds;
            let failed = |failure| DaemonError::from(murmur_client::ClientError::Refused(failure));
            places::check(state).await.map_err(failed)?;
            let volume = places::volume(house);
            if volume == 0 {
                return Err(SoundError::VolumeZero.into());
            }
            let place = Place {
                rank: places::nowhere(house),
                page: None,
                front: false,
            };
            places::play(house, &place, sound, volume)
                .await
                .map_err(failed)?;
        }
        SoundAsk::Here {
            place,
            name,
            front,
            ago,
            ready,
        } => places::here(
            &house.sounds,
            Here {
                place,
                name,
                front,
                ago,
                ready,
            },
        ),
        SoundAsk::Played { id, done } => places::played(&house.sounds, id, done),
        // `clients` serves the desktop part.
        SoundAsk::Desk | SoundAsk::Used { .. } => {
            return Err(murmur_engine::EngineError::Internal.into());
        }
    }
    Ok(Reply::Done)
}
