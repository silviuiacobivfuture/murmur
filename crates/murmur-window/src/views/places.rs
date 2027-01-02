//! The room that is shown: its name and the menu of rooms in the navigation.

use eframe::egui::{
    Align, FontId, Label, Layout, Popup, Response, RichText, Role, Sense, Ui, Vec2, WidgetInfo,
    pos2,
    text::{LayoutJob, TextWrapping},
};
use murmur_proto::Status;

use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, icon_button, icon_button_if},
    overlays::{Overlay, accept::Accept},
    people,
    theme::{self, Palette, Tone},
};

/// Names the room at the top of the navigation, and leads to its page. With
/// several of them there is also a menu to choose from.
pub fn title(app: &mut App, ui: &mut Ui) {
    let status = app.model.status.clone();
    let name = status.as_ref().and_then(|s| s.room.as_ref());
    let name = name.map_or("murmur", |name| name.as_str());
    let elsewhere = app.waiting_elsewhere();
    kit::line(ui, 36.0, |ui| {
        if status.as_ref().is_none_or(|status| status.room.is_none()) {
            return opener(app, ui, name);
        }
        kit::right(ui, |ui| {
            let several = app.rooms().len() > 1;
            let open =
                several.then(|| icon_button(ui, icons::CARET_UP_DOWN, &open_name(elsewhere)));
            let start = format!("New agent in {name}");
            if icon_button_if(ui, icons::PLUS, &start, app.model.blocked()).clicked() {
                app.new_agent();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                opener(app, ui, name);
            });
            if let Some(open) = open {
                menu(app, ui, &open);
            }
        });
    });
    if let Some(mark) = status.as_deref().and_then(mark) {
        let guest = Palette::of(ui).guest;
        let mark = RichText::new(mark).font(theme::medium(theme::SMALL));
        ui.add(Label::new(mark.color(guest)).wrap());
    }
    if elsewhere > 0 {
        let more = format!("{elsewhere} in other rooms");
        kit::badge(ui, icons::BELL_RINGING, &more, Tone::Warn);
    }
}

/// The name of the room, which leads to its page.
fn opener(app: &mut App, ui: &mut Ui, name: &str) {
    opener_in(app, ui, name, theme::bold(16.0));
}

fn opener_in(app: &mut App, ui: &mut Ui, name: &str, font: FontId) {
    let words = RichText::new(name).font(font);
    let label = Label::new(words).truncate().sense(Sense::click());
    let response = kit::tip(ui.add(label), &open_page(name));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, open_page(name)));
    kit::focus_ring(ui, &response, theme::RADIUS);
    let response = response.on_hover_cursor(eframe::egui::CursorIcon::PointingHand);
    if response.clicked() {
        let room = app.here();
        app.open_room(ui.ctx(), &room);
    }
}

fn open_page(name: &str) -> String {
    format!("{name}. Open its page")
}

/// The title of the Inbox on a narrow window: the room itself, with the menu of rooms
/// if there are several.
pub fn choice(app: &mut App, ui: &mut Ui) {
    let name = app.room_called(&app.here());
    if app.rooms().len() < 2 {
        let words = theme::bold(theme::TITLE);
        return opener_in(app, ui, &name, words);
    }
    let label = format!("{name}. {}", open_name(app.waiting_elsewhere()));
    let color = Palette::of(ui).text;
    let painter = ui.painter();
    let faint = Palette::of(ui).faint;
    let glyph = icons::CARET_UP_DOWN.to_owned();
    let glyph = painter.layout_no_wrap(glyph, theme::icon(theme::ICON_LIST), faint);
    let widest = ui.available_width() - glyph.size().x - 8.0;
    let mut job = LayoutJob::simple_singleline(name, theme::bold(theme::TITLE), color);
    job.wrap = TextWrapping::truncate_at_width(widest);
    let word = painter.layout_job(job);
    let size = Vec2::new(word.size().x + 8.0 + glyph.size().x, 32.0);
    let (id, place) = ui.allocate_space(size);
    // A finger needs more than the line has.
    let open = ui.interact(place.expand2(Vec2::new(4.0, 6.0)), id, Sense::click());
    open.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
    let at = |size: Vec2| place.center().y - size.y / 2.0;
    let next = pos2(place.left() + word.size().x + 8.0, at(glyph.size()));
    let painter = ui.painter();
    painter.galley(pos2(place.left(), at(word.size())), word, color);
    painter.galley(next, glyph, faint);
    kit::focus_ring(ui, &open, theme::RADIUS);
    menu(app, ui, &open);
}

/// Which room a view is about, where the navigation has no room to say it: only if
/// there are several, or it is somebody else's.
pub fn whose(app: &App) -> Option<(String, Option<String>)> {
    let status = app.model.status.as_deref()?;
    let mark = mark(status);
    let is_needed = mark.is_some() || (app.rooms().len() > 1 && app.view != View::Home);
    let name = status.room.as_ref()?.to_string();
    is_needed.then_some((name, mark))
}

pub fn whose_line(app: &App, ui: &mut Ui, name: &str, mark: Option<String>) {
    ui.spacing_mut().item_spacing.x = 4.0;
    if app.view != View::Home {
        let small = theme::regular(theme::SMALL);
        kit::text(ui, format!("In {name}"), small, Some(Tone::Plain));
    }
    if let Some(mark) = mark {
        let guest = Palette::of(ui).guest;
        kit::text_in(ui, mark, theme::medium(theme::SMALL), guest);
    }
}

fn mark(status: &Status) -> Option<String> {
    people::mark(people::shown(status)?)
}

fn open_name(elsewhere: usize) -> String {
    match elsewhere {
        0 => "Choose a room".into(),
        count => format!("Choose a room, {count} waiting in others"),
    }
}

fn menu(app: &mut App, ui: &Ui, open: &Response) {
    if std::mem::take(&mut app.asked.rooms) {
        Popup::open_id(ui.ctx(), Popup::default_response_id(open));
    }
    let mut chosen = None;
    Popup::menu(open).show(|ui| {
        kit::menu(ui);
        let free = app.must_stay().is_none();
        for room in app.rooms() {
            let (name, about) = (room.name.as_str(), people::summary(room));
            if kit::choice(ui, room.is_shown, free, name, &about) {
                chosen = Some(room.id.clone());
            }
        }
        if let Some(reason) = app.must_stay() {
            kit::note(ui, reason);
        }
    });
    if let Some(id) = chosen {
        app.switch(ui.ctx(), &id);
    }
}

/// Opens the dialog that uses the code of an invitation.
pub fn accept(app: &mut App, ui: &mut Ui) {
    let accept = Button::new("Accept an invitation").icon(icons::SIGN_IN);
    if ui.add(accept.blocked(app.model.blocked())).clicked() {
        app.overlay = Some(Overlay::Accept(Accept::new(app.model.status.as_deref())));
    }
}
