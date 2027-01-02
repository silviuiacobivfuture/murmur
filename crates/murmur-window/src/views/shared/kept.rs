//! What was written and has nothing left that it could go to, and what the owner has to
//! allow first. Neither just vanishes.

use std::sync::Arc;

use eframe::egui::{CornerRadius, Frame, Label, Margin, RichText, Ui};

use crate::{
    app::App,
    icons,
    kit::{self, Button},
    looks::Whose,
    share::{Borrowed, Kept, words},
    text,
    theme::{self, Palette, Tone},
};

/// How much of its colour the ground has.
const GROUND: f32 = 0.09;

/// Why the end cannot be put away yet.
pub fn blocks_leaving(app: &App, one: &Borrowed) -> Option<&'static str> {
    let has_text = app.shares.texts(one).next().is_some();
    has_text.then_some("Discard your text first. You can copy it before")
}

/// It is shown in full, until the Human has copied it or does not want it any more.
pub fn texts(app: &mut App, ui: &mut Ui, one: &Arc<Borrowed>) {
    let lost = app
        .shares
        .lost(one, |to| app.is_guest_sending(&one.key, to));
    for (index, kept) in lost.iter().enumerate() {
        let is_done = ui.push_id(("kept", index), |ui| text(ui, kept)).inner;
        if is_done {
            app.shares.drop_text(&one.key, &kept.to);
        }
    }
}

/// Returns whether it is not wanted any more.
fn text(ui: &mut Ui, kept: &Kept) -> bool {
    let p = Palette::of(ui);
    let frame = Frame::new()
        .fill(p.page.lerp_to_gamma(p.warn, GROUND))
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin::symmetric(14, 12));
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal_top(|ui| {
            kit::icon(ui, icons::WARNING, theme::ICON, Tone::Warn);
            let words = "This was not sent. Your text is kept here";
            let words = RichText::new(words).font(theme::medium(theme::BODY));
            ui.add(Label::new(words).wrap());
        });
        kit::small(ui, kept.label.as_str());
        kit::well(ui, |ui| {
            let words = RichText::new(text::clean(&kept.text));
            ui.add(Label::new(words).wrap().selectable(true));
        });
        let mut is_done = false;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(Button::new("Copy the text").icon(icons::COPY))
                .clicked()
            {
                ui.ctx().copy_text(kept.text.clone());
            }
            let discard = Button::new("Discard it").icon(icons::TRASH).danger();
            is_done = ui.add(discard).clicked();
        });
        is_done
    });
    shown.inner
}

/// What was asked and needs the owner. This machine is not told of a no, so it can be put
/// away.
pub fn waits(app: &mut App, ui: &mut Ui, one: &Borrowed) {
    let owner = one.owner();
    let all = app.shares.waits_in(&one.key);
    let all: Vec<_> = all
        .map(|wait| (wait.who.clone(), wait.danger, wait.what.clone(), wait.at))
        .collect();
    if all.is_empty() {
        return;
    }
    super::section(ui, &format!("Waits for {owner}"));
    for (who, danger, what, at) in all {
        let asked = text::when(at, text::now());
        let about = format!(
            "{}: only {owner} can allow this. Asked {asked}",
            words::danger(danger)
        );
        let mut is_hidden = false;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let name = format!("Hide: {what}");
                is_hidden = ui.add(Button::new("Hide").named(&name)).clicked();
                let left = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
                ui.with_layout(left, |ui| {
                    let color = Whose::Shared.color(&Palette::of(ui));
                    kit::icon_in(ui, icons::HOURGLASS, theme::ICON_LIST, color);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let what = RichText::new(&what).font(theme::medium(theme::BODY));
                        ui.add(Label::new(what).wrap());
                        kit::small(ui, about);
                    });
                });
            });
        });
        if is_hidden {
            app.shares
                .waits
                .retain(|wait| (&wait.who, wait.danger) != (&who, danger));
        }
    }
}
