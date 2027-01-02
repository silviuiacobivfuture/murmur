//! What an owner sees of a room that they shared: the line above every view, and the
//! question before the access of somebody ends.

use eframe::egui::{Align, Label as Words, Layout, RichText, Role, Ui, WidgetInfo};
use murmur_core::Label;
use murmur_proto::{Request, ShareAsk, ShareInfo};

use super::violet;
use crate::{
    app::{App, View},
    kit::{self, Button},
    looks::Whose,
    overlays::{Overlay, ask_first::AskFirst},
    share::{Sharing, words},
    theme::{self, Palette},
};

/// More would take the place of what the Human came for.
const MAX_LINES: usize = 2;

pub fn line(app: &mut App, ui: &mut Ui) {
    if app.view == View::Shared {
        return;
    }
    // The Inbox has all rooms, and every other view only the shown one.
    let is_inbox = app.view == View::Home;
    let here = app.here();
    let all = app.shares.all_given().into_iter();
    let all = all.filter(|(room, _)| is_inbox || *room == here);
    let all: Vec<_> = all
        .map(|(room, share)| (room.to_owned(), share.clone()))
        .collect();
    let Some((last, _)) = all.last().cloned() else {
        return;
    };
    let is_named = is_inbox && app.rooms().len() > 1;
    let shown = match all.len() > MAX_LINES {
        true => MAX_LINES - 1,
        false => all.len(),
    };
    let drawn = ui.scope(|ui| {
        violet(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (room, share) in &all[..shown] {
                let place = match is_named {
                    true => format!(" in {}", app.room_called(room)),
                    false => String::new(),
                };
                let text = format!(
                    "{} {}{place}, {}",
                    words::person(share.human.as_ref()),
                    words::may(share.level),
                    words::time_of(share)
                );
                if one(ui, &text, true, |ui| end_button(app, ui, share, "End now")) {
                    ask_end(app, room, share);
                }
            }
            if all.len() > shown {
                let text = format!("{} more have access", all.len() - shown);
                let show = |ui: &mut Ui| ui.add(Button::new("Show all").small()).clicked();
                if one(ui, &text, false, show) {
                    if app.cannot_go(&last).is_none() {
                        app.open_room(ui.ctx(), &last);
                    }
                    app.open_section(ui.ctx(), "people");
                }
            }
        });
    });
    let name = "Who has access to this room";
    drawn
        .response
        .widget_info(|| WidgetInfo::labeled(Role::Group, true, name));
    ui.add_space(4.0);
}

/// Words that may wrap, with a button at their right.
fn one(ui: &mut Ui, words: &str, has_sign: bool, act: impl FnOnce(&mut Ui) -> bool) -> bool {
    let mut is_pressed = false;
    kit::small_controls(ui, |ui| {
        kit::right(ui, |ui| {
            is_pressed = act(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                match has_sign {
                    true => drop(kit::who_icon(ui, Whose::Shared, theme::ICON)),
                    false => ui.add_space(theme::ICON + 8.0),
                }
                let color = Palette::of(ui).shared;
                let words = RichText::new(words).font(theme::medium(theme::BODY));
                ui.add(Words::new(words.color(color)).wrap());
            });
        });
    });
    is_pressed
}

/// Returns whether it was pressed.
pub fn end_button(app: &App, ui: &mut Ui, share: &ShareInfo, label: &str) -> bool {
    let nameless = share.human.is_none();
    let nameless = nameless.then_some("This person has no name yet");
    let name = format!("End the access of {}", words::person(share.human.as_ref()));
    let blocked = app.model.blocked().or(nameless);
    let end = Button::new(label).small().named(&name).blocked(blocked);
    ui.add(end).clicked()
}

pub fn ask_end(app: &mut App, room: &str, share: &ShareInfo) {
    let Some(name) = share.human.clone() else {
        return;
    };
    let away = if app.is_here(room) {
        away(app, share)
    } else {
        Vec::new()
    };
    let mut lines = vec![
        format!("{name} stays in the room with “Own agents only”"),
        format!("What {name} read or sent cannot be taken back"),
        "Work that an agent began goes on. To stop it, stop the agent".into(),
    ];
    if !away.is_empty() {
        let away: Vec<_> = away.iter().map(Label::as_str).collect();
        lines.push(format!(
            "{} is offline and learns it when it is back. Until then it answers nobody",
            away.join(" and ")
        ));
    }
    lines.push("To give access again, you need your password".into());
    let request = Request::Share(ShareAsk::End { with: name.clone() });
    let action = Sharing::End(name.clone()).into();
    app.overlay = Some(Overlay::AskFirst(Box::new(AskFirst {
        effects: Some(("It counts at once:".into(), lines)),
        room: (!app.is_here(room)).then(|| room.to_owned()),
        ..AskFirst::new(
            format!("End the access of {name}?"),
            "End access now",
            action,
            request,
        )
    })));
}

/// The machines that do not hear of it now.
fn away(app: &App, share: &ShareInfo) -> Vec<Label> {
    let status = app.model.status.iter();
    let machines = status.flat_map(|status| &status.machines);
    let away = machines.filter(|one| !one.online && share.machines.contains(&one.name));
    away.map(|one| one.name.clone()).collect()
}
