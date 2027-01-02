//! How murmur leads a person through something longer: numbered steps, one
//! sentence for each new word, and a sign that something is going on.

use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use crate::{
    CliError, Env,
    interrupt::Interrupt,
    look::{Look, Tone},
    text::{fit, for_console, wrap},
};

/// Longer lines are hard to read.
const WIDTH: usize = 80;
const FRAME: Duration = Duration::from_millis(90);

/// Where the conversation is.
#[derive(Default)]
pub struct Talk {
    /// The titles of all steps. Empty outside setup.
    steps: Vec<&'static str>,
    /// How many of them have begun.
    begun: usize,
    spinner: Option<Spinner>,
}

impl Talk {
    /// Something else is about to be written.
    pub fn rest(&mut self) {
        self.spinner = None;
    }
}

/// A line that moves while something takes its time. It ends when dropped.
struct Spinner {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Spinner {
    fn start(look: &Look, text: &str) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let text = fit(text, look.width.unwrap_or(WIDTH).saturating_sub(4));
        let look = look.clone();
        let thread = thread::spawn(move || {
            let show = |text: String| {
                let mut out = io::stderr().lock();
                // Nothing depends on it.
                let _ = out.write_all(for_console(text).as_bytes());
                let _ = out.flush();
            };
            for sign in "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏".chars().cycle() {
                if stopped.load(Ordering::Relaxed) {
                    break;
                }
                let sign = look.paint(Tone::Title, &sign.to_string());
                show(format!("\r{sign} {text}\x1b[K"));
                thread::park_timeout(FRAME);
            }
            show("\r\x1b[K".into());
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Spinner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

impl Env {
    /// Whether questions are drawn and answered with single keys. NO_COLOR and
    /// TERM=dumb keep everything in plain lines, which screen readers need.
    pub fn draws(&self) -> bool {
        self.can_draw && self.err_color && self.can_ask()
    }

    /// Announces the steps of a conversation. Without a person there are none.
    pub fn plan(&mut self, steps: &[&'static str]) {
        self.talk.steps = steps.to_vec();
        self.talk.begun = 0;
    }

    pub fn has_plan(&self) -> bool {
        !self.talk.steps.is_empty()
    }

    /// Leaves out steps that were done another time.
    pub fn past(&mut self, steps: usize) {
        self.talk.begun = steps;
    }

    /// Begins the next step.
    pub fn step(&mut self) {
        let look = self.err_look();
        let total = self.talk.steps.len();
        let Some(title) = self.talk.steps.get(self.talk.begun).copied() else {
            return;
        };
        self.talk.begun += 1;
        let begun = self.talk.begun;
        let signs: Vec<_> = (1..=total)
            .map(|step| match step {
                step if step < begun => look.paint(Tone::Good, "✓"),
                step if step == begun => look.paint(Tone::Title, "●"),
                _ => look.paint(Tone::Quiet, "○"),
            })
            .collect();
        let count = look.paint(Tone::Quiet, &format!("Step {begun} of {total}"));
        let title = look.paint(Tone::Title, title);
        let heading = format!("{}  {count}  {title}", signs.join(" "));
        // The line across makes each step easy to find again further up in the terminal.
        // Without drawing it would only be read aloud.
        if self.draws() {
            let width = look.width.map_or(WIDTH, |width| width.min(WIDTH));
            let line = look.paint(Tone::Quiet, &"─".repeat(width));
            self.note(&format!("\n\n{line}\n{heading}\n"));
        } else {
            self.note(&format!("\n{heading}"));
        }
    }

    /// Says how a step ended.
    pub fn finished(&mut self, text: &str) {
        if self.has_plan() {
            let tick = self.err_look().paint(Tone::Good, "✓");
            let space = if self.draws() { "\n" } else { "" };
            self.note(&format!("{space}{tick} {text}"));
        }
    }

    /// One sentence about a word, where the Human first needs it.
    pub fn concept(&mut self, word: &str, sentence: &str) {
        let look = self.err_look();
        let space = look.width.map(|width| width.min(WIDTH));
        let bar = look.paint(Tone::Lead, "│");
        // The word is painted afterwards, since colours take no room.
        let lines = wrap(
            &format!("{word}: {sentence}"),
            space.map(|space| space.saturating_sub(2)),
        );
        let lines: Vec<_> = lines
            .iter()
            .enumerate()
            .map(|(index, line)| match line.strip_prefix(word) {
                Some(rest) if index == 0 => {
                    format!("{bar} {}{rest}", look.paint(Tone::Lead, word))
                }
                _ => format!("{bar} {line}"),
            })
            .collect();
        self.note(&lines.join("\n"));
    }

    /// Says what takes a moment, until something else is written.
    pub fn busy(&mut self, text: &str) {
        if !self.draws() {
            return self.note(text);
        }
        self.talk.rest();
        self.talk.spinner = Some(Spinner::start(&self.err_look(), text));
    }
}

/// Lets Ctrl+C end what murmur waits for, so that it can still say how to go on.
pub async fn or_interrupted<T>(
    work: impl Future<Output = Result<T, CliError>>,
) -> Result<T, CliError> {
    let interrupt = Interrupt::watch().map_err(|error| CliError::Input(error.to_string()))?;
    // Noticed also if it came while something held up everything else.
    tokio::select! {
        biased;
        () = interrupt.received() => Err(CliError::Interrupted),
        result = work => match interrupt.is_received() {
            true => Err(CliError::Interrupted),
            false => result,
        },
    }
}
