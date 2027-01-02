//! Turns what is loaded of a transcript into lines: what somebody said, steps that
//! followed each other, and subagents with all that they did themselves.

use murmur_core::Address;
use murmur_proto::Actor as Author;

use super::work_lines::{At, Fold, Lines, Speaker, What, secret, speaker, stamp, stamp_of};
use crate::{
    app::App,
    icons,
    text::{plain_line, plural},
    theme::Actor,
    work::{
        change,
        track::{Block, Kind, Piece, Step, Track},
        words,
    },
};

mod chat;
mod subagent;
pub use chat::beside_messages;
pub use subagent::of_subagent;

/// Where the lines of a transcript go.
struct Place<'a> {
    at: &'a str,
    track: &'a Track,
    /// Who works there.
    name: &'a str,
    rails: Vec<bool>,
}

impl Place<'_> {
    fn at(&self, piece: usize) -> At {
        At {
            track: self.track.id.clone(),
            piece,
        }
    }

    fn inside(&self, is_subagent: bool) -> Vec<bool> {
        let mut rails = self.rails.clone();
        rails.push(is_subagent);
        rails
    }
}

struct Writer<'a> {
    app: &'a App,
    lines: Lines,
    /// The agent stands still until the Human answers.
    is_held: bool,
}

/// The lines of an agent's own transcript with all that is open in it.
pub fn work(app: &App, who: &Address) -> Lines {
    let Some(track) = app.work.track(&None) else {
        return Lines::default();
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
    writer.track(&place, app.is_working(who), app.work.shown);
    writer.lines
}

impl Writer<'_> {
    fn is_open(&self, at: &str) -> bool {
        self.app.work.opened.contains(at)
    }

    fn plain(&mut self, place: &Place, name: &str, what: What) {
        let key = format!("{}/{name}", place.at);
        let text = match &what {
            What::Warn(text) | What::Faint(text) | What::Note(text) => text.len(),
            _ => 0,
        };
        self.lines.push(key, &place.rails, stamp(text), what);
    }

    fn track(&mut self, place: &Place, runs: bool, shown: usize) {
        let track = place.track;
        let hidden = track.blocks.len().saturating_sub(shown);
        let has_more = track.older.is_some() || hidden > 0;
        if track.id.is_none() {
            self.lines.has_more = has_more;
        }
        if has_more {
            let what = What::Earlier {
                track: track.id.clone(),
                is_busy: track.is_busy,
                is_button: track.id.is_some() || track.stuck.is_some(),
            };
            self.plain(place, "more", what);
        } else if track.skipped > 0 {
            let records = plural(track.skipped, "record", "records");
            let are = if track.skipped == 1 { "is" } else { "are" };
            let text = format!("{records} of a kind that murmur does not know {are} not shown.");
            self.plain(place, "skipped", What::Faint(text));
        }
        for (index, block) in track.blocks.iter().enumerate().skip(hidden) {
            let is_last = index + 1 == track.blocks.len();
            match block.kind {
                Kind::Steps => self.steps(place, block, runs && is_last),
                // Several subagents work at the same time.
                Kind::Subagent => self.subagent(place, block, runs),
                Kind::Notice => self.notice(place, block),
                Kind::Sent => self.sent(place, block, runs && is_last),
                Kind::Text => self.said(place, block, index == 0),
            }
        }
        if !track.is_loaded && track.stuck.is_none() {
            self.plain(place, "loading", What::Faint("Loading".into()));
        }
        if track.is_loaded && track.blocks.is_empty() && !has_more {
            self.plain(place, "nothing", What::Faint("Nothing yet.".into()));
        }
        if let Some(stuck) = &track.stuck {
            let (what, fix) = (&stuck.failure.message, &stuck.failure.fix);
            let text = format!("Not up to date: {what}. Fix: {fix}");
            self.plain(place, "failure", What::Warn(text));
        }
    }

    /// Returns whether it is open.
    fn fold(&mut self, place: &Place, key: String, fold: Fold) -> bool {
        let is_open = fold.is_open;
        let parts = (fold.title.len(), fold.about.len(), &fold.failed);
        let stamp = stamp((parts, fold.waits));
        self.lines.push(key, &place.rails, stamp, What::Fold(fold));
        is_open
    }

    fn steps(&mut self, place: &Place, block: &Block, runs: bool) {
        let steps: Vec<_> = block.steps.iter().collect();
        self.together(place, &block.key, &steps, runs);
    }

    /// Steps that are one line until it is opened. A single one is that line itself.
    fn together(&mut self, place: &Place, key: &str, steps: &[&Step], runs: bool) {
        let track = place.track;
        let (Some(last), false) = (steps.last(), steps.len() == 1) else {
            for step in steps {
                self.step(place, step, runs);
            }
            return;
        };
        let failed = steps.iter().filter(|step| track.has_failed(step)).count();
        let glyphs = steps.iter().map(|step| words::glyph(track, step));
        let first = words::glyph(track, steps[0]);
        let is_open_end = runs && last.is_unanswered();
        let at = format!("{}/{key}", place.at);
        let fold = Fold {
            glyph: match glyphs.clone().all(|glyph| glyph == first) {
                true => first,
                false => icons::WRENCH,
            },
            actor: Some(Actor::Tool),
            title: words::summary(track, steps.iter().copied()),
            failed: match failed {
                0 => String::new(),
                count => format!("{count} failed"),
            },
            is_running: is_open_end,
            waits: self.waits(place, last, is_open_end),
            is_done: failed == 0 && !last.is_unanswered(),
            at: last.at,
            is_open: self.is_open(&at),
            ..Fold::default()
        };
        if self.fold(place, at, fold) {
            let inside = Place {
                rails: place.inside(false),
                ..*place
            };
            for step in steps {
                self.step(&inside, step, runs && step.key == last.key);
            }
        }
    }

    /// What the Human has to do before this step goes on.
    fn waits(&self, place: &Place, step: &Step, runs: bool) -> &'static str {
        let is_held = runs && step.is_unanswered() && place.track.id.is_none() && self.is_held;
        let Some(tool) = step.tool.filter(|_| is_held) else {
            return "";
        };
        match words::deed_of(&place.track.pieces[tool].entry.name).group {
            "ask" => "Waits for your answer",
            _ => "Waits for your yes",
        }
    }

    fn step(&mut self, place: &Place, step: &Step, runs: bool) {
        let track = place.track;
        let at = format!("{}/{}", place.at, step.key);
        let has_failed = track.has_failed(step);
        let fold = Fold {
            glyph: words::glyph(track, step),
            actor: Some(Actor::Tool),
            title: words::title(track, step),
            failed: if has_failed { "Failed" } else { "" }.into(),
            is_running: runs && step.is_unanswered(),
            waits: self.waits(place, step, runs),
            is_done: step.tool.is_some() && !step.results.is_empty() && !has_failed,
            at: step.at,
            is_open: self.is_open(&at),
            ..Fold::default()
        };
        if !self.fold(place, at.clone(), fold) {
            return;
        }
        let inside = Place {
            at: &at,
            rails: place.inside(false),
            ..*place
        };
        if let Some(thought) = step.thought {
            return self.text(&inside, thought, true);
        }
        if let Some(tool) = step.tool {
            let piece = &track.pieces[tool];
            let is_shown = !piece.entry.sensitive || self.is_open(&secret(piece));
            if piece.change.is_some() && is_shown {
                self.part(&inside, "change", "What changed".into(), false);
                let what = What::Change(inside.at(tool));
                self.plain(&inside, "lines", what);
            }
            let name = words::tool_name(&piece.entry.name);
            self.part(&inside, "input", format!("Input for {name}"), false);
            self.text(&inside, tool, false);
        }
        let name = if has_failed {
            "Result: failed"
        } else {
            "Result"
        };
        self.part(&inside, "result", name.into(), has_failed);
        for result in &step.results {
            self.text(&inside, *result, false);
        }
        if step.results.is_empty() {
            let text = match (runs, self.waits(place, step, runs)) {
                (true, "") => "It is still running.",
                (true, _) => "It goes on once you have answered.",
                (false, _) => "No result was kept.",
            };
            self.plain(&inside, "none", What::Note(text.into()));
        }
    }

    /// A message to another agent, with all of its words below the line.
    fn sent(&mut self, place: &Place, block: &Block, runs: bool) {
        for step in &block.steps {
            self.step(place, step, runs);
            let Some(tool) = step.tool else { continue };
            let piece = &place.track.pieces[tool];
            if !piece.entry.sensitive && change::sent(&piece.entry.text).is_some() {
                let key = format!("{}/{}/words", place.at, step.key);
                let stamp = stamp((piece.parts, piece.entry.text.len()));
                let what = What::Sent(place.at(tool));
                self.lines.push(key, &place.rails, stamp, what);
            }
        }
    }

    fn part(&mut self, place: &Place, key: &str, name: String, is_bad: bool) {
        self.plain(place, key, What::Part { name, is_bad });
    }

    fn text(&mut self, place: &Place, piece: usize, is_thought: bool) {
        let at = place.at(piece);
        let piece = &place.track.pieces[piece];
        let key = format!("{}/text {}", place.at, piece.key);
        let stamp = self.stamp_of(piece);
        let what = What::Text { at, is_thought };
        self.lines.push(key, &place.rails, stamp, what);
    }

    fn stamp_of(&self, piece: &Piece) -> u64 {
        let is_shown = self.is_open(&secret(piece));
        stamp_of(piece, is_shown)
    }

    /// `is_first` in a transcript, which is the task if it is of a subagent.
    fn said(&mut self, place: &Place, block: &Block, is_first: bool) {
        let track = place.track;
        let piece = &track.pieces[block.piece];
        let is_task = is_first
            && track.id.is_some()
            && track.older.is_none()
            && piece.entry.actor == Author::Agent;
        let said = match is_task {
            true => Speaker::agent(self.app, "Its task"),
            false => speaker(self.app, place.name, piece),
        };
        let what = What::Said {
            actor: said.actor,
            who: said.who,
            name: said.name,
            about: said.about,
            at: place.at(block.piece),
        };
        let key = format!("{}/{}", place.at, block.key);
        self.lines
            .push(key, &place.rails, self.stamp_of(piece), what);
    }

    /// What Claude Code itself says. An error is open, all else is one line.
    fn notice(&mut self, place: &Place, block: &Block) {
        let piece = &place.track.pieces[block.piece];
        let entry = &piece.entry;
        let at = format!("{}/{}", place.at, block.key);
        if entry.failed {
            let what = What::Fault(place.at(block.piece));
            let stamp = self.stamp_of(piece);
            return self.lines.push(at, &place.rails, stamp, what);
        }
        let fold = Fold {
            glyph: icons::TEXT_T,
            actor: None,
            title: "Note of Claude Code".into(),
            about: match entry.sensitive {
                true => String::new(),
                false => plain_line(&entry.text, 120),
            },
            at: entry.at,
            is_open: self.is_open(&at),
            ..Fold::default()
        };
        if self.fold(place, at.clone(), fold) {
            let inside = Place {
                at: &at,
                rails: place.inside(false),
                ..*place
            };
            self.text(&inside, block.piece, false);
        }
    }
}
