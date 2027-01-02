//! murmur's own notification boxes: which are there, and for how long.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::notify::Subject;

/// At once on the screen.
pub(super) const MOST: usize = 4;
/// Waiting behind them.
const MAX_WAITING: usize = 30;
/// As long as the notifications of the system.
const QUESTION: Duration = Duration::from_secs(15);
const NEWS: Duration = Duration::from_secs(6);
/// A box under the pointer is being read.
const READING: Duration = Duration::from_secs(3);

/// What a box says. Its texts were cleaned before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BoxCard {
    pub title: String,
    pub body: String,
    pub subject: Option<Subject>,
    /// The words of yes and no, if it can be answered here.
    pub buttons: Option<(String, String)>,
    /// Somebody waits for the Human.
    pub asks: bool,
    /// Whether a press opens murmur.
    pub opens: bool,
}

pub(super) struct Shown {
    pub id: u64,
    pub card: BoxCard,
    until: Instant,
}

#[derive(Default)]
pub(super) struct Boxes {
    shown: Vec<Shown>,
    waiting: VecDeque<BoxCard>,
    last: u64,
}

impl Boxes {
    /// Returns whether there is room for it.
    pub fn add(&mut self, card: BoxCard, now: Instant) -> bool {
        if self.waiting.len() >= MAX_WAITING {
            return false;
        }
        self.waiting.push_back(card);
        self.fill(now);
        true
    }

    /// Those that are there stay where they are, and the new one comes at the end.
    fn fill(&mut self, now: Instant) {
        while self.shown.len() < MOST
            && let Some(card) = self.waiting.pop_front()
        {
            self.last += 1;
            let time = if card.asks { QUESTION } else { NEWS };
            self.shown.push(Shown {
                id: self.last,
                card,
                until: now + time,
            });
        }
    }

    /// It was answered, here or elsewhere.
    pub fn close_subject(&mut self, subject: Subject) {
        self.waiting.retain(|card| card.subject != Some(subject));
        self.shown.retain(|one| one.card.subject != Some(subject));
    }

    pub fn close(&mut self, id: u64) {
        self.shown.retain(|one| one.id != id);
    }

    /// The one that was added last, which could not be shown.
    pub fn take_back(&mut self) {
        if self.waiting.pop_back().is_none() {
            self.shown.pop();
        }
    }

    pub fn clear(&mut self) {
        self.shown.clear();
        self.waiting.clear();
    }

    /// Those on the screen, and how many wait behind them.
    pub fn now(&mut self, is_read: bool, now: Instant) -> (&[Shown], usize) {
        if is_read {
            for one in &mut self.shown {
                one.until = one.until.max(now + READING);
            }
        }
        self.shown.retain(|one| one.until > now);
        self.fill(now);
        (&self.shown, self.waiting.len())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn card(title: &str, asks: bool) -> BoxCard {
        BoxCard {
            title: title.into(),
            body: "Shall I go on?".into(),
            subject: asks.then_some(Subject::Paste),
            buttons: asks.then(|| ("Continue".into(), "Give up".into())),
            asks,
            opens: true,
        }
    }

    fn titles(boxes: &mut Boxes, now: Instant) -> Vec<String> {
        let (shown, _) = boxes.now(false, now);
        shown.iter().map(|one| one.card.title.clone()).collect()
    }

    #[test]
    fn four_are_there_and_the_others_wait_for_their_turn() {
        let (mut boxes, now) = (Boxes::default(), Instant::now());
        for n in 0..6 {
            assert!(boxes.add(card(&n.to_string(), false), now));
        }
        assert_eq!(titles(&mut boxes, now), ["0", "1", "2", "3"]);
        assert_eq!(boxes.now(false, now).1, 2);
        // They have their whole time once they are on the screen.
        let later = now + NEWS;
        assert_eq!(titles(&mut boxes, later), ["4", "5"]);
        assert!(titles(&mut boxes, later + NEWS).is_empty());
    }

    #[test]
    fn a_question_stays_longer_and_one_that_is_read_stays() {
        let (mut boxes, now) = (Boxes::default(), Instant::now());
        boxes.add(card("question", true), now);
        boxes.add(card("news", false), now);
        assert_eq!(titles(&mut boxes, now + NEWS), ["question"]);
        let later = now + QUESTION - Duration::from_millis(1);
        boxes.now(true, later);
        assert_eq!(titles(&mut boxes, later + READING / 2), ["question"]);
        assert!(titles(&mut boxes, later + READING).is_empty());
    }

    #[test]
    fn an_answered_question_goes_also_if_it_still_waits() {
        let (mut boxes, now) = (Boxes::default(), Instant::now());
        for _ in 0..MOST {
            boxes.add(card("news", false), now);
        }
        boxes.add(card("question", true), now);
        boxes.close_subject(Subject::Paste);
        assert_eq!(boxes.now(false, now).1, 0);
    }

    #[test]
    fn more_than_it_can_hold_goes_another_way() {
        let (mut boxes, now) = (Boxes::default(), Instant::now());
        for _ in 0..MOST + MAX_WAITING {
            assert!(boxes.add(card("news", false), now));
        }
        assert!(!boxes.add(card("news", false), now));
    }
}
