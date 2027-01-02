//! Everything that murmur shows by itself, without a window: it takes what happens, and
//! says which cards are where. Each system only puts the pictures on its screen.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use murmur_proto::{Direction, Moving, ScreenPlace, ScreenSettings, Transfer, TransferSet};
use serde::{Deserialize, Serialize};

use super::{
    boxes::{BoxCard, Boxes},
    cards,
    font::Font,
    press::Press,
    progress::Progress,
    sheet::{Picture, Sheet, picture},
};
use crate::notify::Subject;

/// A card that just appeared or moved takes no press, so that nobody allows something by
/// accident.
pub(crate) const GUARD: Duration = Duration::from_millis(500);
/// How long a sample stays.
const SAMPLE: Duration = Duration::from_secs(8);
/// The number of the card with the files. Boxes count from 1.
const FILES: u64 = 0;
const SAMPLE_ROOM: &str = "sample";

/// What the screen is told.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub(crate) enum Command {
    Set {
        settings: ScreenSettings,
    },
    Box {
        card: BoxCard,
    },
    Close {
        subject: Subject,
    },
    Moved {
        room: String,
        transfer: Box<Transfer>,
        quiet: bool,
    },
    /// Shows a box and a card with files, which mean nothing.
    Sample,
    /// The daemon ended.
    Clear,
}

/// Cards at one place, as a picture.
pub(crate) struct Stack {
    pub place: ScreenPlace,
    pub picture: Picture,
}

pub(crate) struct Screen {
    font: Font,
    settings: ScreenSettings,
    boxes: Boxes,
    progress: Progress,
    sample: Option<Instant>,
    /// The place whose cards are under the pointer.
    under: Option<ScreenPlace>,
    /// Where each card is, and since when.
    settled: HashMap<(ScreenPlace, u64), ([i32; 4], Instant)>,
    hits: Vec<(ScreenPlace, u64, super::sheet::Hit)>,
}

impl Screen {
    /// `None` if `font` is no font.
    pub fn new(font: &'static [u8], settings: ScreenSettings) -> Option<Self> {
        Some(Self {
            font: Font::new(font)?,
            settings,
            boxes: Boxes::default(),
            progress: Progress::default(),
            sample: None,
            under: None,
            settled: HashMap::new(),
            hits: Vec::new(),
        })
    }

    /// Returns whether it could take it, and a press that follows from it at once.
    pub fn take(&mut self, command: Command, now: Instant) -> (bool, Option<Press>) {
        match command {
            Command::Set { settings } => {
                self.settings = settings;
                if !settings.progress && self.sample.is_none() {
                    self.progress.clear();
                }
            }
            Command::Box { card } => {
                // A text with holes in it may say something else.
                let words = [&card.title, &card.body];
                let is_drawn = words.iter().all(|text| self.font.has_all(text));
                return (is_drawn && self.boxes.add(card, now), None);
            }
            Command::Close { subject } => self.boxes.close_subject(subject),
            Command::Moved {
                room,
                transfer,
                quiet,
            } => {
                if !self.settings.progress {
                    return (true, None);
                }
                self.end_sample();
                let stop = self.progress.apply(&room, &transfer, quiet, now);
                return (true, stop.map(Press::Stop));
            }
            Command::Sample => self.show_sample(now),
            Command::Clear => {
                self.boxes.clear();
                self.progress.clear();
                self.sample = None;
            }
        }
        (true, None)
    }

    /// The box that came last is told in another way.
    pub fn take_back(&mut self) {
        self.boxes.take_back();
    }

    fn show_sample(&mut self, now: Instant) {
        self.boxes.add(
            BoxCard {
                title: "This is a sample of murmur".into(),
                body: "Notifications appear here. This one means nothing and asks nothing.".into(),
                subject: None,
                buttons: None,
                asks: false,
                opens: false,
            },
            now,
        );
        // Files that really move show the place as well.
        if self.progress.is_busy() {
            return;
        }
        self.sample = Some(now + SAMPLE);
        let sizes = [300_000_000, 900_000_000, 2_200_000_000];
        for (at, done) in [(0, 300_000_000), (1, 420_000_000)] {
            let transfer = Transfer {
                id: at as u64,
                direction: Direction::Receiving,
                what: Moving::File,
                machine: match "laptop".parse() {
                    Ok(name) => name,
                    Err(_) => return,
                },
                name: ["sample one.pdf", "sample two.zip"][at].into(),
                done,
                total: sizes[at],
                failed: false,
                picture: None,
                cancelled: false,
                why: None,
                set: TransferSet::of(1, &sizes, at),
            };
            let begun = now.checked_sub(super::progress::PATIENCE).unwrap_or(now);
            self.progress.apply(SAMPLE_ROOM, &transfer, false, begun);
        }
    }

    fn end_sample(&mut self) {
        if self.sample.take().is_some() {
            self.progress.clear();
        }
    }

    /// The cards that are there now. Empty: no window is needed.
    pub fn stacks(&mut self, scale: f32, now: Instant) -> Vec<Stack> {
        if self.sample.is_some_and(|until| until <= now) {
            self.end_sample();
        }
        let (boxes_at, files_at) = (self.settings.boxes, self.settings.files);
        let is_over = |place| self.under == Some(place);
        let mut all: Vec<(ScreenPlace, Vec<(u64, Sheet<'_>)>)> = Vec::new();
        let is_wanted = self.settings.progress || self.sample.is_some();
        if self.progress.is_shown(now) && is_wanted {
            let whole = self.progress.whole(now);
            let is_large = is_over(files_at);
            let card = cards::files(&self.font, &self.progress, &whole, is_large);
            all.push((files_at, vec![(FILES, card)]));
        }
        let (shown, more) = self.boxes.now(is_over(boxes_at), now);
        let last = shown.len().saturating_sub(1);
        let boxes = shown.iter().enumerate().map(|(index, one)| {
            let more = if index == last { more } else { 0 };
            (one.id, cards::notification(&self.font, one, more))
        });
        let boxes: Vec<_> = boxes.collect();
        match all.iter_mut().find(|(place, _)| *place == boxes_at) {
            _ if boxes.is_empty() => {}
            Some((_, cards)) => cards.extend(boxes),
            None => all.push((boxes_at, boxes)),
        }
        let mut stacks = Vec::new();
        for (place, mut sheets) in all {
            // The first one is nearest to the edge, so a new one moves no other.
            if place.spot.cell().1 == 2 {
                sheets.reverse();
            }
            if let Some(picture) = picture(&sheets, scale) {
                stacks.push(Stack { place, picture });
            }
        }
        self.settle(&stacks, now);
        stacks
    }

    fn settle(&mut self, stacks: &[Stack], now: Instant) {
        let mut settled = HashMap::new();
        self.hits.clear();
        for Stack { place, picture } in stacks {
            let height = picture.size.1;
            for (card, (x, y, width, high)) in &picture.cards {
                // From the edge that it holds on to.
                let from = match place.spot.cell().1 {
                    0 => *y,
                    1 => *y - height / 2.0,
                    _ => height - y,
                };
                let at = [*x, from, *width, *high].map(|one| one.round() as i32);
                let key = (*place, *card);
                let since = match self.settled.get(&key) {
                    Some((before, since)) if *before == at => *since,
                    _ => now,
                };
                settled.insert(key, (at, since));
            }
            for (card, hit) in &picture.hits {
                self.hits.push((*place, *card, hit.clone()));
            }
        }
        self.settled = settled;
        if let Some(under) = self.under
            && !stacks.iter().any(|stack| stack.place == under)
        {
            self.under = None;
        }
    }

    /// The pointer is on the cards of a place, or on none.
    pub fn pointer(&mut self, place: Option<ScreenPlace>) {
        self.under = place;
    }

    /// A press in points from the corner of the picture. Returns what the program has to
    /// do; what only concerns the cards is done here.
    pub fn press(&mut self, place: ScreenPlace, at: (f32, f32), now: Instant) -> Vec<Press> {
        let hit = self
            .hits
            .iter()
            .find(|(of, _, hit)| *of == place && hit.has(at));
        let Some((_, card, hit)) = hit else {
            return Vec::new();
        };
        let since = self.settled.get(&(place, *card)).map(|(_, since)| *since);
        if since.is_none_or(|since| now.duration_since(since) < GUARD) {
            return Vec::new();
        }
        let (card, press) = (*card, hit.press.clone());
        match press {
            Press::Close { id } => self.boxes.close(id),
            Press::Open | Press::Decide { .. } => {
                self.boxes.close(card);
                return vec![press];
            }
            Press::Seen => {
                self.sample = None;
                self.progress.seen();
            }
            _ if self.sample.is_some() => self.end_sample(),
            Press::StopAll => {
                let stopped = self.progress.stop_all(now);
                return stopped.into_iter().map(Press::Stop).collect();
            }
            Press::Again(ref file) => {
                self.progress.forget(file);
                return vec![press];
            }
            Press::Stop(_) => return vec![press],
        }
        Vec::new()
    }

    /// Whether anything is there, or may appear without news.
    pub fn is_busy(&mut self, now: Instant) -> bool {
        let (shown, _) = self.boxes.now(false, now);
        !shown.is_empty() || self.progress.is_shown(now) || self.progress.is_busy()
    }
}

#[cfg(test)]
mod tests;
