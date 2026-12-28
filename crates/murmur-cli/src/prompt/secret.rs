//! A password or PIN. It is never shown, only how long it is and whether the
//! second one is the same.

use std::io;

use super::{Frame, Key, STOPPED, Screen, help, next, settled, space, title};
use crate::{
    look::{Look, Tone},
    text::{count, fit},
};

const LONGEST: usize = 1024;

/// What a secret has to be.
#[derive(Clone, Copy)]
pub enum Rule<'a> {
    /// It exists already, and murmur cannot tell here whether it is right.
    Known,
    /// A new one with at least so many characters.
    New(usize),
    /// As `New`, or nothing at all.
    NewOrNone(usize),
    /// The same as this one.
    Again(&'a str),
}

/// What to say about it so far, and whether it can be taken.
fn judge(rule: Rule, typed: &str) -> (Tone, String, bool) {
    let length = typed.chars().count();
    let size = count(length, "character", "characters");
    match rule {
        Rule::Known if length == 0 => (Tone::Quiet, "It is not shown".into(), true),
        Rule::Known => (Tone::Quiet, size, true),
        Rule::New(least) if length == 0 => {
            (Tone::Quiet, format!("At least {least} characters"), false)
        }
        Rule::NewOrNone(least) if length == 0 => {
            let text = format!("At least {least} characters, or Enter for none");
            (Tone::Quiet, text, true)
        }
        Rule::New(least) | Rule::NewOrNone(least) if length < least => {
            let more = least - length;
            (Tone::Warn, format!("{size}, {more} more needed"), false)
        }
        Rule::New(_) | Rule::NewOrNone(_) => (Tone::Good, format!("✓ {size}"), true),
        Rule::Again("") if length == 0 => (Tone::Quiet, "Enter for none".into(), true),
        Rule::Again(_) if length == 0 => (Tone::Quiet, "The same once more".into(), false),
        Rule::Again(first) if first == typed => {
            (Tone::Good, format!("✓ {size}, both are the same"), true)
        }
        // Either of the two can be the wrong one, so both can be typed again.
        Rule::Again(first) if first.starts_with(typed) => {
            (Tone::Quiet, format!("{size}, the same so far"), true)
        }
        Rule::Again(_) => (
            Tone::Warn,
            format!("{size}, different from the first. Enter begins again with both"),
            true,
        ),
    }
}

/// `None` if the Human stopped.
pub fn secret(
    screen: &mut dyn Screen,
    look: &Look,
    question: &str,
    rule: Rule,
) -> io::Result<Option<String>> {
    let question = question.trim().trim_end_matches(':');
    let mut typed = String::new();
    let mut frame = Frame::default();
    loop {
        let space = space(screen);
        let mut lines = title(look, space, question);
        let row = lines.len();
        let dots = typed.chars().count().min(space.saturating_sub(5));
        lines.push(format!(
            "  {} {}",
            look.paint(Tone::Title, "›"),
            "•".repeat(dots)
        ));
        let (tone, state, is_ready) = judge(rule, &typed);
        lines.push(look.paint(tone, &fit(&format!("  {state}"), space)));
        lines.push(help(
            look,
            space,
            "Enter goes on   Ctrl+U clears   Esc stops",
        ));
        frame.draw(screen, &lines, Some((row, dots + 4)))?;
        match next(screen)? {
            Key::Stop => {
                frame.finish(screen, &settled(look, space, question, STOPPED))?;
                return Ok(None);
            }
            Key::Enter if is_ready => {
                // Its length was for the Human while typing, not for the scrollback.
                let word = if typed.is_empty() { "none" } else { "typed" };
                frame.finish(screen, &settled(look, space, question, word))?;
                return Ok(Some(typed));
            }
            Key::Clear => typed.clear(),
            Key::Back => {
                typed.pop();
            }
            Key::Char(c) if typed.len() < LONGEST => typed.push(c),
            _ => {}
        }
    }
}
