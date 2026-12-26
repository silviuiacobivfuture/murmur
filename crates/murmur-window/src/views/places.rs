//! The sessions of this machine: the menu in the navigation, and the list in
//! the settings.

use eframe::egui::{Align, Button as MenuItem, Layout, Popup, Response, RichText, Ui};
use murmur_proto::{SessionInfo, Status};

use crate::{
    app::App,
    icons,
    kit::{self, Button, icon_button},
    overlays::{Overlay, accept::Accept},
    people,
    text::one_line,
    theme::{self, Tone},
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
    crate::navigation::bubble(ui, &open, elsewhere);
    menu(app, ui, &open);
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
        ui.set_min_width(300.0);
        for session in app.sessions() {
            let mark = if session.is_shown {
                icons::CHECK
            } else {
                "   "
            };
            let label = format!("{mark}  {}", session.name);
            let item = MenuItem::selectable(session.is_shown, label);
            let item = ui.add_enabled(
                app.must_stay().is_none(),
                item.min_size([300.0, 26.0].into()),
            );
            kit::focus_ring(ui, &item, theme::RADIUS);
            if item.clicked() {
                chosen = Some(session.id.clone());
            }
            ui.label(RichText::new(people::summary(session)).small().weak());
        }
        if let Some(reason) = app.must_stay() {
            ui.label(RichText::new(reason).small().weak());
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
    kit::line(ui, theme::CONTROL, |ui| {
        kit::icon(ui, icons::STACK, 18.0, Tone::Plain);
        kit::right(ui, |ui| {
            if session.is_shown {
                kit::badge(ui, icons::CHECK, "Shown", Tone::Good);
            } else {
                let name = format!("Show the session {}", session.name);
                let show = Button::new("Show").small().named(&name);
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
