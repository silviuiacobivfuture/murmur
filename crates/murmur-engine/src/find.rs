//! Search over all that people read: what was said and shared, whoever it was with.

use murmur_core::Timestamp;
use murmur_proto::{Event, Item, MAX_FIND, MIN_FIND};

use crate::{Engine, EngineError};

/// Entries that one question goes through. A long log takes several of them.
pub(crate) const LOOKED_AT: usize = 4_000;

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
        let (text, files) = match event {
            Event::Message(message) | Event::ToSubagent { message, .. } => {
                (message.text.as_str(), &message.attachments[..])
            }
            Event::Answer(answer) => (answer.text.as_str(), &[][..]),
            Event::Question(question) => (question.text.as_str(), &[][..]),
            Event::ClipText(text) => (text.as_str(), &[][..]),
            Event::ClipFiles(files) => ("", &files[..]),
            _ => return false,
        };
        let names = files.iter().map(|file| file.name.as_str());
        let texts: Vec<_> = [text].into_iter().chain(names).collect();
        self.are_in(&texts)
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
        const PAGE: usize = 200;
        let mut found = Vec::new();
        let mut next = before;
        for _ in 0..LOOKED_AT / PAGE {
            let page = self.store.timeline_of(next, PAGE, |_, _| true)?;
            for shown in &page {
                next = Some(shown.at);
                let item = self.item(shown);
                let item = item.filter(|item| item.event.is_known_to(reads));
                if let Some(item) = item.filter(|item| words.are_in_event(&item.event)) {
                    found.push(item);
                    if found.len() >= limit {
                        return Ok((found, next));
                    }
                }
            }
            if page.len() < PAGE {
                return Ok((found, None));
            }
        }
        Ok((found, next))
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
