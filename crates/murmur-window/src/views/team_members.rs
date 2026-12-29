//! Who is in a team, what each does, and what needs the Human's yes for it.

use eframe::egui::{Align, Layout, Ui};
use murmur_core::Address;
use murmur_proto::{
    ApprovalOf, MemberInfo, MemberRoles, Request, TeamInfo, TeamPatch, TeamRole, TeamSettings,
};

use super::team_page::{SELECT, approval_menu};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, icon_button_if},
    look,
    overlays::{Overlay, confirm::Confirm, team::TeamEdit},
    people,
    theme::{self, Palette, Tone},
};

const ROLES: [(TeamRole, &str); 2] = [
    (TeamRole::Worker, "worker"),
    (TeamRole::Reviewer, "reviewer"),
];

pub fn show(app: &mut App, ui: &mut Ui, team: &TeamInfo, now: &TeamSettings) {
    for member in &team.members {
        ui.push_id(member, |ui| one(app, ui, team, now, member));
        kit::divider(ui);
    }
    let add = Button::new("Add agents").icon(icons::PLUS);
    if ui.add(add.blocked(app.model.blocked())).clicked() {
        app.overlay = Some(Overlay::Team(TeamEdit::new(Some(team.name.clone()))));
    }
}

fn one(app: &mut App, ui: &mut Ui, team: &TeamInfo, now: &TeamSettings, member: &Address) {
    let blocked = app.model.blocked();
    let found = app.model.agent(member);
    let (glyph, word, tone) = match found {
        Some((machine, agent)) => {
            let look = look::agent(agent.status, machine.online);
            (look.icon, look.word, look.tone)
        }
        None => (icons::WARNING, "Not enabled now".into(), Tone::Warn),
    };
    let machine = found.map(|(machine, _)| machine);
    let of = people::of(machine.and_then(people::other));
    // The owner of the room decides about all of its teams.
    let theirs = machine.and_then(people::theirs);
    let fixed = theirs.filter(|_| app.model.guest().is_some());
    let mut is_removed = false;
    kit::controls(ui, |ui| {
        kit::icon(ui, glyph, theme::ICON_LIST, tone);
        kit::right(ui, |ui| {
            let name = format!("Remove {member} from this team");
            let refused = blocked.or(fixed.as_deref());
            is_removed = icon_button_if(ui, icons::TRASH, &name, refused).clicked();
            let tone = match tone {
                Tone::Warn => Tone::Warn,
                _ => Tone::Plain,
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
    if is_removed {
        remove(app, team, member);
    }
    let known = now.members.iter().find(|one| one.agent == *member);
    if known.is_some_and(|known| !known.counts) {
        kit::badge(ui, icons::CLOCK, "Waits for your yes on Home", Tone::Warn);
    }
    roles_and_approval(app, ui, team, member, known);
}

fn roles_and_approval(
    app: &mut App,
    ui: &mut Ui,
    team: &TeamInfo,
    member: &Address,
    known: Option<&MemberInfo>,
) {
    let blocked = app.model.blocked();
    let own = known.map_or(&[][..], |known| &known.roles);
    let approval = known.and_then(|known| known.approval);
    let chosen: Vec<_> = ROLES
        .iter()
        .filter(|(role, _)| own.contains(role))
        .map(|(_, name)| *name)
        .collect();
    let names = ROLES.map(|(_, name)| name);
    let mut pressed = None;
    ui.horizontal(|ui| {
        ui.set_height(theme::pressable(ui, 34.0));
        pressed = kit::role_choice(ui, &member.to_string(), &names, &chosen, blocked);
        let name = format!("Approvals for {member} in this team");
        let none = ("As the team", "What is set for the whole team.");
        let width = SELECT.min(ui.available_width());
        let of = ApprovalOf::Member {
            team: team.name.clone(),
            agent: member.clone(),
        };
        approval_menu(app, ui, (&name, width), approval, none, of);
    });
    if let Some((name, is_on)) = pressed {
        let is_wanted = |(role, one): &&(TeamRole, &str)| match *one == name {
            true => is_on,
            false => own.contains(role),
        };
        let roles = ROLES.iter().filter(is_wanted).map(|(role, _)| *role);
        let patch = TeamPatch {
            roles: vec![MemberRoles {
                agent: member.clone(),
                roles: roles.collect(),
            }],
            ..TeamPatch::default()
        };
        app.patch_team(&team.name, patch);
    }
}

fn remove(app: &mut App, team: &TeamInfo, agent: &Address) {
    // Before 0.4.0 a team is gone with its last member.
    if team.members.len() > 1 || team.settings.is_some() {
        app.set_member(&team.name, agent.clone(), false);
        return;
    }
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
