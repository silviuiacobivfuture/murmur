//! What the window tells about results and errors.

mod warned;

use std::{cell::Cell, path::PathBuf, time::Duration};

use eframe::egui::{Context, Event, OutputCommand};
use murmur_proto::{Failure, ProblemKind, Status};

use self::warned::Warned;
use crate::text;

/// How long a result is shown, in seconds. A saved file stays longer, to copy its path.
const SHOWN: f64 = 4.0;

/// The result of an action or a problem in the background.
#[derive(Clone)]
pub struct Problem {
    pub title: String,
    pub failure: Failure,
    /// The title is the message of the failure, which then need not be said again.
    pub says_message: bool,
}

impl Problem {
    /// Whether there is more to know than its line says.
    pub fn has_details(&self) -> bool {
        !self.says_message || !self.failure.why.is_empty()
    }
}

/// The last result, and every error until it is dismissed.
#[derive(Default)]
pub struct Notices {
    pub done: Option<Done>,
    pub problems: Vec<Problem>,
    /// Newest first. Those never hide a problem.
    pub warnings: Vec<Warned>,
    /// Each of them is shown, and not only how many there are.
    pub shows_warnings: bool,
}

pub struct Done {
    pub text: String,
    /// It says why nothing was done.
    pub is_refusal: bool,
    /// Whether a frame had it, which only found out how large it is.
    is_measured: Cell<bool>,
    /// When a frame showed it first, in the time of the frames. So a window that is
    /// slow or hidden does not lose it before the Human can see it.
    since: Cell<Option<f64>>,
    /// A saved file, so that its path can be copied.
    pub path: Option<PathBuf>,
}

const MAX_PROBLEMS: usize = 20;

impl Notices {
    pub fn done(&mut self, text: String, path: Option<PathBuf>) {
        self.say(text, path, false);
    }

    /// Why what was pressed does nothing.
    pub fn refused(&mut self, text: String) {
        self.say(text, None, true);
    }

    /// Each copy is told, also where its button does not say what it took. What the keys
    /// copied out of a text needs no words.
    pub fn copied(&mut self, ctx: &Context) {
        let is_copy = |one: &OutputCommand| matches!(one, OutputCommand::CopyText(_));
        let by_keys = |one: &Event| matches!(one, Event::Copy | Event::Cut);
        let is_told = self
            .done
            .as_ref()
            .is_some_and(|done| done.since.get().is_none());
        if !is_told
            && ctx.output(|output| output.commands.iter().any(is_copy))
            && !ctx.input(|input| input.events.iter().any(by_keys))
        {
            self.done("Copied".into(), None);
            ctx.request_repaint();
        }
    }

    fn say(&mut self, text: String, path: Option<PathBuf>, is_refusal: bool) {
        self.done = Some(Done {
            text,
            is_refusal,
            is_measured: Cell::new(false),
            since: Cell::new(None),
            path,
        });
    }

    /// The last result while it is to be shown, and one more frame when that ends.
    pub fn shown(&self, ctx: &Context) -> Option<&Done> {
        let done = self.done.as_ref()?;
        if !done.is_measured.replace(true) {
            ctx.request_repaint();
            return Some(done);
        }
        let now = ctx.input(|input| input.time);
        let since = done.since.get().unwrap_or(now);
        done.since.set(Some(since));
        let lasts = match done.path {
            Some(_) => 2.0 * SHOWN,
            None => SHOWN,
        };
        let left = since + lasts - now;
        if left <= 0.0 {
            return None;
        }
        ctx.request_repaint_after(Duration::from_secs_f64(left + 0.02));
        Some(done)
    }

    /// Something that nobody asked about just now. What it is about is its title.
    pub fn reported(&mut self, failure: Failure, status: Option<&Status>) {
        let machines = status.iter().flat_map(|status| &status.machines);
        let names: Vec<_> = machines.map(|machine| machine.name.as_str()).collect();
        let title = match text::one_line(&failure.message, 300) {
            // Every one has a message. A later daemon may not.
            words if words.is_empty() => format!("murmur has a problem: {}", failure.code),
            words => text::sentence(words, &names),
        };
        if ProblemKind::of(&failure.code) == ProblemKind::Fault {
            return self.add(title, failure, true);
        }
        let new = Warned::new(title, failure, status, text::now());
        self.warnings.retain(|known| !known.is_same(&new));
        self.warnings.insert(0, new);
        self.warnings.truncate(MAX_PROBLEMS);
    }

    /// What is over on its machine goes away.
    pub fn settle(&mut self, status: &Status) {
        let now = text::now();
        self.warnings.retain_mut(|one| one.lasts(status, now));
        self.shows_warnings &= self.warnings.len() > 1;
    }

    pub fn problem(&mut self, title: String, failure: Failure) {
        self.add(title, failure, false);
    }

    fn add(&mut self, title: String, failure: Failure, says_message: bool) {
        // The same problem again says nothing new.
        self.problems
            .retain(|known| known.failure != failure || known.title != title);
        self.problems.insert(
            0,
            Problem {
                title,
                failure,
                says_message,
            },
        );
        self.problems.truncate(MAX_PROBLEMS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_stays_from_the_first_frame_that_shows_it() {
        let ctx = Context::default();
        let mut notices = Notices::default();
        let shows = |notices: &Notices, time: f64| {
            let input = eframe::egui::RawInput {
                time: Some(time),
                ..Default::default()
            };
            let mut is_shown = false;
            let mut output = ctx.run_ui(input, |ui| is_shown = notices.shown(ui.ctx()).is_some());
            output.textures_delta.clear();
            is_shown
        };
        notices.done("Saved".into(), None);
        // The second frame, which is the first that can be read, came late.
        for (time, is_shown) in [(50.0, true), (60.0, true), (63.9, true), (64.1, false)] {
            assert_eq!(shows(&notices, time), is_shown, "{time}");
        }
        notices.done("Saved".into(), Some("/a".into()));
        for (time, is_shown) in [(70.0, true), (70.1, true), (78.0, true), (78.2, false)] {
            assert_eq!(shows(&notices, time), is_shown, "{time}");
        }
    }

    #[test]
    fn repeated_problems_are_listed_once() {
        let failure = Failure {
            code: "a.b".into(),
            message: "m".into(),
            why: "w".into(),
            fix: "f".into(),
        };
        let mut notices = Notices::default();
        notices.problem("one".into(), failure.clone());
        notices.problem("one".into(), failure.clone());
        notices.problem("two".into(), failure);
        assert_eq!(notices.problems.len(), 2);
    }
}
