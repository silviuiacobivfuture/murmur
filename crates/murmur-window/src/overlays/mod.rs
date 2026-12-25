//! Dialogs above the current view. Only one is open at a time.

pub mod confirm;
pub mod files;
pub mod finder;
pub mod help;
pub mod limits;
pub mod pair;
pub mod pin;
pub mod rename;
pub mod team;

use eframe::egui::{
    self, Color32, CornerRadius, Frame, Id, Key, Margin, Modal, Response, Stroke, Ui,
};

use crate::{
    app::App,
    icons,
    kit::{self, icon_button},
    names::Renames,
    theme::{self, Palette},
};

pub enum Overlay {
    Help,
    Finder(finder::Finder),
    Files(files::FilePicker),
    Team(team::TeamEdit),
    Rename(rename::Rename),
    Limits(limits::LimitsEdit),
    Pair(pair::Pair),
    Pin(pin::PinPrompt),
    Confirm(confirm::Confirm),
}

/// Whether a dialog stays open.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Stay,
    Close,
}

impl Overlay {
    pub fn discard(count: usize) -> Self {
        Self::Confirm(confirm::Confirm::quit(count))
    }

    /// Keeps the dialog about the same agent when its name changes.
    pub fn renamed(&mut self, renames: &Renames) {
        match self {
            Self::Team(edit) => edit.renamed(renames),
            Self::Files(picker) => picker.renamed(renames),
            Self::Pin(pin) => pin.renamed(renames),
            _ => {}
        }
    }

    fn width(&self) -> f32 {
        match self {
            Self::Help => 880.0,
            Self::Confirm(_) | Self::Pair(_) | Self::Pin(_) | Self::Rename(_) | Self::Limits(_) => {
                420.0
            }
            _ => 540.0,
        }
    }
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut overlay) = app.overlay.take() else {
        return;
    };
    let p = if ctx.global_style().visuals.dark_mode {
        170
    } else {
        90
    };
    let width = overlay.width().min(ctx.content_rect().width() - 56.0);
    let tallest = ctx.content_rect().height() - 72.0;
    let popup = ctx.any_popup_open();
    let modal = Modal::new(Id::unique("overlay"))
        .backdrop_color(Color32::from_black_alpha(p))
        .frame(Frame::NONE)
        .show(ctx, |ui| {
            let p = Palette::of(ui);
            Frame::new()
                .fill(p.card)
                .stroke(Stroke::new(1.0, p.line))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(theme::PAD))
                .show(ui, |ui| {
                    ui.set_width(width);
                    // A centred area offers only the space below its corner.
                    ui.set_max_height(tallest);
                    contents(&mut overlay, app, ui)
                })
                .inner
        });
    let escaped = !popup && ctx.input(|input| input.key_pressed(Key::Escape));
    let close = modal.inner == Next::Close || escaped || modal.backdrop_response.clicked();
    if matches!(overlay, Overlay::Pin(_)) {
        pin::forget(ctx);
    }
    match overlay {
        Overlay::Pin(pin) if close => pin.cancelled(app),
        // A dialog may have opened another one.
        _ if close || app.overlay.is_some() => {}
        overlay => app.overlay = Some(overlay),
    }
}

fn contents(overlay: &mut Overlay, app: &mut App, ui: &mut Ui) -> Next {
    match overlay {
        Overlay::Help => help::show(ui, &app.options.hotkeys),
        Overlay::Finder(finder) => finder.show(app, ui),
        Overlay::Files(picker) => picker.show(app, ui),
        Overlay::Team(edit) => edit.show(app, ui),
        Overlay::Rename(rename) => rename.show(app, ui),
        Overlay::Limits(edit) => edit.show(app, ui),
        Overlay::Pair(pair) => pair.show(app, ui),
        Overlay::Pin(pin) => pin.show(app, ui),
        Overlay::Confirm(confirm) => confirm.show(app, ui),
    }
}

/// The title of a dialog. Returns true if its close button was pressed.
fn title(ui: &mut Ui, title: &str) -> bool {
    kit::line(ui, theme::CONTROL, |ui| {
        kit::right(ui, |ui| {
            let close = icon_button(ui, icons::X, "Close (Escape)").clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                kit::text(ui, title, theme::bold(16.0), None);
            });
            close
        })
    })
}

/// Gives the focus to the first field of a dialog once.
fn focus_once(done: &mut bool, response: &Response) {
    if !std::mem::replace(done, true) {
        response.request_focus();
    }
}

/// Moves a selection with the arrow keys, which the text field does not use.
fn arrows(ui: &Ui, selected: &mut usize, count: usize) -> bool {
    let pressed = |key| ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
    let last = count.saturating_sub(1);
    let before = *selected;
    if pressed(Key::ArrowDown) {
        *selected += 1;
    }
    if pressed(Key::ArrowUp) {
        *selected = selected.saturating_sub(1);
    }
    *selected = (*selected).min(last);
    *selected != before
}
