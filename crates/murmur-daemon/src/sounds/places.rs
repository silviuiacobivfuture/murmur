//! Where a sound can play here: on this machine, or on a page in front that it serves.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use murmur_client::ClientError;
use murmur_core::Sound;
use murmur_proto::{
    ACTIVE_MILLIS, Activity, Failure, IN_FRONT_MILLIS, Reply, Request, SoundAsk, SoundRank,
    SoundReply, SoundWhy,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::spawn_blocking,
    time::timeout,
};

use super::{Kept, State};
use crate::{
    DaemonError, house::House, hub::lock, lines::Lines, main_role, profile::Profile, shared, web,
};

/// The desktop part answers within milliseconds. Nobody waits for a slow one.
const MEASURE: Duration = Duration::from_millis(400);
/// Whether something can play changes seldom, and to find out takes a program.
const CHECKED: Duration = Duration::from_secs(10);
/// A page that was told to play says so at once.
const PLAYED: Duration = Duration::from_millis(1_000);
/// Longer than any sound of murmur.
const PLAYS: Duration = Duration::from_secs(5);
const MOST_PAGES: usize = 32;

/// A window or page of murmur.
struct Screen {
    name: String,
    front: bool,
    ready: bool,
    used: Instant,
    said: Instant,
}

impl Screen {
    fn is_front(&self) -> bool {
        self.front && self.said.elapsed().as_millis() < u128::from(2 * IN_FRONT_MILLIS)
    }
}

#[derive(Default)]
pub(super) struct Places {
    /// The empty name is the window.
    screens: HashMap<String, Screen>,
    /// Asks the desktop part.
    desk: Option<mpsc::UnboundedSender<()>>,
    /// By the number of the sound that a page plays.
    playing: HashMap<u64, oneshot::Sender<bool>>,
    checked: Option<(Instant, Result<String, Failure>)>,
    numbers: u64,
}

/// One place, as good as it is now.
#[derive(Debug, Clone)]
pub(super) struct Place {
    pub(super) rank: SoundRank,
    /// The page, and what the Human calls its device. Else this machine itself.
    pub(super) page: Option<(String, String)>,
    /// murmur is in front of the Human there.
    pub(super) front: bool,
}

fn millis(since: Instant) -> u64 {
    since.elapsed().as_millis() as u64
}

/// By the desktop part, for as long as it runs. A new one takes the place of the old.
pub(crate) async fn desk(state: &State, lines: &mut Lines) -> Result<(), ClientError> {
    let (ask, mut asked) = mpsc::unbounded_channel();
    lock(&state.places).desk = Some(ask);
    loop {
        tokio::select! {
            wanted = asked.recv() => {
                if wanted.is_none() {
                    return Err(ClientError::Disconnected);
                }
                lines.write(&Reply::Sounds(SoundReply::Measure)).await?;
            }
            said = lines.read::<Request>() => match said? {
                Some(Request::Sounds(SoundAsk::Used { ago })) => {
                    state.used.send_modify(|(count, last)| {
                        *count += 1;
                        *last = ago;
                    });
                }
                _ => return Err(ClientError::Disconnected),
            }
        }
    }
}

/// Milliseconds since somebody used this machine, if anything can tell.
pub(super) async fn used(state: &State) -> Option<u64> {
    let mut answers: watch::Receiver<_> = state.used.subscribe();
    answers.borrow_and_update();
    let is_asked = lock(&state.places)
        .desk
        .as_ref()
        .is_some_and(|desk| desk.send(()).is_ok());
    let measured = match is_asked {
        true => match timeout(MEASURE, answers.changed()).await {
            Ok(Ok(())) => answers.borrow().1,
            _ => None,
        },
        false => None,
    };
    let places = lock(&state.places);
    let window = places.screens.get("").map(|window| millis(window.used));
    measured.into_iter().chain(window).min()
}

/// What plays here, or why nothing can.
pub(super) async fn check(state: &State) -> Result<String, Failure> {
    let Some(speaker) = state.speaker.clone() else {
        return Err(super::nothing());
    };
    if let Some((at, found)) = &lock(&state.places).checked
        && at.elapsed() < CHECKED
    {
        return found.clone();
    }
    let checked = timeout(MEASURE, spawn_blocking(move || (speaker.check)())).await;
    let found = match checked {
        Ok(Ok(found)) => found,
        _ => Err(super::nothing()),
    };
    lock(&state.places).checked = Some((Instant::now(), found.clone()));
    found
}

pub(super) fn volume(house: &House) -> u8 {
    let kept = house
        .profile()
        .and_then(|profile| profile.load(super::FILE));
    kept.ok().flatten().unwrap_or_else(Kept::default).volume
}

pub(super) fn set_volume(house: &House, volume: u8) -> Result<(), DaemonError> {
    let volume = volume.min(100);
    tokio::task::block_in_place(|| {
        Profile::open(&house.folder)?.save(super::FILE, &Kept { volume })
    })
}

/// Whether the Human calls this one their main machine.
fn is_main(house: &House) -> bool {
    let room = web::room(house);
    let is_main = room.hub.with(|active| {
        let main = main_role::roles(house, &room.hub, active).main;
        let own = active.engine.machines().into_iter();
        let mut own = own.filter(|(id, _)| *id == active.engine.id());
        let own = own.next().map(|(_, name)| name);
        Ok::<_, DaemonError>(main.is_some_and(|main| Some(main.machine) == own))
    });
    is_main.unwrap_or(false)
}

/// All places here that can play, the best first. If there is none, one that says so.
pub(super) async fn all(house: &House) -> Vec<Place> {
    let state = &house.sounds;
    let (used, can) = tokio::join!(used(state), check(state));
    let own = super::own_id(house);
    let is_chosen = super::settings(house).machine == Some(own);
    let is_active = |used: Option<u64>| used.is_some_and(|used| used < ACTIVE_MILLIS);
    let rank = |why, used: Option<u64>| SoundRank {
        why,
        used: used.unwrap_or(u64::MAX),
        machine: own,
    };
    let mut all = Vec::new();
    let is_loud = can.is_ok() && volume(house) > 0;
    let why = match is_active(used) {
        _ if is_chosen => SoundWhy::Chosen,
        true => SoundWhy::Used,
        false if is_main(house) => SoundWhy::Main,
        false => SoundWhy::Left,
    };
    let places = lock(&state.places);
    if is_loud {
        all.push(Place {
            rank: rank(why, used),
            page: None,
            front: places.screens.get("").is_some_and(Screen::is_front) && is_active(used),
        });
    }
    let pages = places
        .screens
        .iter()
        .filter(|(id, screen)| !id.is_empty() && screen.ready && screen.is_front());
    for (id, screen) in pages {
        let used = Some(millis(screen.used));
        let why = match is_active(used) {
            true => SoundWhy::Used,
            false => SoundWhy::Left,
        };
        all.push(Place {
            rank: rank(why, used),
            page: Some((id.clone(), screen.name.clone())),
            front: is_active(used),
        });
    }
    // The machine is before its pages if both are as good.
    all.sort_by_key(|place| place.rank);
    if all.is_empty() {
        all.push(Place {
            rank: rank(SoundWhy::Mute, None),
            page: None,
            front: false,
        });
    }
    all
}

/// For a sound that nobody has to agree to.
pub(super) fn nowhere(house: &House) -> SoundRank {
    SoundRank {
        why: SoundWhy::Chosen,
        used: 0,
        machine: super::own_id(house),
    }
}

pub(super) struct Here {
    pub(super) place: String,
    pub(super) name: String,
    pub(super) front: bool,
    pub(super) ago: u64,
    pub(super) ready: bool,
}

pub(super) fn here(state: &State, here: Here) {
    let now = Instant::now();
    let used = now
        .checked_sub(Duration::from_millis(here.ago))
        .unwrap_or(now);
    let screen = Screen {
        name: here.name.chars().take(60).collect(),
        front: here.front,
        ready: here.ready,
        used,
        said: now,
    };
    let mut places = lock(&state.places);
    let screens = &mut places.screens;
    screens.retain(|_, screen| screen.is_front() || millis(screen.used) < ACTIVE_MILLIS);
    if screens.len() < MOST_PAGES || screens.contains_key(&here.place) {
        screens.insert(here.place.chars().take(40).collect(), screen);
    }
}

pub(super) fn played(state: &State, id: u64, done: bool) {
    if let Some(waiting) = lock(&state.places).playing.remove(&id) {
        let _ = waiting.send(done);
    }
}

/// Plays it there. Returns once it is over, or cannot be.
pub(super) async fn play(
    house: &House,
    place: &Place,
    sound: Sound,
    volume: u8,
) -> Result<(), Failure> {
    let failed = || super::nothing();
    let state = &house.sounds;
    let Some((page, _)) = &place.page else {
        let speaker = state.speaker.clone().ok_or_else(failed)?;
        let play = spawn_blocking(move || (speaker.play)(sound, volume));
        let played = match timeout(PLAYS, play).await {
            Ok(Ok(played)) => played,
            _ => Err(failed()),
        };
        if played.is_err() {
            // It is asked again only after a while.
            let failure = played.clone().err().unwrap_or_else(failed);
            lock(&state.places).checked = Some((Instant::now(), Err(failure)));
        }
        return played;
    };
    let (tell, told) = oneshot::channel();
    let id = {
        let mut places = lock(&state.places);
        places.numbers += 1;
        let id = places.numbers;
        places.playing.insert(id, tell);
        id
    };
    // The page knows its own volume.
    house.tell_all(&Activity::Sound {
        place: page.clone(),
        id,
        sound,
        quiet: volume < super::LOUD,
    });
    let played = timeout(PLAYED, told).await;
    let mut places = lock(&state.places);
    places.playing.remove(&id);
    if matches!(played, Ok(Ok(true))) {
        return Ok(());
    }
    if let Some(screen) = places.screens.get_mut(page) {
        screen.ready = false;
    }
    Err(failed())
}

/// In the group, as JSON: it has to outlive a version that knows more.
pub(super) const SETTINGS: &str = "sounds";

pub(super) fn stored(engine: &murmur_engine::Engine) -> Option<shared::Stamped<String>> {
    shared::load::<String>(engine, SETTINGS).ok().flatten()
}
