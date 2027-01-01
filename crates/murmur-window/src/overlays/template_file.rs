//! A template from a file: all that is in it, before the Human keeps it. And a template
//! as a file, to give it to somebody.

use std::{
    fs::File,
    io::{Error, ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, channel},
};

use eframe::egui::{self, Ui};
use murmur_proto::{Failure, MAX_TEMPLATE, Request, RoomAsk, Template, TemplateFrom};

use super::Next;
use crate::{
    app::App,
    kit::{self, Answer, Ask, Asking},
    manage::Manage,
    text,
};

/// So many files with the same name, and then something else is wrong.
const MAX_SAME: usize = 99;

type Found = Result<Template, Failure>;

pub struct TemplateFile {
    /// Read on another thread, because a disk or network can be slow.
    reading: Receiver<Found>,
    found: Option<Found>,
    asking: Asking,
}

impl TemplateFile {
    pub fn read(path: PathBuf, ctx: &egui::Context) -> Self {
        let (sender, reading) = channel();
        let ctx = ctx.clone();
        let started = std::thread::Builder::new().spawn(move || {
            // Fails only if the sheet was closed meanwhile.
            let _ = sender.send(read(&path));
            ctx.request_repaint();
        });
        Self {
            reading,
            found: started
                .err()
                .map(|error| Err(unusable("The file".into(), &error))),
            asking: Asking::default(),
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if let Ok(found) = self.reading.try_recv() {
            self.found = Some(found);
        }
        let template = match &self.found {
            Some(Ok(template)) => template,
            other => {
                let closed = super::title(ui, "Add a template from a file");
                match other {
                    Some(Err(failure)) => super::failure_lines(ui, failure),
                    _ => {
                        kit::note(ui, "Reading the file");
                    }
                }
                return if closed { Next::Close } else { Next::Stay };
            }
        };
        let name = &template.name;
        let known = app.loaded.templates().iter();
        let replaces = { known }.any(|one| !one.built_in && one.template.name == *name);
        let mut parts = vec![(
            "It is from a file:",
            vec![
                "Agents of a room that uses it follow these texts. Read all of them first.".into(),
            ],
        )];
        if replaces {
            let lost = format!("Your template {name} is lost. Rooms that began with it stay.");
            parts.push(("This is replaced:", vec![lost]));
        }
        for (title, lines) in template.parts() {
            let lines = lines.iter().map(|line| text::clean(line)).collect();
            parts.push((title, lines));
        }
        let lines: Vec<Vec<&str>> = parts
            .iter()
            .map(|(_, lines)| lines.iter().map(String::as_str).collect())
            .collect();
        let effects: Vec<_> = parts
            .iter()
            .zip(&lines)
            .map(|((title, _), lines)| (*title, lines.as_slice()))
            .collect();
        let title = match replaces {
            true => format!("Replace your template {name}?"),
            false => format!("Save the template {name}?"),
        };
        let ask = Ask {
            title: &title,
            effects: &effects,
            yes: if replaces { "Replace" } else { "Save" },
            is_danger: replaces,
            blocked: app.model.blocked(),
            ..Ask::default()
        };
        match ask.show(ui, &mut self.asking) {
            Some(Answer::Yes) => {
                let request = Request::Room(RoomAsk::SaveTemplate {
                    from: TemplateFrom::File(template.clone()),
                    replace: replaces,
                });
                app.act(Manage::SaveTemplate(name.clone()).into(), request);
                Next::Close
            }
            Some(_) => Next::Close,
            None => Next::Stay,
        }
    }
}

/// As `murmur` says it in a terminal.
fn unusable(what: String, error: &Error) -> Failure {
    Failure {
        code: "file.unusable".into(),
        message: format!("{what} cannot be used"),
        why: error.to_string(),
        fix: "check the path and its permissions".into(),
    }
}

/// A file that is no template, or a device that never ends, is not read to its end.
fn read(path: &Path) -> Found {
    let mut bytes = Vec::new();
    let file = File::open(path);
    file.and_then(|file| file.take(MAX_TEMPLATE as u64 + 1).read_to_end(&mut bytes))
        .map_err(|error| unusable(text::clean(&path.to_string_lossy()), &error))?;
    Template::from_file(&bytes).map_err(|error| Failure::from(&error))
}

/// Writes it where saved files go, beside what is there: nothing is overwritten.
pub fn save(app: &mut App, template: &Template) {
    let folder = app.save_folder();
    match write(&folder, template) {
        Ok(path) => {
            let text = format!("Saved the template {} as a file", template.name);
            app.notices.done(text, Some(path));
        }
        Err(error) => {
            let failure = unusable(text::clean(&folder.to_string_lossy()), &error);
            let title = format!("The template {} was not saved as a file", template.name);
            app.notices.problem(title, failure);
        }
    }
}

fn write(folder: &Path, template: &Template) -> Result<PathBuf, Error> {
    let contents = template.to_file()?;
    std::fs::create_dir_all(folder)?;
    for count in 1..=MAX_SAME {
        let more = match count {
            1 => String::new(),
            count => format!("-{count}"),
        };
        let path = folder.join(format!("murmur-template-{}{more}.json", template.name));
        match File::create_new(&path) {
            Ok(mut file) => {
                file.write_all(contents.as_bytes())?;
                return Ok(path);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}
