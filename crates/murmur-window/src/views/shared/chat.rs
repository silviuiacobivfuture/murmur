//! The chat with one agent of somebody else.

use std::sync::Arc;

use eframe::egui::{
    Frame, Id, Key, KeyboardShortcut, Margin, Modifiers, RichText, Role, ScrollArea, TextEdit, Ui,
    WidgetInfo,
};
use murmur_core::Address;
use murmur_proto::Typed;

use super::{acts, away, cards, doing, head, kept, said, sign_line, veil};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    looks::Whose,
    share::{Borrowed, How, To},
    theme::{self, Palette},
    views::{commands, composer, composer_phone, runs},
};

/// How high the field grows, and how large the sign before the text is.
pub const TALLEST: f32 = 180.0;
const SIGN: f32 = 18.0;

pub fn show(app: &mut App, ui: &mut Ui, one: &Arc<Borrowed>, who: &Address) {
    let owner = one.owner();
    let found = one.agent(who);
    let doing = found.map_or_else(|| "Not there now".into(), doing);
    let about = format!("Agent of {owner} · {doing}");
    head(app, ui, &who.to_string(), &about, |app, ui| {
        if let Some(agent) = found.filter(|_| one.may_write_to(who)) {
            acts::menu(app, ui, one, agent, who);
        }
    });
    sign_line(ui, one);
    kit::foot(ui, "composer", |ui| match one.may_write_to(who) {
        true => write(app, ui, one, who, found.is_some()),
        false => closed(ui, one, who),
    });
    ScrollArea::vertical()
        .id_salt(("shared with", &one.key, who))
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.set_max_width(ui.available_width() - 10.0);
            ui.add_space(4.0);
            messages(app, ui, one, who);
        });
}

fn messages(app: &mut App, ui: &mut Ui, one: &Arc<Borrowed>, who: &Address) {
    let machine = &who.machine;
    let is_there = one.agent(who).is_some();
    let is_veiled = veil::is_over(app, one);
    if is_there && !is_veiled {
        said::older(app, ui, one, Some(machine), false);
    }
    let all = app.shares.said_in(one, Some(who));
    for item in all.iter().rev() {
        said::line(app, ui, one, item, Some(who));
    }
    if is_there && one.may_write_to(who) {
        let seat = acts::seat(one, who);
        let runs = app.driving.state(&seat).map(|state| state.runs.clone());
        for run in runs.iter().flatten() {
            runs::draw(ui, run, false);
        }
    }
    away(ui, one);
    if !is_there && one.how == How::Open && one.is_open_on(machine) {
        let words =
            format!("{who} is not there any more. It has another name now, or it left the room.");
        kit::note(ui, words);
    }
    kept::texts(app, ui, one);
    kept::waits(app, ui, one);
    if is_veiled {
        return veil::show(app, ui, one);
    }
    for entry in one.entries().iter().filter(|entry| entry.who() == *who) {
        cards::show(app, ui, one, entry);
    }
    ui.add_space(4.0);
}

/// Why nothing can be written.
fn closed(ui: &mut Ui, one: &Borrowed, who: &Address) {
    let owner = one.owner();
    let words = match one.may_answer_for(who) {
        true => {
            format!("Only {owner} can write to this agent. You can answer its questions.")
        }
        false => format!("You can only view. {owner} writes, answers and decides."),
    };
    kit::well(ui, |ui| {
        ui.set_width(ui.available_width());
        kit::note(ui, words);
    });
}

fn write(app: &mut App, ui: &mut Ui, one: &Borrowed, who: &Address, is_there: bool) {
    let to = To::Agent(who.clone());
    let id = Id::unique(("shared composer", &one.key, who));
    let is_sending = app.is_guest_sending(&one.key, &to);
    let mut typed = app.shares.text_for(&one.key, &to).to_owned();
    let focused = ui.memory(|memory| memory.has_focus(id));
    let seat = acts::seat(one, who);
    let has_menu = is_there && typed.starts_with('/');
    let mut cursor = match has_menu && focused && app.overlay.is_none() {
        true => commands::keys(app, ui, &seat, &mut typed),
        false => None,
    };
    let mut send = focused
        && app.overlay.is_none()
        && ui.input_mut(|input| {
            input.modifiers.is_none() && input.consume_key(Modifiers::NONE, Key::Enter)
        });
    let why = match is_sending {
        true => Some("It is being sent".into()),
        false => app.not_now(one, Some(&who.machine)),
    };
    let why = why.or_else(|| (!is_there).then(|| "This agent is not there now".into()));
    let why = why.or_else(|| {
        let is_empty = typed.trim().is_empty();
        is_empty.then(|| "Write something first".into())
    });
    let why = why.or_else(|| {
        let is_command = matches!(murmur_proto::typed(&typed), Typed::Command { .. });
        let is_open = is_command && app.driving.state(&seat).is_none();
        is_open.then(|| "Asking which commands it has".into())
    });
    let whose = said::look(app, one, who).whose;
    let note = format!(
        "It works with the account of {}. Your name stands at the message.",
        one.owner()
    );
    let field = Field {
        id,
        hint: &format!("Write to {who}, for {}", one.owner()),
        name: &format!("Message to {who}, for {}", one.owner()),
        whose,
        enabled: !is_sending,
    };
    let button = Button::new("Send").icon(icons::PAPER_PLANE_RIGHT);
    let button = button.primary().tip("Enter").blocked(why.as_deref());
    let mut is_changed = cursor.is_some();
    if has_menu {
        let put = commands::show(app, ui, &seat, &mut typed);
        is_changed |= put.is_some();
        cursor = put.or(cursor);
    }
    if let Some(cursor) = cursor {
        composer::place_cursor(ui, id, cursor);
    }
    // The ring is outside of what the panel shows.
    ui.set_clip_rect(ui.clip_rect().expand(2.0));
    if theme::is_small(ui) {
        ui.spacing_mut().item_spacing.y = 4.0;
        kit::small(ui, note);
        let [_, right] = composer_phone::pill(ui, focused, false, whose, |ui| {
            is_changed |= field.show(ui, &mut typed, 1);
        });
        send |= composer_phone::beside(ui, right, |ui| ui.add(button.round())).clicked();
    } else {
        let p = Palette::of(ui);
        let entry = kit::entry(ui, focused).corner_radius(theme::ROUND);
        let entry = entry.fill(p.card).inner_margin(Margin {
            left: 14,
            right: 10,
            top: 10,
            bottom: 8,
        });
        let drawn = entry.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ScrollArea::vertical()
                .max_height(TALLEST)
                .show(ui, |ui| is_changed |= field.show(ui, &mut typed, 2));
            kit::small_controls(ui, |ui| {
                kit::right(ui, |ui| {
                    send |= ui.add(button.small()).clicked();
                    kit::faint(ui, note);
                });
            });
        });
        if !focused {
            kit::who_ring(ui, drawn.response.rect, theme::ROUND, whose);
        }
    }
    let sent = typed.clone();
    if is_changed {
        let label = || format!("Message to {who}");
        app.shares.write(&one.key, &to, typed, label);
    }
    if send && why.is_none() {
        match murmur_proto::typed(&sent) {
            Typed::Command { name, words } => {
                app.run_command(seat, name, words);
            }
            Typed::Text => app.write_shared(&one.key, who),
        }
    }
}

pub struct Field<'a> {
    pub id: Id,
    pub hint: &'a str,
    pub name: &'a str,
    pub whose: Whose,
    pub enabled: bool,
}

impl Field<'_> {
    /// Returns whether the text is another one now. While it is being sent it stays as it is,
    /// but the keys stay here: who writes on afterwards needs no click.
    pub fn show(&self, ui: &mut Ui, typed: &mut String, rows: usize) -> bool {
        let p = Palette::of(ui);
        let margin = Margin {
            left: SIGN as i8 + 8,
            ..Margin::ZERO
        };
        let newline = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);
        let response = TextEdit::multiline(typed)
            .id(self.id)
            .frame(Frame::NONE.inner_margin(margin))
            .hint_text(RichText::new(self.hint).color(p.faint))
            .font(theme::regular(theme::written(ui)))
            .desired_width(f32::INFINITY)
            .desired_rows(rows)
            .return_key(newline)
            .show(ui)
            .response
            .response;
        let middle = response.rect.top() + theme::LINE / 2.0;
        let at = eframe::egui::pos2(response.rect.left(), middle);
        let (align, font) = (eframe::egui::Align2::LEFT_CENTER, theme::icon(SIGN));
        let color = self.whose.color(&p);
        ui.painter().text(at, align, self.whose.icon(), font, color);
        let role = Role::MultilineTextInput;
        response.widget_info(|| WidgetInfo::labeled(role, self.enabled, self.name));
        self.enabled && response.changed()
    }
}
