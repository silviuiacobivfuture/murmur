//! One of several, some of several, and yes or no.

use std::io;

use super::{Frame, Key, STOPPED, Screen, help, next, settled, space, title};
use crate::{
    look::{Look, Tone},
    text::{fit, wrap},
};

/// Something to choose.
#[derive(Debug, Clone, Default)]
pub struct Offer {
    pub label: String,
    /// What it means. May be empty.
    pub about: String,
}

impl Offer {
    pub fn new(label: impl Into<String>, about: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            about: about.into(),
        }
    }
}

pub struct Menu<'a> {
    pub question: &'a str,
    pub offers: &'a [Offer],
    /// Whether any number of them may be taken.
    pub several: bool,
}

struct State {
    at: usize,
    taken: Vec<bool>,
    /// Digits of a number that is not complete yet.
    typed: usize,
    /// Nothing was taken, although something is needed.
    missing: bool,
}

/// Returns the places of what was taken, or `None` if the Human stopped.
pub fn choose(screen: &mut dyn Screen, look: &Look, menu: &Menu) -> io::Result<Option<Vec<usize>>> {
    let count = menu.offers.len();
    let mut state = State {
        at: 0,
        taken: vec![false; count],
        typed: 0,
        missing: false,
    };
    let mut frame = Frame::default();
    loop {
        let lines = draw(screen, look, menu, &state);
        frame.draw(screen, &lines, None)?;
        let key = next(screen)?;
        let typed = std::mem::take(&mut state.typed);
        state.missing = false;
        let mut enter = false;
        match key {
            Key::Up | Key::Char('k') => state.at = (state.at + count - 1) % count,
            Key::Down | Key::Char('j') => state.at = (state.at + 1) % count,
            Key::Home => state.at = 0,
            Key::End => state.at = count - 1,
            Key::Char(' ') if menu.several => state.taken[state.at] ^= true,
            Key::Char(c) if c.is_ascii_digit() => {
                let digit = c.to_digit(10).unwrap_or(0) as usize;
                let number = [typed * 10 + digit, digit]
                    .into_iter()
                    .find(|number| (1..=count).contains(number));
                let Some(number) = number else { continue };
                state.at = number - 1;
                match number * 10 <= count {
                    // Another digit may follow, or Enter.
                    true => state.typed = number,
                    false if menu.several => state.taken[state.at] ^= true,
                    false => enter = true,
                }
            }
            Key::Enter => enter = true,
            Key::Stop => {
                let line = settled(look, space(screen), menu.question, STOPPED);
                frame.finish(screen, &line)?;
                return Ok(None);
            }
            _ => {}
        }
        if !enter {
            continue;
        }
        let places: Vec<_> = match menu.several {
            true => (0..count).filter(|place| state.taken[*place]).collect(),
            false => vec![state.at],
        };
        if places.is_empty() {
            state.missing = true;
            continue;
        }
        let labels: Vec<_> = places
            .iter()
            .map(|place| menu.offers[*place].label.as_str())
            .collect();
        let line = settled(look, space(screen), menu.question, &labels.join(", "));
        frame.finish(screen, &line)?;
        return Ok(Some(places));
    }
}

fn draw(screen: &dyn Screen, look: &Look, menu: &Menu, state: &State) -> Vec<String> {
    let space = space(screen);
    let (_, height) = screen.size();
    let mut lines = title(look, space, menu.question);
    let keys = match (menu.several, state.missing) {
        (true, true) => "Choose at least one with the space bar",
        (true, false) => "↑ ↓ move   Space takes   Enter goes on   Esc stops",
        (false, _) => "↑ ↓ or a number   Enter chooses   Esc stops",
    };
    let blocks: Vec<Vec<String>> = (0..menu.offers.len())
        .map(|place| offer(look, space, menu, state, place))
        .collect();
    // On a low terminal, only what is chosen now is explained, and only what is
    // near it is shown.
    let free = height.saturating_sub(lines.len() + 2).max(1);
    let all: usize = blocks.iter().map(Vec::len).sum();
    if all <= free {
        lines.extend(blocks.into_iter().flatten());
    } else {
        let mut chosen = blocks[state.at].clone();
        chosen.truncate(free);
        let others = free - chosen.len();
        let first = state
            .at
            .saturating_sub(others / 2)
            .min(menu.offers.len().saturating_sub(others + 1));
        for (place, block) in blocks.iter().enumerate().skip(first).take(others + 1) {
            match place == state.at {
                true => lines.extend(chosen.iter().cloned()),
                false => lines.extend(block.first().cloned()),
            }
        }
    }
    let tone = if state.missing {
        Tone::Warn
    } else {
        Tone::Quiet
    };
    lines.push(look.paint(tone, &fit(&format!("  {keys}"), space)));
    lines
}

/// One line for its name, and more for what it means.
fn offer(look: &Look, space: usize, menu: &Menu, state: &State, place: usize) -> Vec<String> {
    let Offer { label, about } = &menu.offers[place];
    let is_here = place == state.at;
    let (sign, tone) = match is_here {
        true => (look.paint(Tone::Title, "›"), Tone::Title),
        false => (" ".into(), Tone::Plain),
    };
    let number = look.paint(Tone::Quiet, &format!("{:>2}", place + 1));
    let mark = match (menu.several, state.taken[place]) {
        (false, _) => String::new(),
        (true, true) => look.paint(Tone::Good, "[x] "),
        (true, false) => "[ ] ".into(),
    };
    let taken = if menu.several { 4 } else { 0 };
    let name = fit(label, space.saturating_sub(6 + taken));
    let mut lines = vec![format!(
        "{sign} {number}  {mark}{}",
        look.paint(tone, &name)
    )];
    if !about.is_empty() {
        let text = wrap(about, Some(space.saturating_sub(6)));
        lines.extend(
            text.iter()
                .map(|line| format!("      {}", look.commands(Tone::Quiet, line))),
        );
    }
    lines
}

/// One key is enough. `None` if the Human stopped.
pub fn yes_no(
    screen: &mut dyn Screen,
    look: &Look,
    question: &str,
    default: bool,
) -> io::Result<Option<bool>> {
    let mut frame = Frame::default();
    let mut answer = default;
    let result = loop {
        let space = space(screen);
        let mut lines = title(look, space, question);
        let word = |word: &str, is_chosen: bool| match is_chosen {
            true => look.paint(Tone::Title, &format!("› {word}")),
            false => format!("  {word}"),
        };
        lines.push(format!(
            "  {}  {}",
            word("Yes", answer),
            word("No", !answer)
        ));
        let usual = if answer { "yes" } else { "no" };
        let keys = format!("y or n   Enter means {usual}   Esc stops");
        lines.push(help(look, space, &keys));
        frame.draw(screen, &lines, None)?;
        match next(screen)? {
            Key::Char('y' | 'Y') => break Some(true),
            Key::Char('n' | 'N') => break Some(false),
            Key::Left | Key::Up | Key::Char('h' | 'k') => answer = true,
            Key::Right | Key::Down | Key::Char('l' | 'j') => answer = false,
            Key::Enter => break Some(answer),
            Key::Stop => break None,
            _ => {}
        }
    };
    let word = match result {
        Some(true) => "Yes",
        Some(false) => "No",
        None => STOPPED,
    };
    let line = settled(look, space(screen), question, word);
    frame.finish(screen, &line)?;
    Ok(result)
}
