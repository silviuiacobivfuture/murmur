//! A borrowed room: what waits in it, its agents and what was said, and the chat with one
//! of them. It has nothing that the owner's machine would refuse.

mod acts;
mod cards;
pub(in crate::views) mod chat;
mod kept;
pub mod keys;
pub mod owner;
pub mod places;
mod said;
mod veil;

use std::sync::Arc;

use eframe::egui::{Align, CornerRadius, Frame, Id, Label, Layout, Margin, RichText, Ui};
use murmur_core::Address;
use murmur_proto::GuestAgent;

use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, icon_button},
    look,
    looks::Whose,
    share::{Borrowed, How, To},
    text,
    theme::{self, Palette, Tone},
};

/// How much of the colour the ground of the line has.
const GROUND: f32 = 0.14;
/// Messages that are shown at first, and how many more each time.
const FIRST_SAID: usize = 6;
const MORE_SAID: usize = 20;

pub use self::acts::{rename, set_policy};

pub fn show(app: &mut App, ui: &mut Ui) {
    let open = app.shares.open.clone();
    let one = open.as_ref().and_then(|open| app.shares.one(&open.key));
    let (Some(one), Some(open)) = (one.cloned(), &open) else {
        return gone(app, ui);
    };
    match &open.agent {
        _ if one.is_ended() => ended(app, ui, &one),
        Some(who) => chat::show(app, ui, &one, who),
        None => room(app, ui, &one),
    }
}

fn gone(app: &mut App, ui: &mut Ui) {
    let help = "Its owner ended it, or this window was opened again.";
    let title = "This room is not shared with you";
    kit::empty(ui, icons::USER_CHECK, title, help);
    ui.vertical_centered(|ui| {
        if ui.add(Button::new("Rooms").primary()).clicked() {
            app.go(View::Rooms);
        }
    });
}

fn head(
    app: &mut App,
    ui: &mut Ui,
    title: &str,
    about: &str,
    more: impl FnOnce(&mut App, &mut Ui),
) {
    kit::controls(ui, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "Back").clicked() {
            app.go_back();
        }
        kit::right(ui, |ui| {
            more(app, ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let color = Palette::of(ui).shared;
                kit::text_in(ui, title, theme::bold(theme::PAGE), color);
            });
        });
    });
    kit::indented(ui, theme::control(ui) + 4.0, |ui| kit::small(ui, about));
}

/// Something in violet, on a ground of that.
pub fn violet<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let p = Palette::of(ui);
    Frame::new()
        .fill(p.page.lerp_to_gamma(p.shared, GROUND))
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        })
        .inner
}

/// A sign and words in violet, which may take several lines.
pub fn violet_words(ui: &mut Ui, words: &str, size: f32) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let sign = if size < theme::BODY {
            14.0
        } else {
            theme::ICON
        };
        kit::who_icon(ui, Whose::Shared, sign);
        let color = Palette::of(ui).shared;
        let words = RichText::new(words).font(theme::medium(size)).color(color);
        ui.add(Label::new(words).wrap());
    });
}

/// Above everything else: whose room it is, what may be done, and for how long.
fn sign_line(ui: &mut Ui, one: &Borrowed) {
    let words = format!("{}. {}", one.title(), one.state(text::now()));
    violet(ui, |ui| violet_words(ui, &words, theme::BODY));
}

/// What cannot be reached, if there is something.
fn away(ui: &mut Ui, one: &Borrowed) {
    if one.how == How::Coming {
        let words = format!("Looking at the machines of {}", one.owner());
        kit::sign(ui, icons::HOURGLASS, &words, Tone::Plain);
    }
    let away = one.away();
    if away.is_empty() || one.is_ended() {
        return;
    }
    let back = if away.len() == 1 { "it is" } else { "they are" };
    let kept = match one.may_write() {
        true => " What you write here is kept.",
        false => "",
    };
    let words = format!(
        "{} cannot be reached now. You can see and do nothing there until {back} back.{kept}",
        away.join(" and ")
    );
    kit::sign(ui, icons::WIFI_SLASH, &words, Tone::Warn);
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(8.0);
    kit::heading(ui, title);
}

fn room(app: &mut App, ui: &mut Ui, one: &Arc<Borrowed>) {
    let machines: Vec<_> = one
        .machines
        .iter()
        .map(|one| one.machine.as_str())
        .collect();
    let about = format!("room {} · {}", one.room_name, machines.join(", "));
    head(app, ui, &one.title(), &about, |_, _| {});
    sign_line(ui, one);
    ui.add_space(4.0);
    let owner = one.owner();
    kit::column(ui, "shared", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        away(ui, one);
        kept::texts(app, ui, one);
        kept::waits(app, ui, one);
        let is_veiled = veil::is_over(app, one);
        let entries = one.entries();
        if is_veiled {
            veil::show(app, ui, one);
        } else if !entries.is_empty() {
            let title = match one.may_answer() {
                true => format!("Waits for you and {owner}"),
                false => format!("Waits for {owner}"),
            };
            section(ui, &title);
            for (index, entry) in entries.iter().enumerate() {
                match index {
                    0 => cards::show(app, ui, one, entry),
                    _ => kit::later(ui, |ui| cards::show(app, ui, one, entry)),
                }
            }
        } else if one.how == How::Open {
            kit::line(ui, 24.0, |ui| {
                kit::icon(ui, icons::CHECK_CIRCLE, theme::ICON_LIST, Tone::Good);
                let font = theme::medium(theme::BODY);
                kit::text(ui, "Nothing waits in this room", font, None);
            });
        }
        let agents = one.agents();
        if !agents.is_empty() {
            section(ui, &format!("Agents of {owner}"));
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (agent, who) in &agents {
                    agent_row(app, ui, one, agent, who);
                }
            });
        } else if one.how == How::Open {
            kit::note(ui, format!("{owner} has no agent there now."));
        }
        let all = app.shares.said_in(one, None);
        if !all.is_empty() {
            section(ui, "Latest messages");
            let count = FIRST_SAID + app.shares.said;
            for item in all.iter().take(count) {
                said::line(app, ui, one, item, None);
            }
            if said::older(app, ui, one, None, all.len() > count) {
                app.shares.said += MORE_SAID;
            }
        }
        ui.add_space(16.0);
    });
}

/// What it does, and since when.
fn doing(agent: &GuestAgent) -> String {
    let state = look::agent(agent.status, true).word;
    let state = text::lasting(&state, agent.since, text::now());
    match text::one_line(&agent.activity, 120) {
        activity if activity.is_empty() => state,
        activity => format!("{state} · {activity}"),
    }
}

fn agent_row(app: &mut App, ui: &mut Ui, one: &Borrowed, agent: &GuestAgent, who: &Address) {
    let title = match text::one_line(&agent.title, 80) {
        empty if empty.is_empty() => agent.name.to_string(),
        title => title,
    };
    let draft = app.shares.text_for(&one.key, &To::Agent(who.clone()));
    let about = match draft.trim() {
        "" => doing(agent),
        draft => format!("Draft: {}", text::one_line(draft, 80)),
    };
    let name = format!("Open {title}, {who}, agent of {}, {about}", one.owner());
    let seen = look::agent(agent.status, true);
    let row = kit::Tall {
        id: Id::unique(("shared agent", &one.key, who)),
        name: &name,
        glyph: Some((seen.icon, seen.tone)),
        leads: true,
    };
    let response = kit::tall_row(ui, &row, |ui| {
        kit::line(ui, 20.0, |ui| {
            let color = Palette::of(ui).shared;
            kit::text_in(ui, &title, theme::medium(theme::BODY), color);
            kit::icon(ui, icons::LAPTOP, 14.0, Tone::Plain);
            let place = match title == agent.name.as_str() {
                true => who.machine.to_string(),
                false => who.to_string(),
            };
            kit::small(ui, place);
        });
        kit::small(ui, about);
    });
    if response.clicked() {
        app.open_shared(&one.key, Some(who.clone()));
    }
}

fn ended(app: &mut App, ui: &mut Ui, one: &Arc<Borrowed>) {
    let owner = one.owner();
    let about = format!("room {}", one.room_name);
    head(app, ui, &one.title(), &about, |_, _| {});
    kit::column(ui, "shared", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        kit::block(ui, |ui| {
            kit::line(ui, 24.0, |ui| {
                let color = Palette::of(ui).shared;
                kit::icon_in(ui, icons::LOCK, theme::ICON_LIST, color);
                kit::heading(ui, "Access ended");
            });
            let why = match one.is_over(text::now()) {
                true => format!("The time that {owner} gave you is over."),
                false => {
                    format!("{owner} ended your access to the room {}.", one.room_name)
                }
            };
            kit::note(
                ui,
                format!("{why} You do not see the agents of {owner} any more."),
            );
            kit::note(
                ui,
                format!(
                    "Your own agents in this room stay. If you still need access, ask {owner}."
                ),
            );
        });
        kept::texts(app, ui, one);
        let blocked = kept::blocks_leaving(app, one);
        let ok = Button::new("OK").primary().blocked(blocked);
        if ui.add(ok).clicked() {
            app.leave_shared(&one.key);
        }
    });
}
