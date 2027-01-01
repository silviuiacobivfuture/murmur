//! What is said about a file, where something is in a text, and the names of new files.

use std::ops::Range;

use murmur_view::{Content, View};

use crate::text;

/// More places than this are not counted.
pub const MOST_HITS: usize = 10_000;

/// Endings of what a player opens. None of them can be run.
const SOUNDS: [&str; 8] = ["mp3", "m4a", "m4b", "ogg", "oga", "opus", "wav", "flac"];
const VIDEOS: [&str; 6] = ["mp4", "m4v", "mov", "webm", "mkv", "ogv"];

fn ending(name: &str) -> String {
    let (start, end) = name.rsplit_once('.').unwrap_or((name, ""));
    match start.is_empty() {
        true => String::new(),
        false => end.to_lowercase(),
    }
}

/// Whether it is a sound (`false`) or a video (`true`), by its name.
pub fn played(name: &str) -> Option<bool> {
    let end = ending(name);
    let is_video = VIDEOS.contains(&end.as_str());
    (is_video || SOUNDS.contains(&end.as_str())).then_some(is_video)
}

pub fn is_jpeg(name: &str) -> bool {
    matches!(ending(name).as_str(), "jpg" | "jpeg")
}

pub fn kind_of(view: &View) -> String {
    match &view.content {
        Content::Picture => "Picture",
        Content::Pdf { .. } => "PDF",
        Content::Markdown { .. } => "Markdown",
        Content::Code { language, .. } => return format!("Code, {language}"),
        Content::Text { .. } => "Text",
        Content::Table { .. } => "Table",
        Content::Office { format, .. } => match format.as_str() {
            "docx" => "Text of a Word file",
            "xlsx" => "Text of an Excel file",
            "pptx" => "Text of a PowerPoint file",
            "ods" => "Text of a spreadsheet",
            "odp" => "Text of a presentation",
            _ => "Text of a document",
        },
        Content::Sound => "Sound",
        Content::Video => "Video",
        Content::Other => "File",
    }
    .into()
}

pub fn much_of(view: &View) -> Option<String> {
    match &view.content {
        Content::Pdf { pages } => Some(text::plural(pages.len() as u64, "page", "pages")),
        Content::Table { rows, .. } => Some(text::plural(rows.len() as u64, "row", "rows")),
        _ => None,
    }
}

/// The name of the new file. The one that was changed keeps its own.
pub fn changed_name(name: &str, ending: Option<&str>, page: Option<usize>) -> String {
    let name = if name.is_empty() { "file" } else { name };
    let (start, end) = match name.rfind('.') {
        Some(at) if at > 0 && (1..=10).contains(&name[at + 1..].chars().count()) => {
            name.split_at(at)
        }
        _ => (name, ""),
    };
    let (before, count) = changed_before(start).map_or((start, None), |(before, count)| {
        (before, Some(count.saturating_add(1)))
    });
    let page = page.map_or(String::new(), |page| format!(" page {page}"));
    let count = count.map_or(String::new(), |count| format!(" {count}"));
    format!("{before}{page} changed{count}{}", ending.unwrap_or(end))
}

/// What is before " changed" or " changed 3", and that number.
fn changed_before(start: &str) -> Option<(&str, u32)> {
    if let Some(before) = start.strip_suffix(" changed") {
        return Some((before, 1));
    }
    let (rest, count) = start.rsplit_once(' ')?;
    let is_number = !count.is_empty() && count.bytes().all(|byte| byte.is_ascii_digit());
    let before = rest.strip_suffix(" changed").filter(|_| is_number)?;
    Some((before, count.parse().ok()?))
}

/// A name that somebody else chose, as the name of a file in a folder of this machine.
pub fn for_disk(name: &str) -> String {
    let is_bad = |letter: char| letter.is_control() || r#"/\:*?"<>|"#.contains(letter);
    let name = text::clean(name);
    let name: String = name
        .chars()
        .map(|letter| if is_bad(letter) { '_' } else { letter })
        .collect();
    let name = name.trim_matches([' ', '.']);
    // Folders take 255 bytes, and a number may come after it.
    let (start, end) = match name.rfind('.') {
        Some(at) if name.len() - at <= 12 => name.split_at(at),
        _ => (name, ""),
    };
    let mut until = start.len().min(200);
    while !start.is_char_boundary(until) {
        until -= 1;
    }
    match &start[..until] {
        "" => format!("file{end}"),
        start => format!("{start}{end}"),
    }
}

/// Where the words are in a text, in bytes. Some letters change their length, and then
/// it has to be written in the same way.
pub fn hits_in(text: &str, words: &str) -> Vec<Range<usize>> {
    if words.is_empty() {
        return Vec::new();
    }
    let lower = text.to_lowercase();
    let find = |text: &str, words: &str| {
        let found = text.match_indices(words).take(MOST_HITS);
        found.map(|(at, found)| at..at + found.len()).collect()
    };
    let small = words.to_lowercase();
    let hits: Vec<Range<usize>> = match lower.len() == text.len() {
        true => find(&lower, &small),
        false => find(text, words),
    };
    let fits =
        |hit: &Range<usize>| text.is_char_boundary(hit.start) && text.is_char_boundary(hit.end);
    hits.into_iter().filter(fits).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_gets_a_name_of_its_own() {
        for (name, ending, page, expected) in [
            ("plan.md", None, None, "plan changed.md"),
            ("plan changed.md", None, None, "plan changed 2.md"),
            ("plan changed 9.md", None, None, "plan changed 10.md"),
            ("plan 9.md", None, None, "plan 9 changed.md"),
            (
                "manual.pdf",
                Some(".png"),
                Some(4),
                "manual page 4 changed.png",
            ),
            (".bashrc", None, None, ".bashrc changed"),
            ("Makefile", None, None, "Makefile changed"),
            ("a.webp", Some(".png"), None, "a changed.png"),
            ("", None, None, "file changed"),
        ] {
            assert_eq!(changed_name(name, ending, page), expected);
        }
    }

    #[test]
    fn a_name_never_leads_out_of_its_folder() {
        assert_eq!(for_disk("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(for_disk("a\u{202e}b\n.txt"), "ab_.txt");
        assert_eq!(for_disk(" .. "), "file");
        let long = for_disk(&format!("{}.png", "ü".repeat(300)));
        assert!(long.len() < 210 && long.ends_with("ü.png"));
    }

    #[test]
    fn words_are_found_in_any_case() {
        assert_eq!(hits_in("The Price, the price", "pRICE"), [4..9, 15..20]);
        assert!(hits_in("abc", "").is_empty());
        // The small form of this letter is longer.
        assert_eq!(hits_in("İ price PRICE", "price"), vec![3..8; 1]);
        assert_eq!(hits_in(&"a".repeat(20_000), "a").len(), MOST_HITS);
    }

    #[test]
    fn only_sounds_and_videos_are_played() {
        assert_eq!(played("a.MP3"), Some(false));
        assert_eq!(played("a.mp4"), Some(true));
        for name in ["a.desktop", "mp3", ".mp3", "a.mp3.exe"] {
            assert_eq!(played(name), None);
        }
    }
}
