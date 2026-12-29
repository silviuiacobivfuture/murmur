//! Whom a conversation is with: how that agent is, where it works, and what can
//! be done with it besides writing.

use eframe::egui::Ui;
use murmur_core::Recipient;

use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, Entry},
    look,
    overlays::{Overlay, rename::Rename},
    people, text,
    theme::{self, Tone},
};

/// What a tooltip in the overview says, for those who have no mouse.
pub fn whereabouts(app: &App, ui: &mut Ui, with: &Recipient, alone: bool) {
    let Recipient::Agent(address) = with else {
        return;
    };
    let mut about = Vec::new();
    let named = app.model.named(address);
    let has_name = named.place.is_some_and(|place| place.agent.is_some());
    if alone && !has_name && named.title != address.agent.as_str() {
        about.push(with.to_string());
    }
    if let Some((machine, agent)) = app.model.agent(address) {
        about.extend(super::overview::place_of(app, address, agent));
        let running = super::fleet::subagents(machine, agent);
        about.extend(running.map(|running| format!("Subagents: {running}")));
    }
    if !about.is_empty() {
        // It belongs to the title.
        ui.add_space(if theme::is_small(ui) { -4.0 } else { -10.0 });
        kit::details(ui, about.join(" · "));
    }
}

/// Who is on the other side right now.
pub fn about(app: &mut App, ui: &mut Ui, with: &Recipient) {
    match with {
        Recipient::Agent(address) => {
            if let Some((machine, agent)) = app.model.agent(address) {
                let look = look::agent(agent.status, machine.online);
                kit::badge(ui, look.icon, &look.word, look.tone);
                people::badge(ui, machine);
            } else {
                kit::badge(ui, icons::WARNING, "Not enabled now", Tone::Warn);
            }
        }
        Recipient::Team(name) => {
            let teams = app.model.status.iter().flat_map(|s| &s.teams);
            let members: Vec<_> = teams
                .filter(|t| t.name == *name)
                .map(|t| t.members.len())
                .collect();
            let known = !members.is_empty();
            let label = text::plural(members.iter().sum::<usize>() as u64, "agent", "agents");
            if ui
                .add(Button::new(&label).icon(icons::USERS_THREE))
                .clicked()
            {
                match known {
                    true => app.open_team(name.clone()),
                    false => app.go(View::Teams),
                }
            }
        }
    }
}

/// What can be done besides writing.
pub fn menu(app: &mut App, ui: &mut Ui, with: &Recipient) {
    let blocked = app.model.blocked();
    let found = match with {
        Recipient::Agent(who) => app.model.agent(who),
        Recipient::Team(_) => None,
    };
    let theirs = found.and_then(|(machine, _)| people::theirs(machine));
    let rename = found.map(|(machine, agent)| Rename::agent(machine, agent));
    let mut entries = Vec::new();
    if rename.is_some() {
        entries.push(Entry {
            glyph: icons::PENCIL_SIMPLE,
            name: "Rename",
            about: "Its conversation, teams and settings stay.",
            blocked: blocked.or(theirs.as_deref()),
        });
    }
    if app.model.sorted.thread(with).is_some() {
        entries.push(Entry {
            glyph: icons::TRASH,
            name: "Remove conversation",
            about: "It comes back with a new message.",
            blocked,
        });
    }
    if entries.is_empty() {
        return;
    }
    let chosen = kit::action_menu(ui, "talk menu", &format!("More for {with}"), &entries);
    match (chosen, rename) {
        (Some(0), Some(rename)) => app.overlay = Some(Overlay::Rename(rename)),
        (Some(_), _) => app.remove_talk(with.clone(), false),
        (None, _) => {}
    }
}
