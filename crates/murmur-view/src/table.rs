//! Tables in text files, with `,`, `;` or a tab between the cells.

use crate::limits::{MAX_COLUMNS, MAX_ROWS};

pub(crate) struct Table {
    pub separator: char,
    pub rows: Vec<Vec<String>>,
    /// There are more rows or cells.
    pub cut: bool,
    /// Writing the rows gives the same table, though maybe with other quotes.
    pub exact: bool,
}

/// The separator that is most often in the first line, outside quotes.
fn separator(name: &str, text: &str) -> char {
    if name.to_ascii_lowercase().ends_with(".tsv") {
        return '\t';
    }
    let mut counts = [(',', 0), (';', 0), ('\t', 0)];
    let mut is_quoted = false;
    for c in text.chars() {
        match c {
            '"' => is_quoted = !is_quoted,
            '\n' if !is_quoted => break,
            c if !is_quoted => {
                for (separator, count) in &mut counts {
                    *count += usize::from(*separator == c);
                }
            }
            _ => {}
        }
    }
    let mut best = counts[0];
    for count in counts {
        if count.1 > best.1 {
            best = count;
        }
    }
    best.0
}

/// Reads any text. Quotes that are wrong are signs like others, and never lose a cell.
pub(crate) fn read(name: &str, text: &str) -> Table {
    let separator = separator(name, text);
    let mut table = Table {
        separator,
        rows: Vec::new(),
        cut: false,
        exact: true,
    };
    let (mut row, mut cell): (Vec<String>, String) = Default::default();
    let (mut is_quoted, mut was_quoted) = (false, false);
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        if is_quoted {
            match c {
                '"' if rest.next_if_eq(&'"').is_some() => cell.push('"'),
                '"' => (is_quoted, was_quoted) = (false, true),
                c => cell.push(c),
            }
            continue;
        }
        let ends_row = c == '\n' || (c == '\r' && rest.peek() == Some(&'\n'));
        if c == '"' && cell.is_empty() && !was_quoted {
            is_quoted = true;
        } else if c == separator || ends_row {
            table.keep(&mut row, std::mem::take(&mut cell));
            was_quoted = false;
            if ends_row {
                rest.next_if(|next| c == '\r' && *next == '\n');
                table.rows.push(std::mem::take(&mut row));
                if table.rows.len() == MAX_ROWS && rest.peek().is_some() {
                    table.cut = true;
                    break;
                }
            }
        } else {
            table.exact &= !was_quoted;
            cell.push(c);
        }
    }
    table.exact &= !is_quoted;
    // The last line has no end.
    if !cell.is_empty() || was_quoted || !row.is_empty() {
        table.keep(&mut row, cell);
        table.rows.push(row);
    }
    table.exact &= !table.cut;
    table
}

impl Table {
    fn keep(&mut self, row: &mut Vec<String>, cell: String) {
        match row.len() < MAX_COLUMNS {
            true => row.push(cell),
            false => self.cut = true,
        }
    }
}

/// The text of a table. Only cells that need quotes get them.
pub fn write(separator: char, rows: &[Vec<String>]) -> String {
    let mut text = String::new();
    for row in rows {
        for (index, cell) in row.iter().enumerate() {
            if index > 0 {
                text.push(separator);
            }
            let needs = |c: char| c == separator || matches!(c, '"' | '\n' | '\r');
            if cell.contains(needs) {
                text.push('"');
                text.push_str(&cell.replace('"', "\"\""));
                text.push('"');
            } else {
                text.push_str(cell);
            }
        }
        text.push('\n');
    }
    text
}
