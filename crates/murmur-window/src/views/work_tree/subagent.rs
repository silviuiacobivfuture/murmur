//! What subagents did, inside the work of their agent and on a page of their own.

use super::{
    super::work_lines::{Fold, Lines, What},
    Place, Writer,
};
use crate::{
    app::App,
    icons,
    text::{one_line, plain_line},
    theme::Actor,
    work::{
        track::{Block, Step},
        words,
    },
};

/// The lines of one subagent. They are read while this is shown.
pub fn of_subagent(app: &App, id: &str, name: &str, runs: bool) -> Lines {
    let mut writer = Writer {
        app,
        lines: Lines::default(),
        is_held: false,
    };
    writer.lines.subagents.push(id.to_owned());
    if let Some(track) = app.work.track(&Some(id.to_owned())) {
        let place = Place {
            at: "one",
            track,
            name,
            rails: Vec::new(),
        };
        writer.track(&place, runs, usize::MAX);
    }
    writer.lines
}

impl Writer<'_> {
    pub(super) fn subagent(&mut self, place: &Place, block: &Block, runs: bool) {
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
                false => plain_line(words::field_of(&entry.text, "description"), 160),
            },
            failed: if has_failed { "Failed" } else { "" }.into(),
            is_running: runs && step.is_unanswered(),
            is_done: !step.results.is_empty() && !has_failed,
            at: step.at,
            is_open: self.is_open(&at),
            ..Fold::default()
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
            is_open: self.is_open(&at),
            ..Fold::default()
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
