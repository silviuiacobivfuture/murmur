//! Tables that adapt to the terminal width: long text is shortened first, then
//! the least important columns are left out. Names and IDs are never cut,
//! because people copy them into other commands.

use crate::{
    look::{Look, State, Tone},
    text::{fit, width},
};

const GAP: usize = 2;
const MIN_FLEXIBLE: usize = 12;

#[derive(Clone, Copy)]
pub struct Column {
    title: &'static str,
    flexible: bool,
    /// Columns with a higher number are left out first. Zero is always shown.
    optional: u8,
}

pub const fn column(title: &'static str) -> Column {
    Column {
        title,
        flexible: false,
        optional: 0,
    }
}

impl Column {
    pub const fn flexible(self) -> Self {
        Self {
            flexible: true,
            ..self
        }
    }

    pub const fn optional(self, order: u8) -> Self {
        Self {
            optional: order,
            ..self
        }
    }
}

pub struct Cell {
    text: String,
    tone: Tone,
}

impl<T: Into<String>> From<T> for Cell {
    fn from(text: T) -> Self {
        cell(Tone::Plain, text)
    }
}

pub fn cell(tone: Tone, text: impl Into<String>) -> Cell {
    Cell {
        text: text.into(),
        tone,
    }
}

pub fn state_cell((symbol, word, tone): State) -> Cell {
    cell(tone, format!("{symbol} {word}"))
}

pub fn table(look: &Look, columns: &[Column], rows: &[Vec<Cell>]) -> String {
    let shown = layout(look.width, columns, rows);
    let mut result = String::new();
    let mut line = |cells: Vec<(&str, Tone)>| {
        let mut text = String::new();
        for (index, ((value, tone), (_, size))) in cells.iter().zip(&shown).enumerate() {
            let value = fit(value, *size);
            text += &look.paint(*tone, &value);
            if index + 1 < shown.len() {
                text += &" ".repeat(size - width(&value) + GAP);
            }
        }
        result += text.trim_end();
        result.push('\n');
    };
    line(
        shown
            .iter()
            .map(|(index, _)| (columns[*index].title, Tone::Quiet))
            .collect(),
    );
    for row in rows {
        line(
            shown
                .iter()
                .map(|(index, _)| {
                    row.get(*index)
                        .map_or(("", Tone::Plain), |cell| (cell.text.as_str(), cell.tone))
                })
                .collect(),
        );
    }
    result
}

/// The columns to show, with their widths.
fn layout(limit: Option<usize>, columns: &[Column], rows: &[Vec<Cell>]) -> Vec<(usize, usize)> {
    let mut shown: Vec<(usize, usize)> = (0..columns.len())
        .map(|index| {
            let cells = rows.iter().filter_map(|row| row.get(index));
            let widest = cells.map(|cell| width(&cell.text)).max().unwrap_or(0);
            (index, widest.max(width(columns[index].title)))
        })
        .collect();
    let Some(limit) = limit else { return shown };
    loop {
        let total: usize =
            shown.iter().map(|(_, size)| size).sum::<usize>() + GAP * (shown.len().max(1) - 1);
        let Some(mut excess) = total.checked_sub(limit).filter(|excess| *excess > 0) else {
            return shown;
        };
        let spare: usize = shown
            .iter()
            .filter(|(index, _)| columns[*index].flexible)
            .map(|(_, size)| size.saturating_sub(MIN_FLEXIBLE))
            .sum();
        let last = shown
            .iter()
            .map(|(index, _)| columns[*index].optional)
            .max()
            .unwrap_or(0);
        if spare < excess && last > 0 {
            shown.retain(|(index, _)| columns[*index].optional != last);
            continue;
        }
        while excess > 0 {
            let widest = shown
                .iter_mut()
                .filter(|(index, size)| columns[*index].flexible && *size > MIN_FLEXIBLE)
                .max_by_key(|(_, size)| *size);
            let Some((_, size)) = widest else { break };
            *size -= 1;
            excess -= 1;
        }
        return shown;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::tz::TimeZone;

    fn draw(width: Option<usize>) -> String {
        let look = Look {
            color: false,
            shades: false,
            width,
            now: 0,
            zone: TimeZone::UTC,
        };
        let columns = [
            column("AGENT"),
            column("ACTIVITY").flexible(),
            column("FOLDER").flexible().optional(1),
        ];
        let rows = [vec![
            "reviewer@build-box".into(),
            "Checking the parser for silly mistakes".into(),
            "/home/user/project".into(),
        ]];
        table(&look, &columns, &rows)
    }

    #[test]
    fn everything_is_shown_when_there_is_room_or_no_terminal() {
        for text in [draw(None), draw(Some(100))] {
            assert!(text.contains("silly mistakes") && text.contains("/home/user/project"));
        }
    }

    #[test]
    fn narrow_terminals_lose_detail_but_never_names() {
        for limit in 32..80 {
            let text = draw(Some(limit));
            assert!(text.lines().all(|l| width(l) <= limit), "{limit}: {text}");
            assert!(text.contains("reviewer@build-box"));
        }
        assert!(!draw(Some(40)).contains("FOLDER"));
        assert!(draw(Some(5)).contains("reviewer@build-box"));
    }
}
