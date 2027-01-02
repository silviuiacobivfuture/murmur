//! What earlier leads wrote down, and what agents propose. Both wait in the room for
//! whoever leads next.

use murmur_core::quote::utc;

use super::layout::{Piece, Quote, Section};
use crate::Engine;

/// Of several leads, the latest ones.
const MAX_NOTES: usize = 3;
const MAX_PROPOSED: usize = 20;

pub(super) fn notes(engine: &Engine) -> Section {
    let mut all = engine.lead_notes();
    let count = all.len();
    all.truncate(MAX_NOTES);
    let pieces = all.iter().enumerate().map(|(rank, one)| Piece {
        rank,
        head: format!("- {} wrote at {}:\n", one.by, utc(one.at)),
        text: Some(Quote::new(&one.text, 3, "")),
    });
    Section {
        title:
            "\n# Notes of the leads before you\nWrite your own ones with the tool `lead_notes`, \
                so that the next lead finds them.\n"
                .into(),
        share: 1,
        pieces: pieces.collect(),
        others: count.saturating_sub(MAX_NOTES),
    }
}

pub(super) fn proposals(engine: &Engine) -> Section {
    let mut all = engine.proposals(false);
    let count = all.len();
    all.truncate(MAX_PROPOSED);
    let pieces = all.iter().map(|(_, one)| {
        let by = one.by.as_ref().map(ToString::to_string);
        let by = by.unwrap_or_else(|| "an agent that left".into());
        Piece {
            rank: 0,
            head: format!("- {}, by {by}:\n", one.key),
            text: Some(Quote::new(&one.title, 1, "")),
        }
    });
    Section {
        title: format!(
            "\n# Proposals without an answer ({count})\nAnswer each one with the tool \
             `task_answer`.\n"
        ),
        share: 2,
        pieces: pieces.collect(),
        others: count.saturating_sub(MAX_PROPOSED),
    }
}
