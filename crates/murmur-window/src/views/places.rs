//! The rooms of this machine: the name and menu in the navigation, and the list
//! in the settings.

use eframe::egui::{
    Align, Label, Layout, Popup, Response, RichText, Role, Sense, Ui, Vec2, WidgetInfo, pos2,
};
use murmur_proto::Status;

use super::all_rooms;

use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, icon_button},
    navigation,
    overlays::{Overlay, accept::Accept},
    people,
    theme::{self, Palette, Tone},
};

/// Names the room at the top of the navigation. With several of them it is
/// a menu to choose from.
pub fn title(app: &mut App, ui: &mut Ui) {
    let status = app.model.status.clone();
    let name = status.as_ref().and_then(|s| s.room.as_ref());
    let name = name.map_or("murmur", |name| name.as_str());
    if app.rooms().len() < 2 {
        ui.horizontal(|ui| opener(app, ui, name));
    } else {
        let elsewhere = app.waiting_elsewhere();
        ui.horizontal(|ui| {
            kit::right(ui, |ui| {
                let open = icon_button(ui, icons::CARET_UP_DOWN, &open_name(elsewhere));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    opener(app, ui, name);
                });
                menu(app, ui, &open);
            });
        });
    }
    if let Some(mark) = status.as_deref().and_then(mark) {
        let guest = Palette::of(ui).guest;
        let mark = RichText::new(mark).font(theme::medium(theme::SMALL));
        ui.add(Label::new(mark.color(guest)).wrap());
    }
    let elsewhere = app.waiting_elsewhere();
    if elsewhere > 0 {
        let more = format!("{elsewhere} in other rooms");
        kit::badge(ui, icons::BELL_RINGING, &more, Tone::Warn);
    }
}

/// The name of the room, which leads to all of them.
fn opener(app: &mut App, ui: &mut Ui, name: &str) {
    let words = RichText::new(name).font(theme::bold(theme::NAME));
    let tip = format!("{name}: all rooms and their settings");
    let label = Label::new(words).truncate().sense(Sense::click());
    let response = ui.add(label).on_hover_text(tip);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{name}. All rooms")));
    kit::focus_ring(ui, &response, theme::RADIUS);
    let response = response.on_hover_cursor(eframe::egui::CursorIcon::PointingHand);
    if response.clicked() {
        app.go(View::Rooms);
    }
}

/// The same where only icons fit.
pub fn small(app: &mut App, ui: &mut Ui) {
    if app.rooms().len() < 2 {
        if icon_button(ui, icons::STACK, "Rooms").clicked() {
            app.go(View::Rooms);
        }
        return;
    }
    let elsewhere = app.waiting_elsewhere();
    let open = icon_button(ui, icons::STACK, &open_name(elsewhere));
    let center = open.rect.right_top() + Vec2::new(-5.0, 8.0);
    navigation::bubble(ui, center, elsewhere, Tone::Warn);
    menu(app, ui, &open);
}

/// The room, whose it is, and what the view is about, below the title of a
/// view on a small window.
pub fn below(app: &mut App, ui: &mut Ui, about: &str) {
    let status = app.model.status.clone();
    let name = status.as_ref().and_then(|s| s.room.as_ref());
    let name = name.map_or("murmur", |name| name.as_str());
    ui.spacing_mut().item_spacing.x = 6.0;
    if app.rooms().len() > 1 {
        let label = format!("{name}. {}", open_name(app.waiting_elsewhere()));
        let open = name_button(ui, name, &label, Some(icons::CARET_UP_DOWN));
        menu(app, ui, &open);
    } else if name_button(ui, name, &format!("{name}. Open its settings"), None).clicked() {
        app.go(View::Rooms);
    }
    crate::shell::this_machine(app, ui, "");
    if let Some(mark) = status.as_deref().and_then(mark) {
        let guest = Palette::of(ui).guest;
        kit::text_in(ui, mark, theme::medium(theme::SMALL), guest);
    }
    if !about.is_empty() {
        kit::faint(ui, format!("· {about}"));
    }
}

/// As small as the text around it, but not for a finger.
fn name_button(ui: &mut Ui, name: &str, label: &str, glyph: Option<&str>) -> Response {
    let color = Palette::of(ui).soft;
    let painter = ui.painter();
    let icon = glyph.unwrap_or_default().to_owned();
    let icon = painter.layout_no_wrap(icon, theme::icon(theme::ICON_SMALL), color);
    let gap = if glyph.is_some() { 4.0 } else { 0.0 };
    let word = painter.layout_no_wrap(name.into(), theme::medium(theme::SMALL), color);
    let width = icon.size().x + gap + word.size().x;
    let (id, place) = ui.allocate_space(Vec2::new(width.min(ui.available_width()), 20.0));
    let touched = place.expand2(Vec2::new(4.0, 12.0));
    let response = ui.interact(touched, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let at = |size: Vec2| place.center().y - size.y / 2.0;
    let (left, top) = (place.left(), at(icon.size()));
    let next = pos2(left + icon.size().x + gap, at(word.size()));
    let painter = ui.painter().with_clip_rect(place.intersect(ui.clip_rect()));
    painter.galley(pos2(left, top), icon, color);
    painter.galley(next, word, color);
    kit::focus_ring(ui, &response, theme::RADIUS);
    response
}

/// Says above a view whose room it is, where the navigation has no room.
pub fn line(app: &App, ui: &mut Ui) {
    let status = app.model.status.as_deref();
    let Some((status, mark)) = status.and_then(|status| Some((status, mark(status)?))) else {
        return;
    };
    let name = status.room.as_ref().map_or("", |name| name.as_str());
    kit::guest_badge(ui, &format!("{name} {mark}"));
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
    let mut is_all = false;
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
        let about = "Create, join or change one";
        is_all = kit::entry_of_menu(ui, icons::STACK, "All rooms", about);
    });
    if is_all {
        app.go(View::Rooms);
    }
    if let Some(id) = chosen {
        app.switch(ui.ctx(), &id);
    }
}

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let mut chosen = None;
    for room in &status.rooms {
        kit::controls(ui, |ui| {
            kit::icon(ui, icons::STACK, theme::ICON_LIST, Tone::Plain);
            kit::right(ui, |ui| {
                let name = format!("Open the room {}", room.name);
                let open = Button::new("Open").named(&name);
                if ui.add(open.blocked(app.cannot_go(&room.id))).clicked() {
                    chosen = Some(room.id.clone());
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::text(ui, room.name.as_str(), theme::medium(theme::BODY), None);
                    if let Some(mark) = people::mark(room) {
                        let guest = Palette::of(ui).guest;
                        kit::text_in(ui, mark, theme::medium(theme::SMALL), guest);
                    }
                    kit::faint(ui, all_rooms::online(room));
                });
            });
        });
    }
    if ui
        .add(Button::new("All rooms").icon(icons::STACK))
        .clicked()
    {
        app.go(View::Rooms);
    }
    kit::note(
        ui,
        "An agent moves to another room with `/murmur move` in its Claude Code session.",
    );
    if let Some(id) = chosen {
        app.open_room(ui.ctx(), &id);
    }
}

/// Opens the dialog that uses the code of an invitation.
pub fn accept(app: &mut App, ui: &mut Ui) {
    let accept = Button::new("Accept an invitation").icon(icons::SIGN_IN);
    if ui.add(accept.blocked(app.model.blocked())).clicked() {
        app.overlay = Some(Overlay::Accept(Accept::new(app.model.status.as_deref())));
    }
}
