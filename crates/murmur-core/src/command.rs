//! Shows a command to the Human as what it is. Nothing in it may hide from them.

use crate::is_hidden;

/// Of a command that somebody asks for, in characters.
const MAX: usize = 4000;
/// More spaces than this can push the rest out of sight.
const GAP: usize = 4;

/// Why the Human cannot be asked about a command.
pub fn command_problem(command: &str) -> Option<&'static str> {
    let is_odd =
        |c: char| (c.is_control() && c != '\n' && c != '\t') || is_hidden(c) || is_blank(c);
    match command {
        _ if command.trim().is_empty() => Some("it is empty"),
        _ if command.chars().count() > MAX => Some("it is too long"),
        _ if command.contains(is_odd) => Some("it has characters that nobody can see"),
        _ => None,
    }
}

/// Looks like a space or like nothing, and is no plain space.
fn is_blank(c: char) -> bool {
    (c.is_whitespace() && !matches!(c, ' ' | '\n' | '\t'))
        || matches!(c, '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{2800}'
            | '\u{180b}'..='\u{180f}' | '\u{200c}' | '\u{200d}' | '\u{3164}' | '\u{ffa0}'
            | '\u{fe00}'..='\u{fe0f}' | '\u{fff0}'..='\u{fff8}')
}

/// A command in one line: `⏎` stands for a new line, `⇥` for a tab, and many spaces
/// are counted.
pub fn show_command(command: &str) -> String {
    let mut shown = String::new();
    let mut spaces = 0;
    let gap = |shown: &mut String, spaces: &mut usize| match std::mem::take(spaces) {
        count if count > GAP => *shown += &format!(" [{count} spaces] "),
        count => shown.extend(std::iter::repeat_n(' ', count)),
    };
    for c in command.chars() {
        if c == ' ' {
            spaces += 1;
            continue;
        }
        gap(&mut shown, &mut spaces);
        match c {
            '\n' => shown += " ⏎ ",
            '\t' => shown += " ⇥ ",
            c if c.is_control() || is_hidden(c) || is_blank(c) => {
                shown += &format!("[U+{:04X}]", u32::from(c));
            }
            c => shown.push(c),
        }
    }
    gap(&mut shown, &mut spaces);
    shown
}

/// What the Human could miss in it, one sentence each.
pub fn command_notes(command: &str) -> Vec<String> {
    let mut notes = Vec::new();
    let lines = command.lines().filter(|line| !line.trim().is_empty());
    let lines = lines.count();
    if lines > 1 {
        notes.push(format!("It has {lines} lines, and each can be a command."));
    }
    let mut odd: Vec<char> = command.chars().filter(|c| !c.is_ascii()).collect();
    odd.sort_unstable();
    odd.dedup();
    if !odd.is_empty() {
        let named = odd.iter().take(8);
        let named: Vec<_> = named
            .map(|c| format!("{c} (U+{:04X})", u32::from(*c)))
            .collect();
        let more = if odd.len() > 8 { " and more" } else { "" };
        notes.push(format!(
            "It has characters that can look like others: {}{more}.",
            named.join(", ")
        ));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_nobody_can_see_is_refused() {
        for bad in [
            "",
            " \n",
            "ls\r",
            "ls \u{1b}[2K",
            "echo \u{202e}abc",
            "ls\u{200b}",
            "a\u{200d}b",
            "a\u{a0}b",
            "a\u{3164}b",
            "a\0",
        ] {
            assert!(command_problem(bad).is_some(), "{bad:?}");
        }
        assert!(command_problem(&"a".repeat(MAX + 1)).is_some());
        for good in ["ls", "cd /tmp\n\tls -l", "echo 'știri'", "a    b"] {
            assert_eq!(command_problem(good), None, "{good:?}");
        }
    }

    #[test]
    fn a_command_is_shown_in_one_line_with_everything_in_it() {
        assert_eq!(show_command("ls -l"), "ls -l");
        assert_eq!(show_command("ls\nrm x"), "ls ⏎ rm x");
        let far = format!("ls{}; rm x", " ".repeat(300));
        assert_eq!(show_command(&far), "ls [300 spaces] ; rm x");
        assert_eq!(show_command("a\u{200b}\u{1b}b"), "a[U+200B][U+001B]b");
        // One that forges the sign for a new line is told apart by its note.
        assert_eq!(command_notes("ls\n\nrm x").len(), 1);
        assert!(command_notes("echo ⏎")[0].contains("U+23CE"));
        assert!(command_notes("cаt x")[0].contains("U+0430"));
        assert!(command_notes("ls -l").is_empty());
    }
}
