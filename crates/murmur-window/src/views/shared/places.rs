//! Where borrowed rooms are shown among those of the Human: in Rooms, Chats and the Inbox.

use std::{collections::HashSet, sync::Arc};

use eframe::egui::{Id, Ui};

use super::{cards, kept, veil};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    looks::Whose,
    share::{Borrowed, How},
    text,
    theme::{self, Palette, Tone},
};

/// Cards in the Inbox that are shown at first, and how many more each time.
const FIRST: usize = 5;
const MORE: usize = 10;

/// What the row of a borrowed room says, in two lines.
fn about(one: &Borrowed) -> [String; 2] {
    let machines: Vec<_> = one
        .machines
        .iter()
        .map(|one| one.machine.as_str())
        .collect();
    let state = match one.how {
        How::Ended => "Access ended".into(),
        How::Away if machines.is_empty() => "Its machine cannot be reached now".into(),
        How::Away => format!("{} cannot be reached now", machines.join(", ")),
        How::Coming | How::Open => one.state(text::now()),
    };
    let mut more = vec![format!("room {}", one.room_name)];
    let (agents, waits) = (one.agents().len(), one.entries().len());
    if agents > 0 {
        more.push(text::plural(agents as u64, "agent", "agents"));
    }
    if waits > 0 {
        more.push(format!("{waits} waiting"));
    }
    [state, more.join(" · ")]
}

fn row(app: &mut App, ui: &mut Ui, one: &Borrowed) {
    let (title, [state, more]) = (one.title(), about(one));
    let name = format!("Open the {title}, {state}, {more}");
    let row = kit::Tall {
        id: Id::unique(("shared room", &one.key)),
        name: &name,
        glyph: None,
        leads: true,
    };
    let response = kit::tall_row(ui, &row, |ui| {
        ui.horizontal_top(|ui| {
            kit::who_icon(ui, Whose::Shared, theme::ICON_LIST);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let color = Palette::of(ui).shared;
                kit::text_in(ui, title, theme::medium(theme::BODY), color);
                kit::small(ui, state);
                kit::small(ui, more);
            });
        });
    });
    if response.clicked() {
        app.open_shared(&one.key, None);
    }
}

/// In the list of rooms there is more room for it than above the chats.
pub fn rows(app: &mut App, ui: &mut Ui, is_page: bool) {
    let all = app.shares.all_borrowed();
    if all.is_empty() {
        return;
    }
    match is_page {
        true => {
            kit::heading(ui, "In shared rooms");
            let words = "Somebody else gave you access to their agents for a time.";
            kit::note(ui, words);
        }
        false => drop(kit::small(ui, "In shared rooms")),
    }
    for one in &all {
        row(app, ui, one);
    }
    ui.add_space(8.0);
}

/// Cards of all borrowed rooms, apart from what waits for the Human's own agents.
pub fn inbox(app: &mut App, ui: &mut Ui) {
    let all = app.shares.all_borrowed();
    let (veiled, seen): (Vec<_>, Vec<_>) = all.iter().partition(|one| veil::is_over(app, one));
    let entries: Vec<_> = seen
        .into_iter()
        .flat_map(|one| one.entries().into_iter().map(move |entry| (one, entry)))
        .collect();
    let is_ended = |one: &&Arc<Borrowed>| one.is_ended();
    let ended: Vec<_> = all.iter().filter(is_ended).collect();
    let is_told = |one: &Arc<Borrowed>| {
        let is_sending = |to: &_| app.is_guest_sending(&one.key, to);
        !app.shares.lost(one, is_sending).is_empty()
            || app.shares.waits_in(&one.key).next().is_some()
    };
    let veiled: Vec<_> = veiled
        .into_iter()
        .filter(|one| !one.entries().is_empty())
        .collect();
    if entries.is_empty() && veiled.is_empty() && ended.is_empty() && !all.iter().any(is_told) {
        return;
    }
    let keys: HashSet<_> = entries.iter().map(|(one, _)| &one.key).collect();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        kit::line(ui, 24.0, |ui| {
            kit::who_icon(ui, Whose::Shared, theme::ICON_CARD);
            let color = Palette::of(ui).shared;
            kit::text_in(ui, "In shared rooms", theme::bold(theme::HEADING), color);
            if !entries.is_empty() {
                let font = theme::medium(theme::BODY);
                kit::text(ui, entries.len().to_string(), font, Some(Tone::Plain));
            }
        });
    });
    if let Some((one, _)) = entries.first() {
        let about = match keys.len() {
            1 => format!("{}. {}", one.title(), one.state(text::now())),
            _ => "Agents of other people. Each card says whose it is.".into(),
        };
        kit::indented(ui, theme::ICON_CARD + 10.0, |ui| kit::details(ui, about));
        ui.add_space(4.0);
    }
    for one in ended {
        over(app, ui, one);
    }
    for one in &all {
        kept::texts(app, ui, one);
        kept::waits(app, ui, one);
    }
    for one in veiled {
        veil::show(app, ui, one);
        ui.add_space(8.0);
    }
    let count = FIRST + app.shares.more;
    for (one, entry) in entries.iter().take(count) {
        kit::later(ui, |ui| cards::show(app, ui, one, entry));
        ui.add_space(8.0);
    }
    let left = entries.len().saturating_sub(count);
    if left > 0 && ui.add(Button::new(&format!("Show {left} more"))).clicked() {
        app.shares.more += MORE;
    }
    ui.add_space(12.0);
}

/// Stays until the Human has read it.
fn over(app: &mut App, ui: &mut Ui, one: &Arc<Borrowed>) {
    let owner = one.owner();
    let words = format!("Access to the room of {owner} ended");
    ui.horizontal_top(|ui| {
        let color = Palette::of(ui).shared;
        kit::icon_in(ui, icons::LOCK, theme::ICON_LIST, color);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            kit::two_lines(ui, &words);
            kit::small(ui, format!("room {}", one.room_name));
            kit::controls(ui, |ui| {
                if ui.add(Button::new("Look at it")).clicked() {
                    app.open_shared(&one.key, None);
                }
                let name = format!("OK, {}", words.replacen('A', "a", 1));
                let blocked = kept::blocks_leaving(app, one);
                let ok = Button::new("OK").named(&name).blocked(blocked);
                if ui.add(ok).clicked() {
                    app.leave_shared(&one.key);
                }
            });
        });
    });
}
