//! Questions that are drawn and answered with single keys: a choice, yes or no,
//! a line of text, a password. A terminal that cannot do that gets the same
//! questions as plain lines, see `ask`.

mod choice;
mod field;
mod secret;
#[cfg(test)]
mod tests;

use std::io;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::{
    look::{Look, Tone},
    text::{fit, visible_width, width, wrap},
};

pub use choice::{Menu, Offer, choose, yes_no};
pub use field::{Field, edit};
pub use secret::{Rule, secret};

/// What a terminal reports.
#[derive(Debug, Clone)]
pub enum Input {
    Key(KeyEvent),
    /// Its size changed.
    Resize,
}

/// A terminal that sends each key at once and can move its cursor.
pub trait Screen: Send {
    fn write(&mut self, text: &str) -> io::Result<()>;
    /// Waits for a key. `None` if the system wants the program to end.
    fn read(&mut self) -> io::Result<Option<Input>>;
    /// Columns and lines.
    fn size(&self) -> (usize, usize);
}

/// The keys that mean the same in every question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Enter,
    Back,
    Delete,
    /// Clears the line.
    Clear,
    Stop,
    Char(char),
    Redraw,
    Other,
}

fn next(screen: &mut dyn Screen) -> io::Result<Key> {
    let key = match screen.read()? {
        None => return Ok(Key::Stop),
        Some(Input::Resize) => return Ok(Key::Redraw),
        Some(Input::Key(key)) => key,
    };
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    // Windows reports AltGr as both, for characters such as @.
    let control = control && !key.modifiers.contains(KeyModifiers::ALT);
    Ok(match key.code {
        KeyCode::Esc => Key::Stop,
        KeyCode::Char('c' | 'd') if control => Key::Stop,
        KeyCode::Char('u') if control => Key::Clear,
        KeyCode::Char('a') if control => Key::Home,
        KeyCode::Char('e') if control => Key::End,
        // A terminal sends Ctrl+J for a pasted line break.
        KeyCode::Char('j') if control => Key::Enter,
        KeyCode::Char('p') if control => Key::Up,
        KeyCode::Char('n') if control => Key::Down,
        KeyCode::Char(_) if control => Key::Other,
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Enter => Key::Enter,
        KeyCode::Backspace => Key::Back,
        KeyCode::Delete => Key::Delete,
        KeyCode::Up | KeyCode::BackTab => Key::Up,
        KeyCode::Down | KeyCode::Tab => Key::Down,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        _ => Key::Other,
    })
}

/// The lines of a question, which are drawn again after each key.
#[derive(Default)]
struct Frame {
    /// The visible widths of the lines down to the cursor, itself included.
    above: Vec<usize>,
}

impl Frame {
    /// Replaces what was drawn before. The cursor is at a line and column, or
    /// hidden.
    fn draw(
        &mut self,
        screen: &mut dyn Screen,
        lines: &[String],
        cursor: Option<(usize, usize)>,
    ) -> io::Result<()> {
        let mut text = self.back(screen);
        let shown: Vec<_> = lines.iter().map(|line| format!("{line}\x1b[K")).collect();
        text += &shown.join("\r\n");
        text += "\x1b[J";
        let last = lines.len().saturating_sub(1);
        let (row, column) = cursor.unwrap_or((last, 0));
        if row < last {
            text += &format!("\x1b[{}A", last - row);
        }
        text.push('\r');
        if column > 0 {
            text += &format!("\x1b[{column}C");
        }
        text += if cursor.is_some() {
            "\x1b[?25h"
        } else {
            "\x1b[?25l"
        };
        self.above = lines.iter().take(row).map(|l| visible_width(l)).collect();
        self.above.push(column);
        screen.write(&text)
    }

    /// Ends the question and leaves one line in its place.
    fn finish(mut self, screen: &mut dyn Screen, line: &str) -> io::Result<()> {
        let back = self.back(screen);
        screen.write(&format!("{back}{line}\x1b[K\x1b[J\r\n\x1b[?25h"))
    }

    /// Moves to the first line. A narrower window may have broken lines since.
    fn back(&mut self, screen: &dyn Screen) -> String {
        let (columns, _) = screen.size();
        let mut rows = 0;
        for (index, size) in self.above.iter().enumerate() {
            let is_cursor = index + 1 == self.above.len();
            rows += match is_cursor {
                true => size / columns.max(1),
                false => size.saturating_sub(1) / columns.max(1) + 1,
            };
        }
        self.above.clear();
        match rows {
            0 => "\r".into(),
            rows => format!("\r\x1b[{rows}A"),
        }
    }
}

const WIDEST: usize = 100;

/// How wide lines may be. The last column stays free, since some terminals
/// break the line when it is filled.
fn space(screen: &dyn Screen) -> usize {
    screen.size().0.saturating_sub(1).clamp(12, WIDEST)
}

/// The question itself.
fn title(look: &Look, space: usize, text: &str) -> Vec<String> {
    let lines = wrap(text, Some(space.saturating_sub(2)));
    let line = |(index, line): (usize, &String)| {
        let sign = match index {
            0 => look.paint(Tone::Title, "?"),
            _ => " ".into(),
        };
        format!("{sign} {}", look.paint(Tone::Strong, line))
    };
    lines.iter().enumerate().map(line).collect()
}

fn help(look: &Look, space: usize, text: &str) -> String {
    look.paint(Tone::Quiet, &fit(&format!("  {text}"), space))
}

/// What stays on the screen of a question that was answered.
fn settled(look: &Look, space: usize, question: &str, answer: &str) -> String {
    let question = question.trim().trim_end_matches(':');
    // Both stay readable: the answer gets what it needs, up to half of the line.
    let space = space.saturating_sub(4);
    let question = fit(question, space - width(answer).min(space / 2));
    let left = space - width(&question);
    format!(
        "{} {}  {}",
        look.paint(Tone::Title, "›"),
        look.paint(Tone::Quiet, &question),
        look.paint(Tone::Strong, &fit(answer, left))
    )
}

const STOPPED: &str = "stopped";
