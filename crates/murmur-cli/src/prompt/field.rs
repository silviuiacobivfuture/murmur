//! A line of text that can be edited.

use std::io;

use super::{Frame, Key, STOPPED, Screen, help, next, settled, space, title};
use crate::{
    look::{Look, Tone},
    text::{is_unsafe, width, wrap},
};

/// Far more than any name, address or answer.
const LONGEST: usize = 4000;

type Check<'a> = dyn Fn(&str) -> Result<(), String> + 'a;

pub struct Field<'a> {
    pub question: &'a str,
    /// What is there already, and can be changed.
    pub start: &'a str,
    /// Says what is wrong with a text, which is then not taken.
    pub check: &'a Check<'a>,
}

/// A text with a place in it, counted in characters.
struct Line {
    text: Vec<char>,
    at: usize,
}

impl Line {
    fn press(&mut self, key: Key) {
        match key {
            Key::Left => self.at = self.at.saturating_sub(1),
            Key::Right => self.at = (self.at + 1).min(self.text.len()),
            Key::Home => self.at = 0,
            Key::End => self.at = self.text.len(),
            Key::Clear => {
                self.text.clear();
                self.at = 0;
            }
            Key::Back if self.at > 0 => {
                self.at -= 1;
                self.text.remove(self.at);
            }
            Key::Delete if self.at < self.text.len() => {
                self.text.remove(self.at);
            }
            Key::Char(c) if !is_unsafe(c) && self.text.len() < LONGEST => {
                self.text.insert(self.at, c);
                self.at += 1;
            }
            _ => {}
        }
    }

    /// The part around the cursor that fits, and the cursor's column in it.
    fn window(&self, space: usize) -> (String, usize) {
        let size = |part: &[char]| width(&part.iter().collect::<String>());
        let mut start = 0;
        while size(&self.text[start..self.at]) + 1 > space && start < self.at {
            start += 1;
        }
        let mut end = self.at;
        while end < self.text.len() && size(&self.text[start..=end]) < space {
            end += 1;
        }
        let column = size(&self.text[start..self.at]);
        (self.text[start..end].iter().collect(), column)
    }
}

/// `None` if the Human stopped.
pub fn edit(screen: &mut dyn Screen, look: &Look, field: &Field) -> io::Result<Option<String>> {
    let text: Vec<char> = field.start.chars().collect();
    let mut line = Line {
        at: text.len(),
        text,
    };
    let mut frame = Frame::default();
    let mut problem: Option<String> = None;
    loop {
        let space = space(screen);
        let mut lines = title(look, space, field.question);
        let (shown, column) = line.window(space.saturating_sub(4));
        let row = lines.len();
        lines.push(format!("  {} {shown}", look.paint(Tone::Title, "›")));
        match &problem {
            None => lines.push(help(look, space, "Enter goes on   Esc stops")),
            Some(problem) => {
                let text = wrap(problem, Some(space.saturating_sub(4)));
                lines.extend(text.iter().enumerate().map(|(index, line)| {
                    let sign = if index == 0 { "!" } else { " " };
                    look.paint(Tone::Warn, &format!("  {sign} {line}"))
                }));
            }
        }
        frame.draw(screen, &lines, Some((row, column + 4)))?;
        match next(screen)? {
            Key::Stop => {
                let line = settled(look, space, field.question, STOPPED);
                frame.finish(screen, &line)?;
                return Ok(None);
            }
            Key::Enter => {
                let text: String = line.text.iter().collect();
                let text = text.trim().to_owned();
                match (field.check)(&text) {
                    Err(why) => problem = Some(why),
                    Ok(()) => {
                        let line = settled(look, space, field.question, &text);
                        frame.finish(screen, &line)?;
                        return Ok(Some(text));
                    }
                }
            }
            Key::Redraw => {}
            key => {
                problem = None;
                line.press(key);
            }
        }
    }
}
