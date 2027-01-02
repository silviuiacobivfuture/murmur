//! Search over all that people read: what was said and shared, whoever it was with.

use murmur_core::Timestamp;
use murmur_proto::{EntryId, Event, Item, MAX_FIND, MIN_FIND};
use murmur_store::Shown;

use crate::{Engine, EngineError, index::Likely};

/// Entries that one question reads at most. Only one for what nearly every entry has
/// reads so many.
const LOOKED_AT: usize = 4_000;

/// What to look for: every word, in any order.
pub struct Words(Vec<String>);

impl Words {
    /// `None` for less than `MIN_FIND` letters.
    pub fn new(text: &str) -> Option<Self> {
        let text: String = text.trim().chars().take(MAX_FIND).collect();
        let is_enough = text.chars().count() >= MIN_FIND;
        let words = text.split_whitespace().map(str::to_lowercase);
        is_enough.then(|| Self(words.collect()))
    }

    pub fn are_in(&self, texts: &[&str]) -> bool {
        let texts: Vec<_> = texts.iter().map(|text| text.to_lowercase()).collect();
        let has = |word: &String| texts.iter().any(|text| text.contains(word.as_str()));
        self.0.iter().all(has)
    }

    fn are_in_event(&self, event: &Event) -> bool {
        Self::texts_of(event).is_some_and(|texts| self.are_in(&texts))
    }

    /// What there is to search in an entry: its text and the names of its files.
    pub(crate) fn texts_of(event: &Event) -> Option<Vec<&str>> {
        let (text, files) = match event {
            Event::Message(message) | Event::ToSubagent { message, .. } => {
                (message.text.as_str(), &message.attachments[..])
            }
            Event::Answer(answer) => (answer.text.as_str(), &[][..]),
            Event::Question(question) => (question.text.as_str(), &[][..]),
            Event::ClipText(text) => (text.as_str(), &[][..]),
            Event::ClipFiles(files) => ("", &files[..]),
            _ => return None,
        };
        let names = files.iter().map(|file| file.name.as_str());
        Some([text].into_iter().chain(names).collect())
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }
}

impl Engine {
    /// Newest first, with where to go on if not all was looked at.
    pub fn find(
        &self,
        words: &Words,
        reads: u16,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<(Vec<Item>, Option<Timestamp>), EngineError> {
        let found = |shown: &Shown| {
            let item = self.item(shown)?;
            let is_it = item.event.is_known_to(reads) && words.are_in_event(&item.event);
            is_it.then_some(item)
        };
        self.look_through(self.likely(words, before)?, before, limit, found)
    }

    /// What `found` makes of the entries that are likely, until there is enough.
    pub(crate) fn look_through<T>(
        &self,
        likely: Likely<impl Fn(EntryId) -> bool>,
        before: Option<Timestamp>,
        limit: usize,
        found: impl Fn(&Shown) -> Option<T>,
    ) -> Result<(Vec<T>, Option<Timestamp>), EngineError> {
        const PAGE: usize = 100;
        let (mut all, mut next) = (Vec::new(), before);
        // Returns whether that is enough.
        let mut take = |page: &[Shown]| {
            for shown in page {
                next = Some(shown.at);
                all.extend(found(shown));
                if all.len() >= limit {
                    return true;
                }
            }
            false
        };
        let is_all = match likely {
            Likely::These(places) => {
                let mut is_enough = false;
                for page in places.chunks(PAGE) {
                    is_enough = take(&self.store.shown_at(page)?);
                    if is_enough {
                        break;
                    }
                }
                !is_enough
            }
            Likely::Many(is_likely) => {
                let is_likely = |author, sequence| is_likely(EntryId { author, sequence });
                let (mut is_all, mut last) = (false, before);
                for _ in 0..LOOKED_AT / PAGE {
                    let page = self.store.timeline_of(last, PAGE, is_likely)?;
                    last = page.last().map(|shown| shown.at);
                    if take(&page) {
                        break;
                    }
                    if page.len() < PAGE {
                        is_all = true;
                        break;
                    }
                }
                is_all
            }
        };
        Ok((all, next.filter(|_| !is_all)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_words_count_in_any_order_and_case() {
        let words = Words::new("  Card pay ").unwrap();
        assert!(words.are_in(&["Customers PAY by", "card"]));
        assert!(!words.are_in(&["Customers pay"]));
        assert!(Words::new(" a ").is_none());
    }
}
