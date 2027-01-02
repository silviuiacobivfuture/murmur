//! Files that are dragged over the window and dropped on somebody.

use std::{path::PathBuf, time::Duration};

use eframe::egui::{self, Id, Pos2};
use murmur_core::Recipient;
use murmur_proto::Failure;

use crate::{
    app::{App, View},
    icons, kit,
    overlays::{Overlay, finder::Finder},
    theme::{self, Palette, Tone},
};

/// Files being dragged over the window.
#[derive(Default)]
pub struct Drag {
    pub active: bool,
    pub position: Option<Pos2>,
    /// The agent or group under the pointer, set by the view that shows it.
    pub target: Option<Recipient>,
}

/// Finds the pointer during a drag, when the window gets no pointer events.
pub type Pointer = Box<dyn Fn(&egui::Context) -> Option<Pos2>>;

impl App {
    pub(crate) fn watch_drag(&mut self, ctx: &egui::Context) {
        let (hovering, dropped) = ctx.input(|input| {
            (
                !input.raw.hovered_files.is_empty(),
                !input.raw.dropped_files.is_empty(),
            )
        });
        self.drag.active = (hovering || dropped) && self.overlay.is_none();
        self.drag.target = None;
        self.drag.position = if self.drag.active {
            (self.pointer)(ctx)
        } else {
            None
        };
        if hovering {
            // The pointer moves without telling the window.
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    /// Whoever is under the pointer, or else the open conversation.
    pub(crate) fn drop_goes_to(&self) -> Option<Recipient> {
        let shown = (self.view == View::Messages).then_some(&self.talk.selected);
        let shown = shown.and_then(Option::as_ref);
        self.drag.target.as_ref().or(shown).cloned()
    }

    pub(crate) fn finish_drop(&mut self, ctx: &egui::Context) {
        let files: Vec<PathBuf> = ctx.input(|input| {
            let dropped = input.raw.dropped_files.iter();
            dropped.map(|file| file.path().to_owned()).collect()
        });
        if files.is_empty() {
            return;
        }
        if self.is_changing_file() {
            return;
        }
        if files.iter().any(|file| file.is_dir()) {
            self.notices.problem(
                "The folder was not attached".into(),
                Failure {
                    code: "window.folder".into(),
                    message: "folders cannot be sent".into(),
                    why: "murmur sends single files".into(),
                    fix: "pack the folder into one file, or choose the files in it".into(),
                },
            );
            return;
        }
        match self.drop_goes_to() {
            _ if self.overlay.is_some() => {
                self.overlay = Some(Overlay::Finder(Finder::for_files(files)));
            }
            Some(to) => self.attach(to, files),
            None if let Some(to) = self.person_shown() => self.attach_person(to, files),
            None => self.overlay = Some(Overlay::Finder(Finder::for_files(files))),
        }
    }
}

/// Says what letting go of the dragged files will do.
pub fn hint(app: &App, ctx: &egui::Context) {
    if !app.drag.active {
        return;
    }
    let to = app.drop_goes_to();
    let closed = to.as_ref().and_then(|to| app.closed_chat(to));
    let hint = match to {
        Some(_) if closed.is_some() => "Files cannot be sent here. The agent was removed".into(),
        Some(to) => format!(
            "Drop to attach to a message for {}",
            app.model.words_of(&to)
        ),
        None if let Some(to) = app.person_shown() => {
            format!("Drop to attach to a message for {to}")
        }
        None => "Drop to choose who gets the files, or drop on an agent".into(),
    };
    let above = -24.0;
    egui::Area::new(Id::unique("drop hint"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_BOTTOM, [0.0, above])
        .interactable(false)
        .show(ctx, |ui| {
            let p = Palette::of(ui);
            egui::Frame::new()
                .fill(p.card)
                .corner_radius(theme::ROUND)
                .shadow(ui.visuals().popup_shadow)
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    kit::line(ui, 20.0, |ui| {
                        kit::icon(ui, icons::PAPERCLIP, theme::ICON_LIST, Tone::Accent);
                        kit::text(ui, hint, theme::medium(theme::BODY), None);
                    });
                });
        });
}
