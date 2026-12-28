//! Requests to move the main machine or a session's home. They are not
//! approvals: they have a colour, an icon and a place of their own, and only the
//! Human can accept them. An answer given here counts for this machine alone.

use eframe::egui::{Align, Label, Layout, Margin, RichText, ScrollArea, Stroke, Ui, Vec2};
use murmur_core::Label as Name;
use murmur_proto::{EntryId, ROLE_REQUEST_MILLIS, Request, Role, RoleRequest, Waiting};

use super::{cards, roles::role_name, waiting::notice, waiting_line};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    overlays::{self, Next, Overlay},
    shell, text,
    theme::{self, Palette},
};

const MINUTE: u64 = 60_000;
/// Room for "If it fails".
const NAME: f32 = 58.0;

/// A request and the session it belongs to.
#[derive(Clone)]
pub struct Takeover {
    session: String,
    session_name: String,
    request: RoleRequest,
}

/// Those of all sessions. What the status of the shown one says is newer.
fn all(app: &App) -> Vec<Takeover> {
    let status = app.model.status.iter();
    let own = status.flat_map(|status| {
        let name = status.session.as_ref().map(ToString::to_string);
        status.role_requests.iter().map(move |request| Takeover {
            session: app.here(),
            session_name: name.clone().unwrap_or_default(),
            request: request.clone(),
        })
    });
    let mut all: Vec<_> = own.collect();
    for entry in app.inbox.takeovers().iter() {
        if let Waiting::Role { request } = &entry.what
            && !app.is_here(&entry.session)
            && !all.iter().any(|known| known.request.id == request.id)
        {
            all.push(Takeover {
                session: entry.session.clone(),
                session_name: entry.session_name.to_string(),
                request: request.clone(),
            });
        }
    }
    all
}

fn title(takeover: &Takeover) -> String {
    let Takeover {
        request,
        session_name,
        ..
    } = takeover;
    let role = role_name(request.role, session_name);
    format!("Make {} {role}?", request.to)
}

/// What moves, and what happens then.
fn moves(request: &RoleRequest) -> [String; 2] {
    let RoleRequest { holder, to, .. } = request;
    match request.role {
        Role::Main => [
            format!(
                "The page, for all of your sessions. From then on {to} serves it, and {holder} \
                 does not."
            ),
            format!(
                "The page stops for a moment and goes on at {to}. Your paired phones are taken \
                 along. Agents, sessions and messages stay where they are."
            ),
        ],
        Role::Home => [
            format!(
                "The usual place for a new orchestrator of this session, from {holder} to {to}."
            ),
            "The orchestrator that leads now stays where it runs. So do all other agents, files \
             and messages, and the page."
                .into(),
        ],
    }
}

fn card(app: &mut App, ui: &mut Ui, takeover: &Takeover) {
    let request = &takeover.request;
    let p = Palette::of(ui);
    ui.push_id(request.id, |ui| {
        kit::card_in(ui, Stroke::new(2.0, p.takeover), |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let now = text::now();
            let end = request.at.saturating_add(ROLE_REQUEST_MILLIS);
            let left = match end.saturating_sub(now).div_ceil(MINUTE) {
                0 => "about to end".into(),
                minutes => format!("open for about {minutes} more min"),
            };
            let asked = text::when(request.at, now);
            let about = format!("Asked for on {}, {asked} · {left}", request.from);
            let name = title(takeover);
            cards::title(ui, icons::ARROWS_LEFT_RIGHT, p.takeover, &name, &about);
            sides(ui, request);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let [moves, then] = moves(request);
                fact(ui, "Moves", &moves);
                fact(ui, "Then", &then);
                let fails = format!(
                    "{} has a minute to take over. If it cannot, everything stays as it is.",
                    request.to
                );
                fact(ui, "If it fails", &fails);
            });
            answer(app, ui, takeover);
        });
    });
}

/// Both machines with an arrow between them, and what each one said.
fn sides(ui: &mut Ui, request: &RoleRequest) {
    const ARROWS: f32 = 28.0;
    const GAP: f32 = 12.0;
    let color = Palette::of(ui).takeover;
    let width = ((ui.available_width() - ARROWS - 2.0 * GAP) / 2.0).max(60.0);
    let name_height = |name: &Name| {
        let font = theme::bold(theme::BODY);
        let galley = ui
            .painter()
            .layout(name.to_string(), font, color, width - 12.0);
        galley.size().y
    };
    let names = name_height(&request.holder).max(name_height(&request.to));
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), names + 88.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_height(names + 88.0);
            ui.spacing_mut().item_spacing.x = GAP;
            let (holder, to) = (&request.holder, &request.to);
            side(
                ui,
                width,
                names,
                holder,
                "has it now",
                request.holder_accepted,
            );
            kit::icon_in(ui, icons::ARROWS_LEFT_RIGHT, ARROWS, color);
            side(
                ui,
                width,
                names,
                to,
                "would get it",
                request.receiver_accepted,
            );
        },
    );
}

fn side(ui: &mut Ui, width: f32, names: f32, name: &Name, about: &str, accepted: bool) {
    let p = Palette::of(ui);
    let frame = eframe::egui::Frame::new()
        .fill(p.raised)
        .corner_radius(theme::RADIUS)
        .inner_margin(Margin::symmetric(6, 10));
    frame.show(ui, |ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(width - 12.0, names + 60.0),
            Layout::top_down(Align::Center),
            |ui| {
                ui.set_min_size(Vec2::new(width - 12.0, names + 60.0));
                ui.spacing_mut().item_spacing.y = 2.0;
                kit::icon(ui, icons::DESKTOP, theme::ICON_CARD, theme::Tone::Plain);
                cards::strong(ui, name.as_str());
                kit::faint(ui, about);
                let (word, color) = match accepted {
                    true => ("Accepted", p.good),
                    false => ("Not accepted yet", p.soft),
                };
                let word = RichText::new(word).font(theme::regular(theme::SMALL));
                ui.add(Label::new(word.color(color)).truncate());
            },
        );
    });
}

fn fact(ui: &mut Ui, name: &str, about: &str) {
    ui.horizontal_top(|ui| {
        let down = Layout::top_down(Align::Min);
        ui.allocate_ui_with_layout(Vec2::new(NAME, 18.0), down, |ui| {
            ui.set_width(NAME);
            ui.add_space((theme::BODY - theme::SMALL).floor());
            kit::faint(ui, name);
        });
        let about = RichText::new(about).color(Palette::of(ui).text);
        ui.add(Label::new(about).wrap());
    });
}

fn answer(app: &mut App, ui: &mut Ui, takeover: &Takeover) {
    let Takeover {
        session, request, ..
    } = takeover;
    let p = Palette::of(ui);
    let (id, holder, to) = (request.id, &request.holder, &request.to);
    let (given, taken) = (request.holder_accepted, request.receiver_accepted);
    if given && taken {
        ui.horizontal_top(|ui| {
            kit::icon_in(ui, icons::HOURGLASS, theme::ICON, p.takeover);
            kit::note(
                ui,
                "Both machines accepted. It is moving now, which takes up to a minute.",
            );
        });
        return;
    }
    let is_sent = |action: &Action| match action {
        Action::AnswerRole { id: other, .. } | Action::CancelRole(other) => *other == id,
        _ => false,
    };
    let sending = app
        .is_pending_in(session, is_sent)
        .then_some("Your answer is on its way");
    let blocked = app.model.blocked().or(sending);
    let pin = cards::needs_pin(app, session);
    // In another session this machine can have another name, which is not known.
    let status = app.model.status.clone();
    let own = status.iter().flat_map(|status| &status.machines);
    let own = own.filter(|machine| machine.is_this);
    let own = own.map(|machine| &machine.name).next();
    let is_named = own == Some(holder) || own == Some(to);
    if request.is_side && !is_named {
        kit::note(
            ui,
            format!(
                "Accept it in {}, which this machine belongs to.",
                takeover.session_name
            ),
        );
        return;
    }
    let Some(own) = own.filter(|_| request.is_side) else {
        kit::note(ui, elsewhere(request, own));
        let withdraw = Button::new("Withdraw").icon(icons::X).blocked(blocked);
        let about = format!("Nothing changes, and the request ends.{pin}");
        if cards::press(ui, withdraw, &about) && cards::is_steady(app) {
            app.act_in(session, Action::CancelRole(id), Request::CancelRole { id });
        }
        return;
    };
    let (other, other_accepted) = match own == holder {
        true => (to, taken),
        false => (holder, given),
    };
    let mut allow = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let label = format!("Accept for {own}");
        let accept = Button::new(&label)
            .icon(icons::ARROWS_LEFT_RIGHT)
            .primary_in(p.takeover)
            .blocked(blocked);
        let about = match other_accepted {
            true => format!("{other} accepted already, so it moves at once.{pin}"),
            false => format!(
                "This is the answer of {own} only. Nothing moves until you accept it in murmur \
                 on {other} too.{pin}"
            ),
        };
        if cards::press(ui, accept, &about) {
            allow = Some(true);
        }
        let refuse = Button::new("Refuse").icon(icons::X).blocked(blocked);
        let about = "Nothing changes, and the request ends on both machines.";
        if cards::press(ui, refuse, about) {
            allow = Some(false);
        }
    });
    kit::note(
        ui,
        "An agent could have asked for this as well. Accept it only if you want it yourself.",
    );
    if let Some(allow) = allow.filter(|_| cards::is_steady(app)) {
        let action = Action::AnswerRole {
            id,
            to: to.clone(),
            role: role_name(request.role, &takeover.session_name),
            allow,
        };
        app.act_in(session, action, Request::AnswerRole { id, allow });
    }
}

/// Where an answer is still missing, if none can be given here.
fn elsewhere(request: &RoleRequest, own: Option<&Name>) -> String {
    let RoleRequest { holder, to, .. } = request;
    if request.holder_away {
        return format!(
            "{holder} cannot be reached and stays out of it. If it comes back, it finds {to} in \
             its place. Only you can accept this, on the page of {to}."
        );
    }
    let (given, taken) = (request.holder_accepted, request.receiver_accepted);
    let missing = match (given, taken) {
        (true, _) => to.to_string(),
        (_, true) => holder.to_string(),
        _ => format!("{holder} and on {to}"),
    };
    let is_done = |name: &Name| (name == holder && given) || (name == to && taken);
    match own.filter(|own| is_done(own)) {
        Some(own) => {
            format!("{own} accepted. Nothing moves until you accept it in murmur on {missing} too.")
        }
        None => format!("Accept it in murmur on {missing}. It cannot be accepted here."),
    }
}

/// Above every view, since it is open for a short time only.
pub fn bar(app: &mut App, ui: &mut Ui) {
    let all = all(app);
    let Some(first) = all.first() else {
        return;
    };
    let request = &first.request;
    let p = Palette::of(ui);
    let mut opened = false;
    if shell::is_narrow(ui.ctx()) {
        let count = (all.len() > 1).then(|| all.len().to_string());
        let (glyph, color) = (icons::ARROWS_LEFT_RIGHT, p.takeover);
        opened = waiting_line::row(ui, glyph, color, &title(first), count.as_deref());
        ui.add_space(theme::GAP);
    } else {
        let edge = Stroke::new(2.0, p.takeover);
        notice(ui, p.tint(p.takeover), edge, |ui| {
            ui.horizontal_top(|ui| {
                kit::icon_in(ui, icons::ARROWS_LEFT_RIGHT, theme::ICON_LIST, p.takeover);
                cards::strong(ui, &title(first));
            });
            let about = match request.holder_accepted && request.receiver_accepted {
                true => "It is moving now.".into(),
                false => format!(
                    "It would move there from {}. Nothing moves until you accept it.",
                    request.holder
                ),
            };
            kit::note(ui, about);
            let label = match all.len() - 1 {
                0 => "Look at it".to_owned(),
                more => format!("Look at it, {more} more"),
            };
            opened = ui.add(Button::new(&label).primary_in(p.takeover)).clicked();
        });
    }
    if opened {
        app.overlay = Some(Overlay::Takeover(request.id));
    }
}

/// Closes by itself once the request has ended.
pub fn overlay(app: &mut App, ui: &mut Ui, id: EntryId) -> Next {
    let Some(takeover) = all(app).into_iter().find(|one| one.request.id == id) else {
        return Next::Close;
    };
    if overlays::title(ui, "A machine takes over") {
        return Next::Close;
    }
    let room = ui.available_height();
    ScrollArea::vertical()
        .max_height(room)
        .min_scrolled_height(room)
        .show(ui, |ui| card(app, ui, &takeover));
    Next::Stay
}
