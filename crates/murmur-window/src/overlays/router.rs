//! Writes a message for which murmur finds the agent, and asks the Human if that
//! is unclear. What is written is in `crate::router`, so closing this loses nothing.

use eframe::egui::{
    Frame, Id, Key, KeyboardShortcut, Margin, Modifiers, Response, RichText, Role, ScrollArea,
    TextEdit, Ui, WidgetInfo,
};
use murmur_proto::RoutePlace;

use super::{Next, Overlay, arrows, failure_lines, files::FilePicker, finder::Finder, focus_once};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Row, row},
    text,
    theme::{self, Palette, Tone},
    viewer::Goal,
    views::{composer, given_cards, pasted},
};

const HINT: &str = "What should be done?";
const ROWS: usize = 4;
const TALLEST: f32 = 240.0;
const LINE: f32 = 46.0;

#[derive(Default)]
pub struct Unaddressed {
    focused: bool,
}

impl Unaddressed {
    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if super::title(ui, "New message") {
            return Next::Close;
        }
        if let Some(failure) = &app.router.failure {
            failure_lines(ui, failure);
        }
        if app.router.choice.is_some() {
            self.focused = false;
            choose(app, ui);
        } else {
            self.write(app, ui);
        }
        Next::Stay
    }

    fn write(&mut self, app: &mut App, ui: &mut Ui) {
        let id = Id::unique("new message");
        let focused = ui.memory(|memory| memory.has_focus(id));
        // Holding the key that opened this sends nothing.
        let mut send = focused
            && ui.input_mut(|input| {
                let is_new = super::is_entered(input);
                input.modifiers.is_none()
                    && input.consume_key(Modifiers::NONE, Key::Enter)
                    && is_new
            });
        let busy = app.router.is_busy();
        // It cannot be written in now, and has the focus again if this fails.
        self.focused &= !busy;
        if focused && !busy {
            let mut draft = std::mem::take(&mut app.router.draft);
            pasted::take(app, ui, &mut draft);
            app.router.draft = draft;
        }
        let mut look = None;
        let draft = &mut app.router.draft;
        let entry = kit::entry(ui, focused).inner_margin(Margin::symmetric(12, 10));
        entry.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical().max_height(TALLEST).show(ui, |ui| {
                let edit = TextEdit::multiline(&mut draft.text)
                    .id(id)
                    .frame(Frame::NONE)
                    .margin(Margin::ZERO)
                    .hint_text(RichText::new(HINT).color(Palette::of(ui).faint))
                    .font(theme::regular(theme::written(ui)))
                    .desired_width(f32::INFINITY)
                    .desired_rows(ROWS)
                    .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                    .interactive(!busy);
                let response = ui.add(edit);
                let name = || WidgetInfo::labeled(Role::MultilineTextInput, !busy, HINT);
                response.widget_info(name);
                if response.changed() {
                    draft.note = None;
                }
                if !busy {
                    focus_once(&mut self.focused, &response);
                }
            });
        });
        ui.add_enabled_ui(!busy, |ui| {
            look = given_cards::show(&app.given, ui, draft);
            composer::permission(ui, &mut draft.ask_each);
        });
        let blocked = match () {
            () if busy => Some("It is on its way"),
            () if draft.is_empty() => Some("Write something or attach a file first"),
            () => app.given.blocked(&draft.files).or(app.model.blocked()),
        };
        if let Some(file) = look {
            let files = app.router.draft.files.clone();
            app.view_given(&files, &file, Goal::Unaddressed);
        }
        kit::controls(ui, |ui| {
            let attach = Button::new("Attach files").icon(icons::PAPERCLIP);
            let attach = attach.blocked(busy.then_some("It is on its way"));
            if ui.add(attach).clicked() {
                app.overlay = Some(Overlay::Files(FilePicker::unaddressed(ui.ctx())));
            }
            kit::right(ui, |ui| {
                let button = Button::new("Send").icon(icons::PAPER_PLANE_RIGHT);
                let button = button.primary().tip("Enter").blocked(blocked);
                send |= ui.add(button).clicked();
                let state = match (app.router.looking, app.router.draft.sending) {
                    (true, _) => "Looking for who gets it",
                    (_, true) => "Sending it",
                    // There is no space for more than the button.
                    _ if theme::is_small(ui) => "",
                    _ if app.takes_router() => "Your router finds the agent",
                    _ => "murmur finds the room and agent",
                };
                if !state.is_empty() {
                    kit::faint(ui, state);
                }
            });
        });
        if send && blocked.is_none() {
            app.route();
        }
    }
}

fn choose(app: &mut App, ui: &mut Ui) {
    let busy = app.router.is_busy();
    let Some(choice) = &mut app.router.choice else {
        return;
    };
    if let Some(failure) = &choice.failure {
        failure_lines(ui, failure);
    }
    kit::note(ui, "Nothing was sent yet. Who gets it?");
    let count = choice.places.len() + 1;
    let moved = arrows(ui, &mut choice.selected, count);
    let selected = choice.selected;
    let places = choice.places.clone();
    let draft = &app.router.draft;
    let words = match draft.text.trim() {
        "" => text::plural(draft.files.len() as u64, "file", "files"),
        words => text::one_line(words, 200),
    };
    kit::faint(ui, format!("“{words}”"));
    let mut chosen = ui.input(super::is_entered).then_some(selected);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let tallest = ui.ctx().content_rect().height() * 0.5;
        ScrollArea::vertical().max_height(tallest).show(ui, |ui| {
            for index in 0..count {
                let response = line(ui, places.get(index), index, index == selected);
                if moved && index == selected {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    chosen = Some(index);
                }
            }
        });
    });
    let mut back = false;
    kit::controls(ui, |ui| {
        let change = Button::new("Change the message").icon(icons::PENCIL_SIMPLE);
        let change = change.blocked(busy.then_some("It is on its way"));
        back = ui.add(change).clicked();
        if busy {
            kit::right(ui, |ui| kit::faint(ui, "Sending it"));
        }
    });
    if busy {
        return;
    }
    if back {
        app.router.choice = None;
        app.router.failure = None;
        return;
    }
    match chosen.map(|index| places.get(index)) {
        Some(Some(place)) => app.send_routed(place.clone()),
        Some(None) => app.overlay = Some(Overlay::Finder(Finder::hand_over())),
        None => {}
    }
}

/// One that could get it, or somebody else.
fn line(ui: &mut Ui, place: Option<&RoutePlace>, index: usize, selected: bool) -> Response {
    let (glyph, name, about) = match place {
        Some(place) => {
            let project = place
                .project
                .as_deref()
                .map(|name| text::one_line(name, 60));
            let lead = place.leads.then(|| "lead".to_owned());
            let about = [Some(place.room_name.to_string()), project, lead];
            let about: Vec<_> = about.into_iter().flatten().collect();
            let glyph = if place.leads {
                icons::CROWN
            } else {
                icons::ROBOT
            };
            (glyph, place.to.to_string(), about.join(" · "))
        }
        None => (
            icons::MAGNIFYING_GLASS,
            "Someone else".into(),
            "Choose from all agents of this room".into(),
        ),
    };
    let label = format!("{name}, {}", about.replace(" · ", ", "));
    let line = Row {
        id: Id::unique(("routed", index)),
        height: theme::pressable(ui, LINE - 2.0),
        selected,
        bleed: 0.0,
        name: &label,
    };
    row(ui, &line, |ui| {
        kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
        kit::text(ui, name, theme::medium(theme::BODY), None);
        kit::faint(ui, about);
        if selected && !theme::is_small(ui) {
            kit::right(ui, |ui| kit::keys(ui, "Enter"));
        }
    })
}
