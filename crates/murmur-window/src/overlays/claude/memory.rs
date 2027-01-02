//! The files with instructions that the Claude Code of an agent reads at its start, such as
//! `CLAUDE.md`. What somebody typed is never lost: it stays until it is saved, also when the
//! sheet closes. The page has the same in `parts/memory.js`.

use eframe::egui::{Id, Ui};
use murmur_proto::{
    ClaudeChange, ClaudeParts, DriveAsk, MAX_MEMORY, MEMORY_NOTE, MemoryFile, MemoryInfo, Secret,
};

use super::{ClaudeSheet, question::ends};
use crate::{
    app::App,
    driving::Parting,
    icons,
    kit::{self, Button, lines_field},
    text::{clean, one_line, size},
    theme::{self, Tone},
};

const OUTDATED: &str = "parts.outdated";
const KEPT: &str = "This is your text from before. It is not saved yet.";

pub(super) struct Writing {
    file: MemoryFile,
    typed: String,
    /// What is in the file, its mark and its place. `None` until its machine said it.
    there: Option<(String, Option<String>, String)>,
    /// The mark of the file that the text was begun with.
    seen: Option<String>,
    /// Somebody changed the file after that.
    is_new: bool,
    is_kept: bool,
}

impl Writing {
    pub(super) fn title(&self) -> String {
        self.file.title().into()
    }

    pub(super) fn fill(&mut self, text: String, mark: Option<String>, path: String) {
        if self.there.is_none() && !self.is_kept {
            self.typed = plain(&text);
            self.seen.clone_from(&mark);
        }
        self.is_new |= self.seen != mark;
        self.there = Some((text, mark, path));
    }

    fn is_changed(&self) -> bool {
        let there = self.there.as_ref();
        there.is_some_and(|(text, ..)| plain(text) != self.typed)
    }

    fn change(&self) -> Option<ClaudeChange> {
        let (_, mark, _) = self.there.as_ref()?;
        Some(ClaudeChange::PutMemory {
            file: self.file,
            text: Secret(self.typed.clone()),
            over: mark.clone(),
        })
    }
}

/// The machine keeps the ends of lines that the file has.
fn plain(text: &str) -> String {
    text.replace("\r\n", "\n")
}

impl ClaudeSheet {
    pub(super) fn files(&mut self, ui: &mut Ui, found: &ClaudeParts, blocked: Option<&str>) {
        kit::note(ui, MEMORY_NOTE);
        if found.memory.is_empty() {
            kit::note(
                ui,
                "An older murmur runs there. Update it to see these files.",
            );
        }
        for one in &found.memory {
            let pressed = kit::well(ui, |ui| row(ui, one, blocked));
            if pressed {
                self.done.clear();
                self.failure = None;
                self.writing = Some(Box::new(Writing {
                    file: one.file,
                    typed: String::new(),
                    there: None,
                    seen: None,
                    is_new: false,
                    is_kept: false,
                }));
            }
        }
    }

    fn read(&mut self, app: &mut App, file: MemoryFile) {
        let agent = self.seat.who.clone();
        self.send(app, Parting::Look, DriveAsk::Memory { agent, file });
    }

    pub(super) fn write(&mut self, app: &mut App, ui: &mut Ui, blocked: Option<&str>) {
        let Some(mut writing) = self.writing.take() else {
            return;
        };
        let key = (self.seat.who.clone(), writing.file);
        if writing.there.is_none() {
            let kept = app.driving.texts.get(&key).filter(|_| !writing.is_kept);
            if let Some((typed, seen)) = kept {
                (writing.typed, writing.seen) = (typed.clone(), seen.clone());
                writing.is_kept = true;
            }
            if self.asked.is_none() && self.failure.is_none() && blocked.is_none() {
                self.read(app, writing.file);
            }
        }
        let Some((_, mark, path)) = &writing.there else {
            if self.asked.is_some() {
                kit::loading(ui, "Asking its machine");
            }
            if self.failure.is_some() && ui.add(Button::new("Try again").small()).clicked() {
                self.failure = None;
            }
            if !ui.add(Button::new("Back")).clicked() {
                self.writing = Some(writing);
            }
            return;
        };
        kit::note(ui, writing.file.about());
        kit::details(ui, one_line(path, 400));
        if mark.is_none() {
            kit::note(
                ui,
                "There is no such file yet. It is made when you save it.",
            );
        }
        if writing.is_kept {
            kit::sign(ui, icons::CLOCK, KEPT, Tone::Plain);
        }
        lines_field(ui, field(), writing.file.title(), &mut writing.typed, 14);
        let is_changed = writing.is_changed();
        match is_changed {
            true => drop(
                app.driving
                    .texts
                    .insert(key.clone(), (writing.typed.clone(), writing.seen.clone())),
            ),
            false => drop(app.driving.texts.remove(&key)),
        }
        let is_old = |failure: &murmur_proto::Failure| failure.code == OUTDATED;
        if self.failure.as_ref().is_some_and(is_old) {
            let show = Button::new("Show what is there now")
                .icon(icons::EYE)
                .small();
            if ui.add(show.blocked(blocked)).clicked() {
                self.read(app, writing.file);
            }
        }
        if writing.is_new {
            let words = "This is in the file now. Put what you need of it into your text. Your \
                         text takes its place when you save.";
            kit::sign(ui, icons::WARNING, words, Tone::Warn);
            let there = writing.there.as_ref().map(|(text, ..)| clean(text));
            kit::command(ui, &there.unwrap_or_default());
        }
        if is_changed {
            let away = Button::new("Throw away my changes")
                .icon(icons::TRASH)
                .small();
            if ui.add(away).clicked() {
                let there = writing.there.as_ref();
                writing.typed = there.map(|(text, ..)| plain(text)).unwrap_or_default();
                writing.seen = there.and_then(|(_, mark, _)| mark.clone());
                (writing.is_kept, writing.is_new) = (false, false);
            }
        }
        let why = match () {
            () if !is_changed => Some("Nothing changed yet"),
            () if writing.typed.len() > MAX_MEMORY => Some("It is longer than 256 kilobytes"),
            () => None,
        };
        match ends(ui, "Go on", false, blocked.or(why)) {
            Some(true) => {
                if let Some(change) = writing.change() {
                    self.change(app, change, false, "");
                }
            }
            Some(false) => {
                self.failure = None;
                return;
            }
            None => {}
        }
        self.writing = Some(writing);
    }
}

fn field() -> Id {
    Id::unique("claude-memory")
}

/// Returns whether to open it.
fn row(ui: &mut Ui, one: &MemoryInfo, blocked: Option<&str>) -> bool {
    ui.spacing_mut().item_spacing.y = 6.0;
    let title = one.file.title();
    kit::text(ui, title, theme::medium(theme::BODY), None);
    kit::note(ui, one.file.about());
    kit::details(ui, one_line(&one.path, 400));
    let (word, label) = match one.bytes {
        Some(bytes) => (size(bytes), "Open"),
        None => ("There is no such file".into(), "Write it"),
    };
    kit::note(ui, word);
    let said = format!("{label}: {title}");
    let button = Button::new(label).icon(icons::PENCIL_SIMPLE).small();
    ui.add(button.named(&said).blocked(blocked)).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn writing() -> Writing {
        Writing {
            file: MemoryFile::Project,
            typed: String::new(),
            there: None,
            seen: None,
            is_new: false,
            is_kept: false,
        }
    }

    #[test]
    fn a_newer_text_never_takes_the_place_of_what_is_typed() {
        let mut one = writing();
        one.fill("a\r\nb".into(), Some("m1".into()), "/w".into());
        assert!(!one.is_changed());
        one.typed = "mine".into();
        one.fill("theirs".into(), Some("m2".into()), "/w".into());
        assert_eq!(one.typed, "mine");
        assert!(one.is_new);
        let change = one.change();
        assert!(
            matches!(change, Some(ClaudeChange::PutMemory { over: Some(mark), .. }) if mark == "m2")
        );
    }

    /// Else it would replace what somebody wrote while the sheet was closed.
    #[test]
    fn a_kept_text_says_if_the_file_is_another_one_now() {
        for (mark, is_new) in [("m1", false), ("m2", true)] {
            let mut one = writing();
            (one.typed, one.seen, one.is_kept) = ("mine".into(), Some("m1".into()), true);
            one.fill("theirs".into(), Some(mark.into()), "/w".into());
            assert_eq!((one.typed.as_str(), one.is_new), ("mine", is_new));
        }
    }

    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../../murmur-web/page/parts/memory.js");
        let window = include_str!("memory.rs").split("#[cfg(test)]").next();
        for file in MemoryFile::ALL {
            assert!(page.contains(file.title()) && page.contains(file.about()));
        }
        assert!(page.contains(MEMORY_NOTE) && page.contains(KEPT));
        for words in [
            "There is no such file yet. It is made when you save it.",
            "Show what is there now",
            "Throw away my changes",
            "Nothing changed yet",
            "It is longer than 256 kilobytes",
            "Write it",
        ] {
            assert!(
                page.contains(words) && window.unwrap_or_default().contains(words),
                "{words}"
            );
        }
    }
}
