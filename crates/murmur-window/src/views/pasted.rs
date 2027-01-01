//! What is pasted into a message: texts go into the field, and files, pictures and very
//! long texts are attached.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::Duration,
};

use eframe::egui::{Event, Id, Key, Ui};

use super::talk::{Draft, Note};
use crate::{Copied, app::App, given::Pasted};

/// More letters than this are hard to read in a field.
const LONG: usize = 20_000;
/// More than this does not fit into a message, or makes the field slow.
pub const MOST: usize = 200_000;
/// How long the program that has the clipboard may take.
const PATIENCE: Duration = Duration::from_millis(600);

/// The keys since none was down, to notice a paste that the toolkit found nothing for. It
/// says nothing then, but the key still comes up.
#[derive(Clone, Copy, Default)]
struct Keys {
    /// The one for commands was down, which can come up first.
    is_command: bool,
    /// The one that pastes went down for something else.
    is_other: bool,
    is_done: bool,
}

/// Takes what was pasted out of the input, unless it is a text for the field.
pub fn take(app: &App, ui: &Ui, draft: &mut Draft) {
    let id = Id::unique("pasting keys");
    let mut keys: Keys = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    let mut given = Vec::new();
    let is_fixed = draft.edit.is_some() || draft.sending;
    let copied = app.options.copied;
    ui.input_mut(|input| {
        keys.is_command |= input.modifiers.command_only();
        input.events.retain(|event| match event {
            Event::Paste(text) => {
                keys.is_done = true;
                let what = attached(text, copied).filter(|_| !is_fixed);
                let is_text = what.is_none();
                given.extend(what);
                is_text
            }
            Event::PasteImage(picture) => {
                keys.is_done = true;
                given.push(What::Made(Pasted::Picture(picture.clone())));
                false
            }
            Event::Key {
                key: Key::V,
                pressed,
                modifiers,
                ..
            } => {
                let is_paste = keys.is_command && !modifiers.alt && !modifiers.shift;
                if *pressed {
                    keys.is_other = true;
                } else {
                    if is_paste && !keys.is_other && !keys.is_done {
                        given.push(ask(copied).unwrap_or(What::Nothing));
                    }
                    keys = Keys::default();
                }
                true
            }
            _ => true,
        });
    });
    ui.data_mut(|data| data.insert_temp(id, keys));
    for what in given {
        if is_fixed {
            draft.note = Some(Note::Fixed);
            continue;
        }
        match what {
            What::Files(files) => draft.add(files),
            What::Made(pasted) => {
                let is_long = matches!(&pasted, Pasted::Text(text) if text.chars().count() <= MOST);
                let is_text = matches!(pasted, Pasted::Text(_));
                let path = app.given.keep(ui.ctx(), pasted);
                draft.add([path.clone()]);
                if is_text && draft.files.contains(&path) {
                    draft.note = Some(Note::Long(is_long.then_some(path)));
                }
            }
            What::Nothing => draft.note = Some(Note::Nothing),
        }
    }
}

enum What {
    Files(Vec<PathBuf>),
    Made(Pasted),
    Nothing,
}

/// What a pasted text stands for, if it is not meant as one.
fn attached(text: &str, copied: fn() -> Copied) -> Option<What> {
    let files = named(text);
    if !files.is_empty() {
        return Some(What::Files(files));
    }
    // File managers add the names or paths of copied files as a text. Elsewhere that is a
    // path alone, which can be meant as a text, so only the clipboard knows.
    let is_short = text.len() < LONG;
    let only_names = cfg!(any(target_os = "macos", windows)) && is_short;
    if only_names || (is_short && are_paths(text)) {
        let files = ask(copied).filter(|what| matches!(what, What::Files(_)));
        if files.is_some() {
            return files;
        }
    }
    (text.len() > LONG && text.chars().count() > LONG)
        .then(|| What::Made(Pasted::Text(text.to_owned())))
}

/// Reads the clipboard itself. The program that has it can hang.
fn ask(copied: fn() -> Copied) -> Option<What> {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || send.send(copied()));
    match receive.recv_timeout(PATIENCE).ok()? {
        Copied::Files(files) if !files.is_empty() => Some(What::Files(files)),
        Copied::Picture(png) => Some(What::Made(Pasted::Png(Arc::new(png)))),
        _ => None,
    }
}

fn are_paths(text: &str) -> bool {
    let mut lines = text.lines().filter(|line| !line.is_empty()).peekable();
    lines.peek().is_some() && lines.all(|line| Path::new(line.trim()).is_absolute())
}

/// The files that a pasted text gives the addresses of, if it has nothing else.
fn named(text: &str) -> Vec<PathBuf> {
    let file = |line: &str| {
        let path = PathBuf::from(unescaped(line.trim().strip_prefix("file://")?)?);
        (path.is_absolute() && path.exists()).then_some(path)
    };
    let lines = text.lines().filter(|line| !line.is_empty());
    let files: Option<Vec<_>> = lines.map(file).collect();
    files.unwrap_or_default()
}

/// Turns `%20` and the like into what they stand for.
fn unescaped(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let digits = [rest.next()?, rest.next()?];
        let digits = std::str::from_utf8(&digits).ok()?;
        bytes.push(u8::from_str_radix(digits, 16).ok()?);
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(text: &str, copied: fn() -> Copied) -> Vec<PathBuf> {
        match attached(text, copied) {
            Some(What::Files(files)) => files,
            _ => Vec::new(),
        }
    }

    #[test]
    fn copied_files_are_attached_and_other_texts_are_not() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a b.txt");
        std::fs::write(&file, "x").unwrap();
        let none: fn() -> Copied = || Copied::Nothing;
        if cfg!(unix) {
            let address = format!("file://{}", file.display()).replace(' ', "%20");
            assert_eq!(
                files(&format!("{address}\r\n"), none),
                std::slice::from_ref(&file)
            );
            assert!(files(&format!("{address}\nand more"), none).is_empty());
        }
        assert!(files("file:///no/such/file%2", none).is_empty());
        assert!(files("", none).is_empty());
        // A path is a text, unless the clipboard has the file as well.
        let path = file.display().to_string();
        assert!(files(&path, none).is_empty());
        let both: fn() -> Copied = || Copied::Files(vec!["/from/clipboard".into()]);
        assert_eq!(files(&path, both), [PathBuf::from("/from/clipboard")]);
    }

    #[test]
    fn only_a_very_long_text_becomes_a_file() {
        let none: fn() -> Copied = || Copied::Nothing;
        assert!(attached(&"ü".repeat(LONG), none).is_none());
        let long = attached(&"ü".repeat(LONG + 1), none);
        assert!(matches!(long, Some(What::Made(Pasted::Text(_)))));
    }
}
