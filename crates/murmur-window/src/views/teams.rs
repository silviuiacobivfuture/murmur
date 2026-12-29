//! Named groups of agents.

use eframe::egui::{Align, Layout, Ui, Vec2};
use murmur_core::{Address, Recipient};
use murmur_proto::{Request, TeamInfo};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, icon_button_if},
    look,
    overlays::{Overlay, confirm::Confirm, team::TeamEdit},
    people, text,
    theme::{self, Palette, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let blocked = app.model.blocked();
    let about = match status.teams.len() {
        0 => String::new(),
        count => text::plural(count as u64, "team", "teams"),
    };
    let small = theme::is_small(ui);
    super::header(app, ui, "Teams", &about, |app, ui| {
        let mut new = Button::new("New team").icon(icons::PLUS).primary();
        if small {
            new = new.icon_only().tip("New team");
        }
        if ui.add(new.blocked(blocked)).clicked() {
            app.overlay = Some(Overlay::Team(TeamEdit::new(None)));
        }
    });
    super::parts(app, ui, false);
    if status.teams.is_empty() {
        kit::empty(
            ui,
            icons::USERS_THREE,
            "No teams yet",
            "A team is a name for several agents on any machines. A message to @team reaches \
             all of them. Create one by choosing its first members.",
        );
        return;
    }
    kit::column(ui, "teams", f32::INFINITY, |ui| {
        const LEAST: f32 = 460.0;
        const GAP: f32 = 16.0;
        let all = ui.available_width();
        let count = ((all + GAP) / (LEAST + GAP)).floor().max(1.0);
        let width = (all - GAP * (count - 1.0)) / count;
        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        for teams in status.teams.chunks(count as usize) {
            ui.horizontal_top(|ui| {
                for team in teams {
                    let down = Layout::top_down(Align::Min);
                    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), down, |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing = Vec2::new(theme::GAP, 12.0);
                        ui.push_id(&team.name, |ui| {
                            kit::card_of_rows(ui, |ui| card(app, ui, team, blocked));
                        });
                    });
                }
            });
        }
    });
}

fn card(app: &mut App, ui: &mut Ui, team: &TeamInfo, blocked: Option<&str>) {
    let recipient = Recipient::Team(team.name.clone());
    let area = ui.max_rect();
    // The name gets the first line for itself where there is little room.
    let small = theme::is_small(ui);
    kit::controls(ui, |ui| {
        kit::icon(ui, icons::USERS_THREE, theme::ICON_CARD, Tone::Plain);
        kit::right(ui, |ui| {
            if !small {
                add(app, ui, team, blocked);
                write(app, ui, &recipient);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::heading(ui, &recipient.to_string());
                kit::faint(
                    ui,
                    text::plural(team.members.len() as u64, "agent", "agents"),
                );
            });
        });
    });
    if small {
        kit::controls(ui, |ui| {
            write(app, ui, &recipient);
            add(app, ui, team, blocked);
        });
    }
    for member in &team.members {
        kit::divider(ui);
        // The lines have more room inside than the parts of a card.
        ui.add_space(-6.0);
        ui.horizontal(|ui| {
            ui.set_height(theme::pressable(ui, 40.0));
            let state = app
                .model
                .agent(member)
                .map(|(machine, agent)| look::agent(agent.status, machine.online));
            let (glyph, word, tone) = match state {
                Some(look) => (look.icon, look.word, look.tone),
                None => (icons::WARNING, "Not enabled now".into(), Tone::Warn),
            };
            kit::icon(ui, glyph, theme::ICON_LIST, tone);
            let found = app.model.agent(member);
            let machine = found.map(|(machine, _)| machine);
            let theirs = machine.and_then(people::theirs);
            let of = people::of(machine.and_then(people::other));
            // The owner of the room decides about all of its teams.
            let fixed = theirs.filter(|_| app.model.guest().is_some());
            kit::right(ui, |ui| {
                ui.push_id(member, |ui| {
                    let name = format!("Remove {member} from this team");
                    let refused = blocked.or(fixed.as_deref());
                    if icon_button_if(ui, icons::TRASH, &name, refused).clicked() {
                        remove(app, team, member);
                    }
                });
                let tone = if tone == Tone::Warn {
                    tone
                } else {
                    Tone::Plain
                };
                kit::text(ui, word, theme::regular(theme::SMALL), Some(tone));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let named = app.model.named_fully(member);
                    kit::agent_name(ui, &named, theme::medium(theme::BODY), "");
                    if !of.is_empty() {
                        let guest = Palette::of(ui).guest;
                        kit::text_in(ui, of.trim_start(), theme::medium(theme::SMALL), guest);
                    }
                });
            });
        });
        ui.add_space(-6.0);
    }
    let area = area.with_max_y(ui.min_rect().bottom());
    super::overview::drop_target(app, ui, area.expand(15.0), &recipient);
}

fn write(app: &mut App, ui: &mut Ui, team: &Recipient) {
    let message = Button::new("Message").icon(icons::CHAT_TEXT);
    if ui.add(message).clicked() {
        app.open(team.clone());
    }
}

fn add(app: &mut App, ui: &mut Ui, team: &TeamInfo, blocked: Option<&str>) {
    let add = Button::new("Add agents").icon(icons::PLUS).blocked(blocked);
    if ui.add(add).clicked() {
        app.overlay = Some(Overlay::Team(TeamEdit::new(Some(team.name.clone()))));
    }
}

fn remove(app: &mut App, team: &TeamInfo, agent: &Address) {
    let action = Action::Team {
        team: team.name.clone(),
        agent: agent.clone(),
        member: false,
    };
    let request = Request::SetTeam {
        team: team.name.clone(),
        agent: agent.clone(),
        member: false,
    };
    if team.members.len() > 1 {
        app.act(action, request);
        return;
    }
    app.overlay = Some(Overlay::Confirm(Confirm::act(
        format!("Remove the last agent of @{}?", team.name),
        "A team exists while it has members, so this also removes the team. Its messages stay \
         in the history."
            .into(),
        "Remove team",
        action,
        request,
    )));
}
