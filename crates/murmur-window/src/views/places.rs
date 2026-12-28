//! The sessions of this machine: the menu in the navigation, and the list in
//! the settings.

use eframe::egui::{
    Align, Label, Layout, Popup, Response, RichText, Role, Sense, Ui, Vec2, WidgetInfo, pos2,
};
use murmur_proto::{SessionInfo, Status};

use crate::{
    app::App,
    icons,
    kit::{self, Button, icon_button},
    navigation,
    overlays::{Overlay, accept::Accept},
    people,
    text::one_line,
    theme::{self, Palette, Tone},
};

/// Names the session at the top of the navigation. With several of them it is
/// a menu to choose from.
pub fn title(app: &mut App, ui: &mut Ui) {
    let status = app.model.status.clone();
    let name = status.as_ref().and_then(|s| s.session.as_ref());
    let name = name.map_or("murmur", |name| name.as_str());
    if app.sessions().len() < 2 {
        kit::line(ui, 20.0, |ui| {
            kit::text(ui, name, theme::bold(theme::NAME), None).on_hover_text("Your session");
        });
    } else {
        let elsewhere = app.waiting_elsewhere();
        ui.horizontal(|ui| {
            kit::right(ui, |ui| {
                let open = icon_button(ui, icons::CARET_UP_DOWN, &open_name(elsewhere));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::text(ui, name, theme::bold(theme::NAME), None).on_hover_text(name);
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
        let more = format!("{elsewhere} in other sessions");
        kit::badge(ui, icons::BELL_RINGING, &more, Tone::Warn);
    }
}

/// The same where only icons fit.
pub fn small(app: &mut App, ui: &mut Ui) {
    if app.sessions().len() < 2 {
        return;
    }
    let elsewhere = app.waiting_elsewhere();
    let open = icon_button(ui, icons::STACK, &open_name(elsewhere));
    let center = open.rect.right_top() + Vec2::new(-5.0, 8.0);
    navigation::bubble(ui, center, elsewhere, Tone::Warn);
    menu(app, ui, &open);
}

/// The session, whose it is, and what the view is about, below the title of a
/// view on a small window.
pub fn below(app: &mut App, ui: &mut Ui, about: &str) {
    let status = app.model.status.clone();
    let name = status.as_ref().and_then(|s| s.session.as_ref());
    let name = name.map_or("murmur", |name| name.as_str());
    ui.spacing_mut().item_spacing.x = 6.0;
    if app.sessions().len() > 1 {
        let label = format!("{name}. {}", open_name(app.waiting_elsewhere()));
        let open = name_button(ui, name, &label);
        menu(app, ui, &open);
    } else {
        kit::faint(ui, name);
    }
    if let Some(mark) = status.as_deref().and_then(mark) {
        let guest = Palette::of(ui).guest;
        kit::text_in(ui, mark, theme::medium(theme::SMALL), guest);
    }
    if !about.is_empty() {
        kit::faint(ui, format!("· {about}"));
    }
}

/// As small as the text around it, but not for a finger.
fn name_button(ui: &mut Ui, name: &str, label: &str) -> Response {
    let color = Palette::of(ui).soft;
    let painter = ui.painter();
    let icon = icons::CARET_UP_DOWN.to_owned();
    let icon = painter.layout_no_wrap(icon, theme::icon(theme::ICON_SMALL), color);
    let word = painter.layout_no_wrap(name.into(), theme::medium(theme::SMALL), color);
    let width = icon.size().x + 4.0 + word.size().x;
    let (id, place) = ui.allocate_space(Vec2::new(width.min(ui.available_width()), 20.0));
    let touched = place.expand2(Vec2::new(4.0, 12.0));
    let response = ui.interact(touched, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let at = |size: Vec2| place.center().y - size.y / 2.0;
    let (left, top) = (place.left(), at(icon.size()));
    let next = pos2(left + icon.size().x + 4.0, at(word.size()));
    let painter = ui.painter().with_clip_rect(place.intersect(ui.clip_rect()));
    painter.galley(pos2(left, top), icon, color);
    painter.galley(next, word, color);
    kit::focus_ring(ui, &response, theme::RADIUS);
    response
}

/// Says above a view whose session it is, where the navigation has no room.
pub fn line(app: &App, ui: &mut Ui) {
    let status = app.model.status.as_deref();
    let Some((status, mark)) = status.and_then(|status| Some((status, mark(status)?))) else {
        return;
    };
    let name = status.session.as_ref().map_or("", |name| name.as_str());
    kit::guest_badge(ui, &format!("{name} {mark}"));
}

fn mark(status: &Status) -> Option<String> {
    people::mark(people::shown(status)?)
}

fn open_name(elsewhere: usize) -> String {
    match elsewhere {
        0 => "Choose a session".into(),
        count => format!("Choose a session, {count} waiting in others"),
    }
}

fn menu(app: &mut App, ui: &Ui, open: &Response) {
    if std::mem::take(&mut app.asked.sessions) {
        Popup::open_id(ui.ctx(), Popup::default_response_id(open));
    }
    let mut chosen = None;
    Popup::menu(open).show(|ui| {
        kit::menu(ui);
        let free = app.must_stay().is_none();
        for session in app.sessions() {
            let (name, about) = (session.name.as_str(), people::summary(session));
            if kit::choice(ui, session.is_shown, free, name, &about) {
                chosen = Some(session.id.clone());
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

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let mut chosen = None;
    for session in &status.sessions {
        ui.push_id(&session.id, |ui| one(app, ui, session, &mut chosen));
        kit::divider(ui);
    }
    accept(app, ui);
    kit::note(
        ui,
        "To create a session or join one of your own, run `murmur session` in a terminal. An \
         agent moves to another session with `/murmur move` in its Claude Code session.",
    );
    if let Some(id) = chosen {
        app.switch(ui.ctx(), &id);
    }
}

fn one(app: &App, ui: &mut Ui, session: &SessionInfo, chosen: &mut Option<String>) {
    // Both badges need more room than a small window has.
    let narrow = ui.available_width() < 460.0;
    kit::controls(ui, |ui| {
        kit::icon(ui, icons::STACK, theme::ICON_LIST, Tone::Plain);
        kit::right(ui, |ui| {
            if session.is_shown {
                kit::badge(ui, icons::CHECK, "Shown", Tone::Good);
            } else {
                let name = format!("Show the session {}", session.name);
                let show = Button::new("Show").named(&name);
                if ui.add(show.blocked(app.must_stay())).clicked() {
                    *chosen = Some(session.id.clone());
                }
            }
            if session.waiting > 0 && !session.is_shown && !narrow {
                let waiting = format!("{} waiting", session.waiting);
                kit::badge(ui, icons::BELL_RINGING, &waiting, Tone::Warn);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, session.name.as_str(), theme::medium(theme::BODY), None);
                match people::mark(session) {
                    Some(mark) => kit::guest_badge(ui, &mark),
                    None => kit::faint(ui, "yours"),
                };
            });
        });
    });
    let names: Vec<_> = session.agents.iter().map(|name| name.as_str()).collect();
    let agents = match names.is_empty() {
        true => "No agents of this machine take part".into(),
        false => format!("Agents here: {}", one_line(&names.join(", "), 200)),
    };
    let machines = crate::text::plural(session.machines as u64, "machine", "machines");
    kit::faint(
        ui,
        format!("{machines}, {} online · {agents}", session.online),
    );
}

/// Opens the dialog that uses the code of an invitation.
pub fn accept(app: &mut App, ui: &mut Ui) {
    let accept = Button::new("Accept an invitation").icon(icons::SIGN_IN);
    if ui.add(accept.blocked(app.model.blocked())).clicked() {
        app.overlay = Some(Overlay::Accept(Accept::new(app.model.status.as_deref())));
    }
}
