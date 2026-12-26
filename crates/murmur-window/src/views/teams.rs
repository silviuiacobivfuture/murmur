//! Named groups of agents.

use eframe::egui::{Align, Layout, Ui};
use murmur_core::{Address, Recipient};
use murmur_proto::{Request, TeamInfo};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, icon_button},
    look,
    overlays::{Overlay, confirm::Confirm, team::TeamEdit},
    people, text,
    theme::{self, Tone},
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
    super::header(ui, "Teams", &about, |ui| {
        let new = Button::new("New team")
            .icon(icons::PLUS)
            .primary()
            .blocked(blocked);
        if ui.add(new).clicked() {
            app.overlay = Some(Overlay::Team(TeamEdit::new(None)));
        }
    });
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
    kit::column(ui, "teams", 820.0, |ui| {
        for team in &status.teams {
            ui.push_id(&team.name, |ui| {
                kit::card(ui, |ui| card(app, ui, team, blocked));
            });
            ui.add_space(4.0);
        }
    });
}

fn card(app: &mut App, ui: &mut Ui, team: &TeamInfo, blocked: Option<&str>) {
    let recipient = Recipient::Team(team.name.clone());
    let area = ui.max_rect();
    kit::line(ui, theme::CONTROL, |ui| {
        kit::icon(ui, icons::USERS_THREE, 20.0, Tone::Plain);
        kit::right(ui, |ui| {
            let add = Button::new("Add agents")
                .icon(icons::PLUS)
                .small()
                .blocked(blocked);
            if ui.add(add).clicked() {
                app.overlay = Some(Overlay::Team(TeamEdit::new(Some(team.name.clone()))));
            }
            if ui
                .add(Button::new("Message").icon(icons::CHAT_TEXT).small())
                .clicked()
            {
                app.open(recipient.clone());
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
    for member in &team.members {
        kit::divider(ui);
        ui.horizontal(|ui| {
            ui.set_height(40.0);
            let state = app
                .model
                .agent(member)
                .map(|(machine, agent)| look::agent(agent.status, machine.online));
            let (glyph, word, tone) = match state {
                Some(look) => (look.icon, look.word, look.tone),
                None => (icons::WARNING, "Not enabled now", Tone::Warn),
            };
            kit::icon(ui, glyph, 16.0, tone);
            let found = app.model.agent(member);
            let machine = found.map(|(machine, _)| machine);
            let theirs = machine.and_then(people::theirs);
            let of = people::of(machine.and_then(people::other));
            // The owner of the session decides about all of its teams.
            let fixed = theirs.filter(|_| app.model.guest().is_some());
            kit::right(ui, |ui| {
                ui.push_id(member, |ui| {
                    let name = format!("Remove {member} from this team");
                    ui.add_enabled_ui(blocked.is_none() && fixed.is_none(), |ui| {
                        if icon_button(ui, icons::X, &name).clicked() {
                            remove(app, team, member);
                        }
                    });
                });
                kit::text(ui, word, theme::regular(theme::SMALL), Some(tone));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::text(
                        ui,
                        app.model.title(member),
                        theme::medium(theme::BODY),
                        None,
                    );
                    kit::faint(ui, format!("{member}{of}"));
                });
            });
        });
    }
    let area = area.with_max_y(ui.min_rect().bottom());
    super::overview::drop_target(app, ui, area.expand(12.0), &recipient);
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
