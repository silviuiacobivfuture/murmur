//! Files that are pasted while the Human writes.

use std::path::PathBuf;

use eframe::egui::{Event, Ui};

use super::talk::Draft;

/// Files that were copied in a file manager arrive as their paths. They are attached.
pub fn files(ui: &Ui, draft: &mut Draft) {
    if draft.edit.is_some() || draft.sending {
        return;
    }
    ui.input_mut(|input| {
        input.events.retain(|event| {
            let Event::Paste(text) = event else {
                return true;
            };
            let files = pasted_files(text);
            for file in &files {
                if !draft.files.contains(file) {
                    draft.files.push(file.clone());
                }
            }
            files.is_empty()
        });
    });
}

/// The files that a pasted text names, if it names nothing else.
fn pasted_files(text: &str) -> Vec<PathBuf> {
    const MOST: usize = 50;
    let lines: Vec<_> = text.lines().filter(|line| !line.is_empty()).collect();
    if lines.is_empty() || lines.len() > MOST {
        return Vec::new();
    }
    let file = |line: &&str| {
        // A path alone can be meant as text, so only an address names a file.
        let path = PathBuf::from(unescaped(line.trim().strip_prefix("file://")?)?);
        (path.is_absolute() && path.is_file()).then_some(path)
    };
    let files: Option<Vec<_>> = lines.iter().map(file).collect();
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

    #[test]
    fn copied_files_are_attached_and_other_texts_are_not() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a b.txt");
        std::fs::write(&file, "x").unwrap();
        let address = format!("file://{}", file.display()).replace(' ', "%20");
        assert_eq!(
            pasted_files(&format!("{address}\r\n")),
            std::slice::from_ref(&file)
        );
        assert!(pasted_files(&format!("{address}\nand more")).is_empty());
        assert!(pasted_files(&file.display().to_string()).is_empty());
        assert!(pasted_files("file:///no/such/file%2").is_empty());
        assert!(pasted_files("").is_empty());
    }
}
