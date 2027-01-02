//! Says without reading which entries can hold some words, and which can tell of a
//! decision. So a search reads only these, and not the whole log for each letter that
//! somebody types.
//!
//! It is only in memory, since the log on the disk is encrypted, and it holds no text:
//! each entry has a few bits for the letters that follow each other in it. Other letters
//! can have the same bits, so whoever asks still compares the words. Derived from the log,
//! for entries that still have a body.

use std::collections::BTreeMap;

use murmur_core::Timestamp;
use murmur_proto::{EntryId, Event, Sender};
use murmur_store::Place;

use crate::{Engine, EngineError, find::Words};

/// The place of every entry that is looked for is looked up if there are no more than
/// this. More are so close together that going through the history finds some soon.
pub(crate) const LOOKED_UP: usize = 4_096;
/// Bits for one entry. A text with more letters than the most is often read in vain.
const FEWEST_BITS: usize = 64;
const MOST_BITS: usize = 32 * 1024;

/// What an entry says, and its time as it is signed.
#[derive(Debug)]
struct Seen {
    signed: Timestamp,
    bits: Box<[u64]>,
}

#[derive(Debug, Default)]
pub(crate) struct Index {
    texts: BTreeMap<EntryId, Seen>,
    /// What can be in the history of decisions.
    past: BTreeMap<EntryId, Timestamp>,
}

/// Which bit two or three letters after each other have, before the length is known.
fn mark(first: char, second: char, third: Option<char>) -> u64 {
    let letters = u64::from(u32::from(first))
        | u64::from(u32::from(second)) << 21
        | u64::from(third.map_or(0, u32::from)) << 42;
    let mixed = letters.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (mixed ^ (mixed >> 29)).wrapping_mul(0xBF58_476D_1CE4_E5B9) >> 32
}

/// All marks of a text in small letters. A text has those of every part of it.
fn marks(text: &str) -> impl Iterator<Item = u64> {
    let (mut before, mut last) = (None, None);
    text.chars().flat_map(move |next| {
        let two = last.map(|last| mark(last, next, None));
        let three = before
            .zip(last)
            .map(|(before, last)| mark(before, last, Some(next)));
        (before, last) = (last, Some(next));
        [two, three].into_iter().flatten()
    })
}

/// Where a mark is among so many words of 64 bits, which are a power of two.
fn place(mark: u64, words: usize) -> (usize, u64) {
    let bit = mark as usize & (words * 64 - 1);
    (bit / 64, 1 << (bit % 64))
}

fn bits_of(texts: &[&str]) -> Box<[u64]> {
    let texts: Vec<_> = texts.iter().map(|text| text.to_lowercase()).collect();
    let mut found: Vec<_> = texts.iter().flat_map(|text| marks(text)).collect();
    found.sort_unstable();
    found.dedup();
    // At least half of the bits stay free, or each word would seem to be there.
    let bits = (2 * found.len())
        .clamp(FEWEST_BITS, MOST_BITS)
        .next_power_of_two();
    let mut all = vec![0; bits / 64].into_boxed_slice();
    for mark in found {
        let (word, bit) = place(mark, all.len());
        all[word] |= bit;
    }
    all
}

/// Whether an entry never says anything in the history of decisions. In doubt it may.
fn is_quiet(event: &Event) -> bool {
    match event {
        Event::Message(message) => message.from != Sender::User || message.reply_to.is_none(),
        Event::ToSubagent { .. }
        | Event::Answer(_)
        | Event::Question(_)
        | Event::ClipText(_)
        | Event::ClipFiles(_)
        | Event::Progress { .. }
        | Event::Reason { .. }
        | Event::TakenBack { .. }
        | Event::Dialog(_)
        | Event::DialogClosed { .. }
        | Event::Personal { .. } => true,
        _ => false,
    }
}

impl Index {
    pub(crate) fn learn(&mut self, id: EntryId, signed: Timestamp, event: &Event) {
        if let Some(texts) = Words::texts_of(event) {
            let bits = bits_of(&texts);
            self.texts.insert(id, Seen { signed, bits });
        }
        if !is_quiet(event) {
            self.past.insert(id, signed);
        }
    }

    pub(crate) fn forget(&mut self, id: EntryId) {
        self.texts.remove(&id);
        self.past.remove(&id);
    }
}

/// Entries that have to be read, or how to tell which.
pub(crate) enum Likely<F> {
    /// Newest first.
    These(Vec<Place>),
    /// Too many to look each up.
    Many(F),
}

impl Engine {
    /// The entries that can hold all of these words.
    pub(crate) fn likely(
        &self,
        words: &Words,
        before: Option<Timestamp>,
    ) -> Result<Likely<impl Fn(EntryId) -> bool + use<'_>>, EngineError> {
        let wanted: Vec<_> = words.iter().flat_map(marks).collect();
        let has_all = move |seen: &Seen| {
            wanted.iter().all(|mark| {
                let (word, bit) = place(*mark, seen.bits.len());
                seen.bits[word] & bit != 0
            })
        };
        let texts = &self.index.texts;
        let found = texts.iter().filter(|(_, seen)| has_all(seen));
        let found = found.map(|(id, seen)| (*id, seen.signed));
        Ok(match self.look_up(found, before)? {
            Some(places) => Likely::These(places),
            None => Likely::Many(move |id| texts.get(&id).is_some_and(&has_all)),
        })
    }

    /// The entries that can tell of a decision.
    pub(crate) fn likely_past(
        &self,
        before: Option<Timestamp>,
    ) -> Result<Likely<impl Fn(EntryId) -> bool + use<'_>>, EngineError> {
        let past = &self.index.past;
        let found = past.iter().map(|(id, signed)| (*id, *signed));
        Ok(match self.look_up(found, before)? {
            Some(places) => Likely::These(places),
            None => Likely::Many(|id| past.contains_key(&id)),
        })
    }

    /// `None` for more than `LOOKED_UP`.
    fn look_up(
        &self,
        found: impl Iterator<Item = (EntryId, Timestamp)>,
        before: Option<Timestamp>,
    ) -> Result<Option<Vec<Place>>, EngineError> {
        let found: Vec<_> = found.take(LOOKED_UP + 1).collect();
        if found.len() > LOOKED_UP {
            return Ok(None);
        }
        let found = found.into_iter();
        let named = found.map(|(id, signed)| (id.author, id.sequence, Some(signed)));
        let mut places = self.store.places(named)?;
        places.retain(|(at, ..)| before.is_none_or(|before| *at < before));
        Ok(Some(places))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn has(text: &str, word: &str) -> bool {
        let bits = bits_of(&[text]);
        let word = word.to_lowercase();
        let mut all = marks(&word).map(|mark| place(mark, bits.len()));
        all.all(|(word, bit)| bits[word] & bit != 0)
    }

    #[test]
    fn every_part_of_a_text_is_found_in_any_case_and_language() {
        let text = "Customers PAY by card. Größe ΣΑΣ 日本語 naïve 🙂🙂 x";
        let small = text.to_lowercase();
        let letters: Vec<_> = small.chars().collect();
        for from in 0..letters.len() {
            for to in from..=letters.len() {
                let word: String = letters[from..to].iter().collect();
                assert!(has(text, &word), "{word}");
            }
        }
    }

    #[test]
    fn most_other_words_are_left_out() {
        let text = "We move the shop to the new address and the customers pay by card. ".repeat(4);
        let others = [
            "zebra", "quixotic", "jigsaw", "hydrogen", "vortex", "mnemonic",
        ];
        let found = others.iter().filter(|word| has(&text, word)).count();
        assert!(found <= 1, "{found} of them would be read in vain");
    }

    #[test]
    fn a_long_text_has_no_more_bits_than_allowed() {
        assert_eq!(bits_of(&[""]).len() * 64, FEWEST_BITS);
        // Signs that never follow each other twice.
        let long: String = ('\u{4e00}'..'\u{9e00}').collect();
        assert_eq!(bits_of(&[&long]).len() * 64, MOST_BITS);
    }
}
