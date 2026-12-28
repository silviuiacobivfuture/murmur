//! Turns what is loaded of a transcript into lines: what somebody said, steps that
//! followed each other, and subagents with all that they did themselves.

use murmur_core::Address;
use murmur_proto::Actor as Author;

use super::work_lines::{At, Fold, Lines, What, secret, speaker, stamp, stamp_of};
use crate::{
    app::App,
    icons,
    text::{one_line, plural},
    theme::Actor,
    work::{
        track::{Block, Kind, Piece, Step, Track},
        words,
    },
};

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
}

/// The lines of an agent's own transcript with all that is open in it.
pub fn work(app: &App, who: &Address) -> Lines {
    let Some(track) = app.work.track(&None) else {
        return Lines::default();
    };
    let mut writer = Writer {
        app,
        lines: Lines::default(),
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
        let stamp = stamp((fold.title.len(), fold.about.len(), &fold.failed));
        self.lines.push(key, &place.rails, stamp, What::Fold(fold));
        is_open
    }

    fn steps(&mut self, place: &Place, block: &Block, runs: bool) {
        let track = place.track;
        let (Some(last), false) = (block.steps.last(), block.steps.len() == 1) else {
            for step in &block.steps {
                self.step(place, step, runs);
            }
            return;
        };
        let failed = block.steps.iter().filter(|step| track.has_failed(step));
        let failed = match failed.count() {
            0 => String::new(),
            count => format!("{count} failed"),
        };
        let at = format!("{}/{}", place.at, block.key);
        let fold = Fold {
            glyph: icons::WRENCH,
            actor: Some(Actor::Tool),
            title: words::summary(track, &block.steps),
            about: String::new(),
            failed,
            is_running: runs && last.is_unanswered(),
            at: last.at,
            is_open: self.is_open(&at),
        };
        if self.fold(place, at, fold) {
            let inside = Place {
                rails: place.inside(false),
                ..*place
            };
            for step in &block.steps {
                self.step(&inside, step, runs && step.key == last.key);
            }
        }
    }

    fn step(&mut self, place: &Place, step: &Step, runs: bool) {
        let track = place.track;
        let at = format!("{}/{}", place.at, step.key);
        let has_failed = track.has_failed(step);
        let fold = Fold {
            glyph: match step.thought {
                Some(_) => icons::CHAT_TEXT,
                None => icons::WRENCH,
            },
            actor: Some(Actor::Tool),
            title: words::title(track, step),
            about: String::new(),
            failed: if has_failed { "Failed" } else { "" }.into(),
            is_running: runs && step.is_unanswered(),
            at: step.at,
            is_open: self.is_open(&at),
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
            let name = words::tool_name(&track.pieces[tool].entry.name);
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
            let text = match runs {
                true => "It is still running.",
                false => "No result was kept.",
            };
            self.plain(&inside, "none", What::Note(text.into()));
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
        let (actor, name, about) = match is_task {
            true => (Actor::Agent, "Its task".into(), String::new()),
            false => speaker(self.app, place.name, piece),
        };
        let what = What::Said {
            actor,
            name,
            about,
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
                false => one_line(&entry.text, 120),
            },
            failed: String::new(),
            is_running: false,
            at: entry.at,
            is_open: self.is_open(&at),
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

    fn subagent(&mut self, place: &Place, block: &Block, runs: bool) {
        let track = place.track;
        let Some((step, tool)) = block.steps.first().and_then(|s| Some((s, s.tool?))) else {
            return;
        };
        let entry = &track.pieces[tool].entry;
        let kind = one_line(words::field_of(&entry.text, "subagent_type"), 40);
        let has_failed = track.has_failed(step);
        let at = format!("{}/{}", place.at, step.key);
        let fold = Fold {
            glyph: icons::TREE_STRUCTURE,
            actor: Some(Actor::Subagent),
            title: format!("Subagent {kind}").trim_end().to_owned(),
            about: match entry.sensitive {
                true => String::new(),
                false => one_line(words::field_of(&entry.text, "description"), 160),
            },
            failed: if has_failed { "Failed" } else { "" }.into(),
            is_running: runs && step.is_unanswered(),
            at: step.at,
            is_open: self.is_open(&at),
        };
        if !self.fold(place, at.clone(), fold) {
            return;
        }
        let inside = Place {
            at: &at,
            rails: place.inside(true),
            ..*place
        };
        self.steps_of(
            &inside,
            step,
            tool,
            if kind.is_empty() { "Subagent" } else { &kind },
        );
        if step.results.is_empty() {
            return;
        }
        let name = match has_failed {
            true => "Its answer: failed",
            false => "Its answer",
        };
        self.part(&inside, "its answer", name.into(), has_failed);
        let at = format!("{at}/answer");
        let fold = Fold {
            glyph: icons::ARROW_BEND_UP_LEFT,
            actor: Some(Actor::Agent),
            title: "What the agent got back".into(),
            about: String::new(),
            failed: String::new(),
            is_running: false,
            at: None,
            is_open: self.is_open(&at),
        };
        if self.fold(&inside, at.clone(), fold) {
            let answer = Place {
                at: &at,
                rails: inside.inside(false),
                ..inside
            };
            for result in &step.results {
                self.text(&answer, *result, false);
            }
        }
    }

    /// What a subagent did, or its task if that is not known. A transcript could
    /// name itself as its own subagent, so only what is open is looked at.
    fn steps_of(&mut self, place: &Place, step: &Step, tool: usize, name: &str) {
        let app = self.app;
        let id = place.track.subagent_of(step).cloned();
        let known = id.as_ref().and_then(|_| app.work.track(&id));
        if id.is_none() || known.is_some_and(|track| track.is_missing) {
            let what = What::Lost {
                track: place.track.id.clone(),
                step: step.key.clone(),
            };
            self.plain(place, "missing", what);
            self.part(place, "task", "Its task".into(), false);
            return self.text(place, tool, false);
        }
        self.lines.subagents.extend(id);
        match known {
            Some(track) => {
                let place = Place {
                    at: place.at,
                    track,
                    name,
                    rails: place.rails.clone(),
                };
                self.track(&place, step.is_unanswered(), usize::MAX);
            }
            None => self.plain(place, "loading", What::Faint("Loading".into())),
        }
    }
}
