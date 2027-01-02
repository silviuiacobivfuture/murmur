//! Whom a conversation is with: how that agent is, and where it works.

use eframe::egui::Ui;
use murmur_core::{EVERYBODY, Recipient};
use murmur_proto::{AgentInfo, AgentStatus, MachineInfo};

use super::map::WaitingAgents;
use crate::{
    app::App,
    icons,
    kit::{self, Button, Fact},
    look::{self, Look},
    names, text,
    theme::{self, Palette, Tone},
    whose::Named,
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

/// On a small window: the name, and below it how it is and where.
pub fn title(app: &mut App, ui: &mut Ui, with: &Recipient, named: &Named) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let font = theme::bold(theme::TITLE);
        let who = app.model.look_with(with);
        kit::line(ui, 30.0, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            kit::who_icon(ui, who.whose, theme::ICON_LIST);
            let color = who.whose.color(&Palette::of(ui));
            kit::text_in(ui, &named.title, font, color).on_hover_text(&named.title);
        });
        kit::line(ui, 18.0, |ui| {
            about(app, ui, with);
            if ui.available_width() > 64.0 {
                let machine = named.place.as_ref();
                let machine =
                    machine.map(|place| Fact::new(kit::machine_icon(place.is_this), place.words()));
                let all = Fact::owner(&who).into_iter().chain(machine);
                let all: Vec<_> = all.chain(place(app, with)).collect();
                let words: Vec<_> = all.iter().map(|fact| fact.word.clone()).collect();
                kit::facts(ui, &all, all.len()).on_hover_text(words.join(" · "));
            }
        });
    });
}

/// Who is on the other side right now.
pub fn about(app: &mut App, ui: &mut Ui, with: &Recipient) {
    match with {
        Recipient::Agent(address) => {
            if let Some((machine, agent)) = app.model.agent(address) {
                let look = state(app, &WaitingAgents::of(app), machine, agent);
                kit::badge(ui, look.icon, &look.word, look.tone);
            } else if app.model.is_gone(with) {
                kit::badge(ui, icons::PROHIBIT, "Removed", Tone::Plain);
            } else {
                kit::badge(ui, icons::WARNING, "Not enabled now", Tone::Warn);
            }
        }
        Recipient::Group(name) => {
            let label = text::plural(app.model.count_in(name) as u64, "agent", "agents");
            let agents = Button::new(&label).icon(icons::USERS_THREE);
            if ui.add(agents.tip(&app.model.about_group(name))).clicked() {
                app.open_section(ui.ctx(), "agents");
            }
        }
    }
}

/// How an agent is now, in the words of the chats.
pub fn state(app: &App, waiting: &WaitingAgents, machine: &MachineInfo, agent: &AgentInfo) -> Look {
    let who = names::address(machine, agent);
    let mut look = look::agent_of(machine, agent);
    if waiting.has(&app.here(), &who) {
        return Look {
            icon: icons::HAND_PALM,
            word: "Waiting for you".into(),
            tone: Tone::Warn,
        };
    }
    match agent.status {
        AgentStatus::Offline if agent.since > 0 => {
            let since = text::since(agent.since, text::now());
            look.word = format!("Offline since {since}").into();
        }
        _ if !machine.online => look.word = "Offline".into(),
        // One that stopped says so.
        AgentStatus::Idle if look.tone == Tone::Good => {
            (look.word, look.tone) = ("Ready".into(), Tone::Plain);
        }
        // The colour that it has elsewhere says here whose an agent is.
        AgentStatus::Working if look.tone == Tone::Agent => look.tone = Tone::Good,
        _ => {}
    }
    look
}

/// The room. Of several agents also what one types to reach them, and not twice the room.
pub fn place(app: &App, with: &Recipient) -> Vec<Fact> {
    match with {
        Recipient::Agent(_) => vec![room(app)],
        Recipient::Group(name) if name.as_str() == EVERYBODY => vec![Fact::word(with.to_string())],
        Recipient::Group(_) => vec![Fact::word(with.to_string()), room(app)],
    }
}

/// The shown room, as it stands beside a machine.
pub fn room(app: &App) -> Fact {
    Fact::new(icons::STACK, app.room_called(&app.here()))
}
