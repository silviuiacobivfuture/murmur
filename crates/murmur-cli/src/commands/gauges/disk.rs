//! What fills a disk, as text.

use std::cmp::Reverse;

use murmur_proto::{Found, Measure, Part, Progress};

use super::{bar, percent, share, sizes};
use crate::{
    look::{Look, Tone},
    text::{bytes, clean, count},
};

/// Shown at the top, and below each of those.
const PARTS: usize = 10;
const INNER: usize = 3;

pub fn progress(running: &Progress) -> String {
    let found = format!("{} in {} files", bytes(running.size), running.files);
    let place = clean(&running.place);
    match running.of {
        Some(all) => {
            // Other programs write while the scan runs.
            let share = share(running.size, all).min(990);
            format!("Scan of {place}: {}, {found}", percent(share))
        }
        None => format!("Scan of {place}: {found}"),
    }
}

pub fn view(look: &Look, found: &Found) -> String {
    let whole = &found.part;
    let mut text = look.heading(&format!("What fills {}", clean(&found.place)));
    let when = look.time(found.at);
    text += "\n";
    text += &match found.used {
        Some(used) => format!(
            "Found {}, at {when}. {} files.\n\n",
            sizes(whole.size, used),
            whole.files
        ),
        None => format!(
            "Found {}, at {when}. {} files.\n\n",
            bytes(whole.size),
            whole.files
        ),
    };
    let all = found.used.unwrap_or(0).max(whole.size);
    let line = |name: &str, size: u64, by: usize| {
        let share = share(size, all);
        let bar = bar(look, share, Tone::Title);
        let space = " ".repeat(by * 2);
        format!(
            "{bar} {:>6} {:>9}  {space}{name}\n",
            percent(share),
            bytes(size)
        )
    };
    for part in whole.parts.iter().take(PARTS) {
        text += &line(&look.paint(Tone::Strong, &named(part)), part.size, 0);
        for inner in part.parts.iter().take(INNER) {
            text += &line(&named(inner), inner.size, 1);
        }
    }
    let shown: u64 = whole.parts.iter().take(PARTS).map(|part| part.size).sum();
    text += &line("everything smaller", whole.size.saturating_sub(shown), 0);
    if let Some(rest) = found.rest(whole.size) {
        text += &line("not found by murmur", rest, 0);
        text += &look.hint(
            "That is in folders that murmur cannot read, in snapshots, or used by the system.",
        );
        text += "\n";
    }
    if !found.groups.is_empty() {
        text += &format!("\n{}\n", look.heading("Things that you may know"));
        let mut groups: Vec<_> = found.groups.iter().collect();
        groups.sort_by_key(|group| Reverse(group.size));
        for group in groups {
            let places = count(
                usize::try_from(group.count).unwrap_or(usize::MAX),
                "folder",
                "folders",
            );
            let name = format!("{} ({places})", group.kind.words());
            text += &line(&name, group.size, 0);
        }
    }
    if found.unreadable > 0 {
        let folders = count(
            usize::try_from(found.unreadable).unwrap_or(usize::MAX),
            "folder",
            "folders",
        );
        text += &format!("\nmurmur cannot read {folders}, for example:\n");
        for place in found.unreadable_places.iter().take(5) {
            text += &format!("  {}\n", clean(place));
        }
    }
    if found.measure == Measure::Length {
        text += &look.hint(
            "\nThese are lengths of files. Compressed files and files with several names \
             take less space.",
        );
    }
    text.trim_end().to_owned()
}

fn named(part: &Part) -> String {
    let name = clean(&part.name);
    match (part.unreadable, part.kind) {
        (true, _) => format!("{name} (not readable)"),
        (_, Some(kind)) => format!("{name} ({})", kind.words()),
        _ => name,
    }
}
