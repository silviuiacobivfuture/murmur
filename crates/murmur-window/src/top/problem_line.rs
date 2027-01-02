//! What failed without anybody waiting for it, and what machines warn of. The message
//! itself is the title and never cut, and the fix is below.

use eframe::egui::{Align, Id, Label, Layout, RichText, ScrollArea, Ui};

use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, icon_button},
    logs::Tab,
    overlays::{Overlay, problem::Problem},
    text,
    theme::{self, Palette, Tone},
};

struct Notice<'a> {
    tone: Tone,
    title: &'a str,
    fix: &'a str,
    /// What its button does, and what waits in the Inbox beside it.
    button: Option<&'a str>,
    rest: Option<String>,
    has_close: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pressed {
    Button,
    Close,
    Inbox,
}

fn words(ui: &mut Ui, words: &str, font: eframe::egui::FontId, tone: Option<Tone>) {
    let color = tone.map_or(Palette::of(ui).text, |_| Palette::of(ui).soft);
    ui.add(Label::new(RichText::new(words).font(font).color(color)).wrap());
}

fn notice(ui: &mut Ui, id: Id, one: &Notice<'_>) -> Option<Pressed> {
    let mut pressed = None;
    // Beside long words in a narrow window, the button gets a line of its own.
    let is_narrow = theme::is_narrow(ui.ctx()) && !one.fix.is_empty();
    let button = |ui: &mut Ui, pressed: &mut Option<Pressed>| {
        if let Some(rest) = &one.rest
            && ui.add(Button::new(rest).small()).clicked()
        {
            *pressed = Some(Pressed::Inbox);
        }
        if let Some(word) = one.button {
            let name = format!("{word}: {}", one.title);
            if ui.add(Button::new(word).named(&name).small()).clicked() {
                *pressed = Some(Pressed::Button);
            }
        }
    };
    let glyph = match one.tone {
        Tone::Bad => icons::WARNING_CIRCLE,
        _ => icons::WARNING,
    };
    let drawn = ui.push_id(id, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let size = theme::control(ui);
            ui.allocate_ui_with_layout(
                eframe::egui::vec2(theme::ICON_LIST, size),
                Layout::left_to_right(Align::Center),
                |ui| kit::icon(ui, glyph, theme::ICON_LIST, one.tone),
            );
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if one.has_close {
                    let name = format!("Dismiss: {}", one.title);
                    if icon_button(ui, icons::X, &name).clicked() {
                        pressed = Some(Pressed::Close);
                    }
                }
                if !is_narrow {
                    ui.allocate_ui_with_layout(
                        eframe::egui::vec2(ui.available_width(), size),
                        Layout::right_to_left(Align::Center),
                        |ui| button(ui, &mut pressed),
                    );
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let font = theme::medium(theme::BODY);
                    let line = ui.fonts_mut(|fonts| fonts.row_height(&font));
                    ui.add_space((size - line) / 2.0);
                    words(ui, one.title, font, None);
                    if !one.fix.is_empty() {
                        let small = theme::regular(theme::SMALL);
                        words(ui, one.fix, small, Some(Tone::Plain));
                    }
                    if is_narrow && (one.button.is_some() || one.rest.is_some()) {
                        ui.add_space(2.0);
                        ui.horizontal(|ui| button(ui, &mut pressed));
                    }
                    ui.add_space(4.0);
                });
            });
        });
    });
    kit::marks::note(ui, id, drawn.response.rect, false);
    pressed
}

/// The newest thing that failed. `rest` is what waits for an answer.
pub fn fault(app: &mut App, ui: &mut Ui, rest: Option<String>) {
    let Some(problem) = app.notices.problems.first().cloned() else {
        return;
    };
    let fix = text::sentence(text::one_line(&problem.failure.fix, 300), &[]);
    let one = Notice {
        tone: Tone::Bad,
        title: &problem.title,
        fix: if problem.says_message { &fix } else { "" },
        button: problem.has_details().then_some("Show details"),
        rest,
        has_close: true,
    };
    match notice(ui, Id::unique("top line"), &one) {
        Some(Pressed::Button) => app.overlay = Some(Overlay::Problem(Problem::Shown)),
        Some(Pressed::Close) => drop(app.notices.problems.remove(0)),
        Some(Pressed::Inbox) => app.go(View::Home),
        None => {}
    }
}

/// All that machines warn of: one by itself, and several behind one line.
pub fn warnings(app: &mut App, ui: &mut Ui) {
    let all = app.notices.warnings.clone();
    let is_group = all.len() > 1;
    if is_group {
        let title = text::plural(all.len() as u64, "warning", "warnings");
        let is_open = app.notices.shows_warnings;
        let one = Notice {
            tone: Tone::Warn,
            title: &title,
            fix: "",
            button: Some(if is_open { "Hide them" } else { "Show them" }),
            rest: None,
            has_close: false,
        };
        if notice(ui, Id::unique("warnings"), &one) == Some(Pressed::Button) {
            app.notices.shows_warnings = !is_open;
        }
        if !is_open {
            return;
        }
    }
    let mut closed = None;
    let tallest = ui.ctx().content_rect().height() * 0.4;
    let area = ScrollArea::vertical().id_salt("warnings");
    area.max_height(tallest).show(ui, |ui| {
        for (index, warned) in all.iter().enumerate() {
            let fix = text::sentence(text::one_line(&warned.fix, 300), &[]);
            let one = Notice {
                tone: Tone::Warn,
                title: &warned.title,
                fix: &fix,
                button: warned.machine.as_ref().map(|_| "Show the machine"),
                rest: Some("See the log".into()),
                has_close: true,
            };
            match notice(ui, Id::unique(("warning", index)), &one) {
                Some(Pressed::Close) => closed = Some(index),
                Some(Pressed::Button) => {
                    if let Some(machine) = &warned.machine {
                        app.open_machine(machine);
                    }
                }
                // The other button.
                Some(Pressed::Inbox) => app.open_log(Tab::Machines, None),
                None => {}
            }
        }
    });
    if let Some(index) = closed {
        app.notices.warnings.remove(index);
    }
}
