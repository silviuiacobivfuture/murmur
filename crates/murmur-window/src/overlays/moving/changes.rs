//! What is different after an agent moved to another room.

use eframe::egui::Ui;
use murmur_core::{Address, PolicySource};
use murmur_proto::{MachineInfo, RoomInfo, TaskState};

use crate::{
    app::App,
    icons, kit, people,
    text::plural,
    theme::{self, Tone},
    threads,
    views::room_agents,
};

pub struct Change {
    pub glyph: &'static str,
    /// What it is about.
    pub name: String,
    /// What happens.
    pub about: String,
    pub is_warning: bool,
}

impl Change {
    pub fn show(&self, ui: &mut Ui) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let tone = if self.is_warning {
                Tone::Warn
            } else {
                Tone::Plain
            };
            ui.vertical(|ui| {
                ui.set_width(18.0);
                ui.add_space(1.0);
                kit::icon(ui, self.glyph, 18.0, tone);
            });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                kit::text(ui, &self.name, theme::medium(theme::BODY), None);
                kit::note(ui, &self.about);
            });
        });
    }
}

/// Messages to it that did not arrive yet.
pub fn open_messages(app: &App, who: &Address) -> usize {
    let is_its = |item: &&std::sync::Arc<murmur_proto::Item>| {
        let is_open = item.state.is_some_and(|state| !state.is_final());
        let message = threads::message(item).filter(|_| is_open);
        message.is_some_and(|message| app.model.names.receiver(message) == *who)
    };
    app.model.history.oldest_first().filter(is_its).count()
}

/// In the order in which they matter. The page says the same in `map/move.js`.
pub fn of(
    app: &App,
    who: &Address,
    machine: &MachineInfo,
    room: &RoomInfo,
    open: usize,
) -> Vec<Change> {
    let from = app.room_called(&app.here());
    let (to, on) = (&room.name, &machine.name);
    let mut all = Vec::new();
    let mut add = |is_warning, glyph, name: String, about: String| {
        all.push(Change {
            glyph,
            name,
            about,
            is_warning,
        });
    };
    if !machine.online {
        let about = format!(
            "The move waits until {on} is back, for up to 7 days. Until then you can take it back."
        );
        add(true, icons::WIFI_SLASH, format!("{on} is offline"), about);
    }
    if let Some(task) = room_agents::task_of(app, who) {
        let about = match task.state {
            TaskState::Review => "It waits for another reviewer.",
            _ => "It goes back to To do. Another agent can take it.",
        };
        let name = format!("Task {}", task.key);
        add(true, icons::CHECK_SQUARE, name, about.into());
    }
    if open > 0 {
        let name = plural(open as u64, "open message", "open messages");
        let about = "What did not reach it yet ends here.";
        add(true, icons::PAPER_PLANE_RIGHT, name, about.into());
    }
    let about = format!("They stay in {from}, where you can read them.");
    add(false, icons::CHAT_TEXT, "Chats".into(), about);
    if let Some(work) = app.model.work_of(who) {
        let project = work.project.as_ref().map(|key| format!("Project {key}"));
        let roles: Vec<_> = work.roles.iter().map(|role| role.word()).collect();
        let word = if project.is_some() { "role" } else { "Role" };
        let roles = (!roles.is_empty()).then(|| format!("{word} {}", roles.join(", ")));
        let name: Vec<_> = project.into_iter().chain(roles).collect();
        if !name.is_empty() {
            let about = format!("They end here. In {to} you choose them again.");
            add(false, icons::WRENCH, name.join(", "), about);
        }
    }
    let about = format!("Its own text stays here. The texts of {to} count there.");
    add(false, icons::FILE, "Context text".into(), about);
    let owner = people::owner(room);
    let about = match owner {
        Some(owner) => {
            format!("{owner} and the agents in {to}. They see its name and what it works on.")
        }
        None => {
            let agent = app.model.agent(who).map(|(_, agent)| agent);
            let has_own = agent.is_some_and(|one| one.policy.source == PolicySource::Agent);
            let own = match has_own {
                true => " Its own receive setting ends.",
                false => "",
            };
            format!(
                "The agents in {to}, and no more those in {from}.{own} What is set there for {on} \
                 counts."
            )
        }
    };
    let glyph = icons::SHIELD_CHECK;
    add(owner.is_some(), glyph, "Who can reach it".into(), about);
    let there = room.members.iter().find(|one| one.id == machine.id);
    let mut agents = there.into_iter().flat_map(|one| &one.agents);
    if agents.any(|agent| agent.name == who.agent) {
        let about = format!(
            "{to} has a {} on {on} already. murmur gives this one a free name.",
            who.agent
        );
        add(false, icons::PENCIL_SIMPLE, "Name".into(), about);
    }
    all
}

/// Why the lead is neither moved nor removed.
pub const LEAD_STAYS: &str = "It is the lead, and a room always has one";

/// murmur takes the lead from it only when it is gone.
pub(super) fn stays(ui: &mut Ui, title: &str) -> super::Next {
    if crate::overlays::title(ui, &format!("{title} stays here")) {
        return super::Next::Close;
    }
    let words =
        "If you close its Claude, murmur chooses another lead. Then you can move this agent.";
    kit::note(ui, format!("{LEAD_STAYS}. {words}"));
    super::cancel(ui)
}
