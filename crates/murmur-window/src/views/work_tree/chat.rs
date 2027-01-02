//! What an agent did, as it stands between the messages of its chat. The steps are finer
//! than in the view of the work: only equal ones that follow each other are one line.

use std::collections::HashSet;

use murmur_core::Address;
use murmur_proto::Actor as Author;

use super::{
    super::work_lines::{Line, Lines, What},
    Place, Writer,
};
use crate::{
    app::App,
    work::{
        talks::start,
        track::{Kind, Step, Track},
        words,
    },
};

/// Each line with its time. `said` has the beginnings of what stands in the chat as a
/// message, which is not shown twice.
pub fn beside_messages(
    app: &App,
    who: &Address,
    said: &HashSet<String>,
) -> (Vec<(u64, Line)>, Vec<String>) {
    let Some(track) = app.work.track(&None) else {
        return Default::default();
    };
    let mut writer = Writer {
        app,
        lines: Lines::default(),
        is_held: app.asks_now(who),
    };
    let place = Place {
        at: "",
        track,
        name: &app.model.title(who),
        rails: Vec::new(),
    };
    let runs = app.is_working(who);
    let mut all = Vec::new();
    let mut last = track.pieces.iter().find_map(|piece| piece.entry.at);
    let mut take = |writer: &mut Writer, at: Option<u64>| {
        // Whatever a clock says, they stay in the order of the transcript.
        last = last.max(at);
        let at = last.unwrap_or_default();
        all.extend(writer.lines.all.drain(..).map(|line| (at, line)));
    };
    if track.older.is_some() && !track.blocks.is_empty() {
        let what = What::Earlier {
            track: None,
            is_busy: track.is_busy,
            is_button: true,
        };
        writer.plain(&place, "more", what);
        take(&mut writer, None);
    }
    for (index, block) in track.blocks.iter().enumerate() {
        let runs = runs && (index + 1 == track.blocks.len());
        let piece = &track.pieces[block.piece];
        match block.kind {
            Kind::Steps => {
                for steps in parted(track, &block.steps) {
                    let (Some(first), Some(end)) = (steps.first(), steps.last()) else {
                        continue;
                    };
                    let key = format!("alike {}", first.key);
                    let is_last = block.steps.last().is_some_and(|last| last.key == end.key);
                    writer.together(&place, &key, &steps, runs && is_last);
                    take(&mut writer, first.at);
                }
                continue;
            }
            // Several subagents work at the same time.
            Kind::Subagent => writer.subagent(&place, block, app.is_working(who)),
            // Once it is sent, the message itself stands in the chat.
            Kind::Sent => {
                let is_over = |step: &Step| !step.is_unanswered() && !track.has_failed(step);
                if !block.steps.iter().all(is_over) {
                    writer.sent(&place, block, runs);
                }
            }
            Kind::Notice if piece.entry.failed => writer.notice(&place, block),
            Kind::Notice => {}
            Kind::Text => {
                let is_known = said.contains(&start(&piece.entry.text));
                match piece.entry.actor {
                    _ if is_known => {}
                    Author::Agent => writer.said(&place, block, false),
                    Author::Human => {
                        let key = format!("/typed {}", block.key);
                        let stamp = writer.stamp_of(piece);
                        let what = What::Prompt(block.piece);
                        writer.lines.push(key, &[], stamp, what);
                    }
                    Author::Teammate | Author::System => {}
                }
            }
        }
        take(&mut writer, piece.entry.at);
    }
    (all, writer.lines.subagents)
}

/// Equal steps that follow each other, in their order. Thoughts are only in the view of
/// the work.
fn parted<'a>(track: &Track, steps: &'a [Step]) -> Vec<Vec<&'a Step>> {
    let mut all: Vec<(Option<String>, Vec<&Step>)> = Vec::new();
    for step in steps.iter().filter(|step| step.tool.is_some()) {
        let kind = words::alike(track, step);
        match all.last_mut() {
            Some((last, steps)) if kind.is_some() && *last == kind => steps.push(step),
            _ => all.push((kind, vec![step])),
        }
    }
    all.into_iter().map(|(_, steps)| steps).collect()
}
