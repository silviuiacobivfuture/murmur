//! The sessions of this machine: the menu in the navigation, and the list in
//! the settings.

use eframe::egui::{Align, Layout, Popup, Response, Ui, UiBuilder, Vec2};
use murmur_proto::{SessionInfo, Status};

use crate::{
    app::App,
    icons,
    kit::{self, Button, icon_button},
    navigation,
    overlays::{Overlay, accept::Accept, finder::Finder},
    people, shell,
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
        kit::text(ui, name, theme::bold(16.0), None).on_hover_text("Your session");
    } else {
        let elsewhere = app.waiting_elsewhere();
        ui.horizontal(|ui| {
            kit::right(ui, |ui| {
                let open = icon_button(ui, icons::CARET_UP_DOWN, &open_name(elsewhere));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::text(ui, name, theme::bold(16.0), None).on_hover_text(name);
                });
                menu(app, ui, &open);
            });
        });
    }
    if let Some(mark) = status.as_deref().and_then(mark) {
        kit::text(
            ui,
            mark.as_str(),
            theme::medium(theme::SMALL),
            Some(Tone::Accent),
        )
        .on_hover_text(mark.as_str());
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

/// What the navigation holds elsewhere, at the top of a small window.
pub fn top(app: &mut App, ui: &mut Ui) {
    let status = app.model.status.clone();
    let name = status.as_ref().and_then(|s| s.session.as_ref());
    let name = name.map_or("murmur", |name| name.as_str());
    let several = app.sessions().len() > 1;
    let elsewhere = app.waiting_elsewhere();
    let size = Vec2::new(ui.available_width(), theme::control(ui));
    let (_, mut place) = ui.allocate_space(size);
    if several {
        // The name lines up with what is below it.
        place.min.x -= 8.0;
    }
    // Apart, since a wider part would move everything below it as well.
    let across = Layout::left_to_right(Align::Center);
    let top = &mut ui.new_child(UiBuilder::new().max_rect(place).layout(across));
    kit::right(top, |ui| {
        if icon_button(ui, icons::MAGNIFYING_GLASS, "Go to").clicked() {
            app.overlay = Some(Overlay::Finder(Finder::go_to()));
        }
        shell::lock(app, ui, true);
        if let Some(mark) = status.as_deref().and_then(mark) {
            let guest = Palette::of(ui).guest;
            kit::text_in(ui, mark, theme::medium(theme::SMALL), guest);
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            if !several {
                kit::text(ui, name, theme::medium(theme::BODY), None);
                return;
            }
            let label = format!("{name}. {}", open_name(elsewhere));
            let open = Button::new(name).icon(icons::CARET_UP_DOWN).bare();
            let open = ui.add(open.named(&label));
            menu(app, ui, &open);
        });
    });
    ui.add_space(4.0);
}

/// Says above a view whose session it is, where the navigation has no room.
pub fn line(app: &App, ui: &mut Ui) {
    let status = app.model.status.as_deref();
    let Some((status, mark)) = status.and_then(|status| Some((status, mark(status)?))) else {
        return;
    };
    let name = status.session.as_ref().map_or("", |name| name.as_str());
    kit::badge(ui, icons::USER, &format!("{name} {mark}"), Tone::Accent);
    ui.add_space(4.0);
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
                    Some(mark) => kit::badge(ui, icons::USER, &mark, Tone::Accent),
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
