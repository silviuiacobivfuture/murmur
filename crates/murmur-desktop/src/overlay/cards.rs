//! What is on each kind of card.

use super::{
    boxes::{BoxCard, Shown},
    font::Font,
    press::Press,
    progress::{File, Progress, State, Whole},
    sheet::{INSET, Mark, Sheet, TEXT, TITLE, WIDTH, WORD, ink},
};

const ICON: f32 = 18.0;
/// Where texts begin, beside the icon.
const LEFT: f32 = INSET + ICON + 10.0;
const RIGHT: f32 = WIDTH - INSET;
const TITLE_LINE: f32 = 19.0;
const TEXT_LINE: f32 = 17.5;
const CLOSE: f32 = 24.0;
/// Files with a line of their own, and with the pointer on the card.
const FEW: usize = 3;
const MANY: usize = 10;

/// The cross in the corner.
fn close(sheet: &mut Sheet<'_>, press: Press) {
    let (x, y) = (WIDTH - CLOSE - 6.0, 8.0);
    sheet.mark(Mark::Close, x + 6.0, y + 6.0, 12.0, ink::SOFT);
    sheet.hit((x, y, CLOSE, CLOSE), press);
}

fn paragraph(sheet: &mut Sheet<'_>, text: &str, most: usize, color: crate::paint::Ink) {
    for line in sheet.font.wrap(text, TEXT, RIGHT - LEFT, most) {
        sheet.text(&line, TEXT, LEFT, sheet.y, color);
        sheet.y += TEXT_LINE;
    }
}

/// A notification.
pub(super) fn notification<'a>(font: &'a Font, shown: &Shown, more: usize) -> Sheet<'a> {
    let mut sheet = Sheet::new(font);
    let BoxCard {
        title,
        body,
        subject,
        buttons,
        asks,
        opens,
    } = &shown.card;
    let (mark, color) = match asks {
        true => (Mark::Asks, ink::WARN),
        false => (Mark::News, ink::ACCENT),
    };
    sheet.mark(mark, INSET, sheet.y, ICON, color);
    for line in font.wrap(title, TITLE, RIGHT - LEFT - CLOSE + 6.0, 2) {
        sheet.text(&line, TITLE, LEFT, sheet.y, ink::TEXT);
        sheet.y += TITLE_LINE;
    }
    sheet.y += 2.0;
    paragraph(&mut sheet, body, 7, ink::SOFT);
    if let (Some((yes, no)), Some(subject)) = (buttons, subject) {
        sheet.y += 8.0;
        let decide = |allow| Press::Decide {
            subject: *subject,
            allow,
        };
        let mut all = vec![(yes.as_str(), decide(true)), (no.as_str(), decide(false))];
        if *opens {
            all.push(("Open murmur", Press::Open));
        }
        sheet.buttons(LEFT, &all, true);
    }
    if more > 0 {
        sheet.y += 6.0;
        sheet.text(&format!("{more} more"), WORD, LEFT, sheet.y, ink::SOFT);
        sheet.y += TEXT_LINE;
    }
    close(&mut sheet, Press::Close { id: shown.id });
    sheet.y += INSET - 2.0;
    if *opens {
        // Last, since what lies on it comes first.
        sheet.hit((0.0, 0.0, WIDTH, sheet.y), Press::Open);
    }
    sheet
}

fn sign(state: &State, sending: bool) -> (Mark, crate::paint::Ink) {
    match state {
        State::Moving if sending => (Mark::Up, ink::ACCENT),
        State::Moving => (Mark::Down, ink::ACCENT),
        State::Done => (Mark::Done, ink::GOOD),
        State::Stopped => (Mark::Stopped, ink::SOFT),
        State::Failed { .. } => (Mark::Failed, ink::BAD),
    }
}

/// The files on their way. `is_large` while the pointer is on it.
pub(super) fn files<'a>(
    font: &'a Font,
    progress: &Progress,
    whole: &Whole,
    is_large: bool,
) -> Sheet<'a> {
    let mut sheet = Sheet::new(font);
    let all = progress.lines();
    let is_moving = whole.state == State::Moving;
    let sending = all
        .iter()
        .any(|file| file.state == State::Moving && file.sending);
    let (mark, color) = sign(&whole.state, sending);
    sheet.mark(mark, INSET, sheet.y, ICON, color);
    let room = RIGHT - LEFT - CLOSE + 6.0;
    sheet.text(
        &font.fit(&whole.title, TITLE, room),
        TITLE,
        LEFT,
        sheet.y,
        ink::TEXT,
    );
    sheet.y += TITLE_LINE;
    let detail = font.fit(&whole.detail, TEXT, RIGHT - LEFT);
    sheet.text(&detail, TEXT, LEFT, sheet.y, ink::SOFT);
    sheet.y += TEXT_LINE + 4.0;
    // One file alone has its bar below its name.
    if is_moving && (all.len() > 1 || whole.waiting > 0) {
        sheet.bar(LEFT, sheet.y, RIGHT - LEFT, whole.part, ink::ACCENT);
        sheet.y += 12.0;
    }
    let most = if is_large { MANY } else { FEW };
    let is_wanted = |file: &&&File| {
        is_large || !is_moving || !matches!(file.state, State::Done | State::Stopped)
    };
    let wanted: Vec<_> = all.iter().filter(is_wanted).collect();
    for file in wanted.iter().take(most) {
        one_file(&mut sheet, file, is_large);
    }
    let hidden = wanted.len().saturating_sub(most);
    let mut rest = Vec::new();
    if hidden > 0 {
        rest.push(format!("+{hidden} more"));
    }
    if whole.waiting > 0 {
        rest.push(format!("+{} waiting", whole.waiting));
    }
    if !rest.is_empty() {
        sheet.text(&rest.join(", "), TEXT, LEFT, sheet.y, ink::SOFT);
        sheet.y += TEXT_LINE + 4.0;
    }
    if is_moving {
        sheet.y += 4.0;
        sheet.buttons(LEFT, &[("Stop", Press::StopAll)], false);
    }
    sheet.y += INSET - 2.0;
    close(&mut sheet, Press::Seen);
    sheet
}

fn one_file(sheet: &mut Sheet<'_>, file: &File, is_large: bool) {
    const SMALL: f32 = 12.0;
    let (mark, color) = sign(&file.state, file.sending);
    sheet.mark(mark, LEFT, sheet.y + 2.5, SMALL, color);
    let left = LEFT + SMALL + 8.0;
    let mut right = RIGHT;
    let is_moving = file.state == State::Moving;
    if is_moving && is_large {
        let area = (RIGHT - 16.0, sheet.y - 1.0, 20.0, 20.0);
        sheet.mark(Mark::Close, RIGHT - 11.0, sheet.y + 4.0, 9.0, ink::SOFT);
        sheet.hit(area, Press::Stop(file.key.clone()));
        right -= 22.0;
    }
    if is_moving {
        // Never claims to be complete before it is.
        let percent = format!("{}%", ((file.part() * 100.0) as u32).min(99));
        right = sheet.right(&percent, TEXT, right, sheet.y, ink::SOFT) - 8.0;
    }
    let name = match file.name.is_empty() {
        true => "a file",
        false => &file.name,
    };
    let name = sheet.font.fit(name, TEXT, right - left);
    sheet.text(&name, TEXT, left, sheet.y, ink::TEXT);
    sheet.y += TEXT_LINE + 1.5;
    if is_moving {
        sheet.bar(left, sheet.y, RIGHT - left, file.part(), ink::ACCENT);
        sheet.y += 9.0;
    }
    if let State::Failed { why, fix } = &file.state {
        let room = RIGHT - left;
        for text in [why.clone(), format!("What to do: {fix}")] {
            for line in sheet.font.wrap(&text, TEXT, room, 3) {
                sheet.text(&line, TEXT, left, sheet.y, ink::SOFT);
                sheet.y += TEXT_LINE;
            }
        }
        // Only the machine that gets a file can fetch the rest.
        if !file.sending {
            sheet.y += 6.0;
            sheet.buttons(
                left,
                &[("Try again", Press::Again(file.key.clone()))],
                false,
            );
        }
        sheet.y += 4.0;
    }
    sheet.y += 2.0;
}
