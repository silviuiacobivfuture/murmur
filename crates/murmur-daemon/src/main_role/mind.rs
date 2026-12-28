//! What this machine keeps in mind between two looks: since when it sees each
//! other machine, and what it did itself.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

use murmur_core::MachineId;
use murmur_engine::MainChoice;
use murmur_proto::{EntryId, Holder};
use murmur_web::Signpost;

use super::{
    STANDS_IN, WAS_HERE,
    around::{Around, Reach, Track},
    claim::{Claim, DEBT},
    is_page_on, keep,
    picture::{Picture, home_of},
    rule::{Part, Seen, Under},
    setting,
};
use crate::{
    DaemonError, Timing,
    house::{House, Room},
    hub::{Hub, now},
    profile::{PAGE, PAGE_OFF},
    web::{self, Show},
};

#[derive(Default)]
pub(super) struct Mind {
    /// The session all this is about.
    room: Weak<Room>,
    /// Since when this machine runs without a longer break.
    up: Option<Instant>,
    /// The last look, by the steady clock and the other one.
    last: Option<(Instant, u64)>,
    /// Since when it is on the network, or was lost from it.
    net: Option<Instant>,
    net_lost: Option<Instant>,
    /// Since when it hears another machine.
    heard: Option<Instant>,
    /// When it first heard one since `up`. Only then it can know whether somebody
    /// replaced it.
    met: Option<Instant>,
    tracks: BTreeMap<MachineId, Track>,
    /// Homes of all sessions that are away, and since when.
    homes_away: BTreeMap<([u8; 16], MachineId), Instant>,
    pub(super) choice: Option<(EntryId, MainChoice)>,
    /// Whether the Human accepted the present one.
    is_given: bool,
    /// Former choices since the last one that was accepted, with whom they named.
    pub(super) past: BTreeMap<EntryId, MachineId>,
    /// See `View::same`.
    pub(super) same: BTreeSet<EntryId>,
    /// See `View::serves`.
    pub(super) serves: Option<Under>,
    /// It asked for the role since it came back.
    pub(super) asked: bool,
    pub(super) is_able: bool,
    pub(super) url: Option<String>,
    /// The Human was told that the page cannot start.
    is_told: bool,
    /// The page was on here before there were main machines.
    pub(super) wanted: bool,
    was_here: bool,
    is_noted: bool,
    stands_in: Under,
    pub(super) claim: Claim,
}

impl Mind {
    /// Begins again if another session keeps the page now.
    pub(super) fn enter(
        &mut self,
        house: &House,
        room: &Arc<Room>,
        now: Instant,
    ) -> Result<(), DaemonError> {
        if self.room.as_ptr() == Arc::as_ptr(room) {
            return Ok(());
        }
        let hub = &room.hub;
        let stands_in: Under = setting(hub, STANDS_IN)?.flatten();
        let was_here = setting(hub, WAS_HERE)?.unwrap_or(false);
        let first = &house.first().hub;
        let wanted = is_page_on(first);
        // An older version turned it off. Leaving the session deletes that.
        if first.profile.load(PAGE)? == Some(false)
            && first.profile.load::<bool>(PAGE_OFF)?.is_none()
        {
            first.profile.save(PAGE_OFF, &true)?;
        }
        let claim = Claim {
            debt: setting(hub, DEBT)?.unwrap_or_default(),
            ..Claim::default()
        };
        *self = Self {
            up: Some(now),
            net: Some(now),
            wanted,
            was_here: was_here || wanted,
            is_noted: was_here,
            stands_in,
            claim,
            serves: stands_in.map(Some),
            room: Arc::downgrade(room),
            ..Self::default()
        };
        Ok(())
    }

    /// Notices that this machine was asleep. Others may have taken over then, and
    /// what it knew of them is old.
    pub(super) fn wake(&mut self, timing: &Timing, instant: Instant) {
        let wall = now();
        let before = self.last.replace((instant, wall));
        let Some((then, wall_then)) = before else {
            return;
        };
        // The steady clock may stand still during sleep. The other one may be set
        // at any time, and then this does no harm either.
        let slept = Duration::from_millis(wall.saturating_sub(wall_then));
        if slept.max(instant.duration_since(then)) >= timing.missing {
            self.tracks.clear();
            self.homes_away.clear();
            self.heard = None;
            self.net = Some(instant);
            self.net_lost = None;
            self.come_back(instant);
        }
    }

    fn come_back(&mut self, now: Instant) {
        self.up = Some(now);
        self.met = None;
        self.asked = false;
        self.claim.pause();
        // One that stands in goes on, until the main machine says that it serves.
        // A main machine has to find out first whether somebody replaced it.
        if self.stands_in.is_none() {
            self.serves = None;
        }
    }

    pub(super) fn met(&self) -> Option<Instant> {
        self.met
    }

    pub(super) fn up(&self, now: Instant) -> Duration {
        self.up.map_or(Duration::ZERO, |up| now.duration_since(up))
    }

    /// Finds out whether this machine is on the network. It is if it has any
    /// connection. Without one, Tailscale has to say so.
    pub(super) async fn connect(&mut self, house: &House, around: &Around, now: Instant) {
        let rooms = house.rooms();
        let mut links = rooms
            .iter()
            .map(|room| crate::hub::lock(&room.hub.links).len());
        let is_alone = around.others.is_empty();
        let is_on = match house.network.client() {
            Some(client) if links.all(|count| count == 0) && !is_alone => {
                client.status().await.is_ok_and(|status| status.this.online)
            }
            _ => true,
        };
        if !is_on {
            self.net = None;
            self.net_lost.get_or_insert(now);
            return;
        }
        self.net.get_or_insert(now);
        let lost = self.net_lost.take().map(|since| now.duration_since(since));
        if lost.is_some_and(|lost| lost >= house.timing.own_net) {
            self.come_back(now);
        }
    }

    pub(super) fn own_net(&self, now: Instant) -> Option<Duration> {
        self.net.map(|since| now.duration_since(since))
    }

    pub(super) fn hear(&mut self, around: &Around, timing: &Timing, now: Instant) {
        self.tracks.retain(|id, _| around.others.contains_key(id));
        for (id, reach) in &around.others {
            let track = self.tracks.entry(*id).or_insert_with(|| Track::new(now));
            let is_main = around.chosen() == Some(*id);
            track.note(reach, is_main, timing.missing, now);
        }
        let mut others = around.others.values();
        match others.any(|reach| matches!(reach, Reach::Direct(_))) {
            true => {
                self.heard.get_or_insert(now);
                self.met.get_or_insert(now);
            }
            false => self.heard = None,
        }
    }

    pub(super) fn seen(&self, now: Instant) -> BTreeMap<MachineId, Seen> {
        let tracks = self.tracks.iter();
        tracks.map(|(id, track)| (*id, track.seen(now))).collect()
    }

    /// Whether all others said what they do, or some did and had time to mention
    /// the rest. Nobody mentions what one does that is connected and still
    /// silent, so that one is waited for.
    pub(super) fn is_settled(&self, around: &Around, timing: &Timing, now: Instant) -> bool {
        let others = || around.others.values();
        if others().any(|reach| matches!(reach, Reach::Silent)) {
            return false;
        }
        others().all(|reach| matches!(reach, Reach::Direct(_)))
            || self
                .heard
                .is_some_and(|since| now.duration_since(since) >= timing.look)
    }

    /// Notes a new choice. One that names the same main machine again changes
    /// nothing for those who stand in: the order is new, or somebody insists on
    /// what was so before. Only what the Human accepted ends that. The request can
    /// arrive after the choice.
    pub(super) fn learn(&mut self, around: &Around) {
        let is_given = around.is_given && !self.is_given;
        self.is_given = around.is_given;
        if self.choice != around.choice {
            let before = std::mem::replace(&mut self.choice, around.choice.clone());
            self.past
                .extend(before.map(|(id, choice)| (id, choice.main)));
        } else if !is_given {
            return;
        }
        if is_given {
            self.past.clear();
            self.asked = false;
        }
        self.compare();
    }

    /// Finds the former choices that name the same main machine.
    pub(super) fn compare(&mut self) {
        let main = self.choice.as_ref().map(|(_, choice)| choice.main);
        let past = self.past.iter().filter(|(_, named)| Some(**named) == main);
        self.same = past.map(|(id, _)| *id).collect();
    }

    /// Makes this machine do its part. An error if the page could not start.
    pub(super) async fn show(
        &mut self,
        hub: &Hub,
        part: Part,
        signpost: Option<Signpost>,
    ) -> Result<(), DaemonError> {
        let what = match (part, signpost) {
            (Part::Serve { .. }, _) => Show::Page,
            (Part::Idle, Some(to)) if self.was_here => Show::Signpost(to),
            _ => Show::Nothing,
        };
        let is_shown = !matches!(what, Show::Nothing);
        let shown = web::show(hub, what).await;
        if is_shown || !self.is_able {
            let tried = match &shown {
                Ok(()) => web::try_out(hub).await,
                Err(error) => Err(error.clone()),
            };
            self.is_able = tried.is_ok();
            self.url = tried.ok().flatten().or(self.url.take());
        }
        let Part::Serve { under, is_sure } = part else {
            self.serves = None;
            self.is_told = false;
            // A signpost is not worth a word.
            return Ok(());
        };
        self.serves = (shown.is_ok() && is_sure).then_some(under);
        if let Err(error) = &shown {
            if !std::mem::replace(&mut self.is_told, true) {
                hub.problem(error);
            }
        } else {
            self.is_told = false;
        }
        shown
    }

    /// Keeps what a restart must not change.
    pub(super) fn remember(
        &mut self,
        house: &House,
        hub: &Hub,
        part: Part,
        is_main: bool,
    ) -> Result<(), DaemonError> {
        let is_page = matches!(part, Part::Serve { .. });
        self.was_here |= is_page;
        if self.was_here && !self.is_noted {
            keep(hub, WAS_HERE, &true)?;
            self.is_noted = true;
        }
        let stands_in = self.serves.flatten().filter(|_| !is_main);
        if stands_in != self.stands_in {
            keep(hub, STANDS_IN, &stands_in)?;
            self.stands_in = stands_in;
        }
        if self.choice.is_some() {
            self.wanted = false;
            // An older version would turn a second page on otherwise.
            let first = &house.first().hub;
            let is_on = is_page && std::ptr::eq(Arc::as_ptr(first), hub);
            if is_page_on(first) != is_on {
                tokio::task::block_in_place(|| first.profile.save(PAGE, &is_on))?;
            }
        }
        Ok(())
    }

    /// The home of each session that belongs to the Human, by its ID.
    pub(super) fn homes(
        &mut self,
        house: &House,
        picture: &Picture,
        now: Instant,
    ) -> BTreeMap<[u8; 16], Holder> {
        let mut homes = BTreeMap::new();
        let mut away = BTreeMap::new();
        for room in house.rooms() {
            let Some((session, home, is_here)) = home_of(&room.hub) else {
                continue;
            };
            let key = (session, home.id);
            let since = self.homes_away.get(&key).copied().unwrap_or(now);
            if !is_here {
                away.insert(key, since);
            }
            let is_replaced = !is_here && now.duration_since(since) >= house.timing.missing;
            homes.insert(session, home.holder(is_here, is_replaced, picture));
        }
        self.homes_away = away;
        homes
    }
}

#[cfg(test)]
#[path = "mind_tests.rs"]
mod tests;
