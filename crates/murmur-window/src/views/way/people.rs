//! Whoever works in a project, and on what. By name, and never by how much they did.

use eframe::egui::{Id, Ui};
use murmur_core::Address;
use murmur_proto::{FlowAgent, ProjectFlow, TaskFlows, WorkRole};

use crate::{
    app::App,
    icons,
    kit::{self, Button, Tall},
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, flows: &TaskFlows, flow: &ProjectFlow) {
    if flow.people.is_empty() {
        return;
    }
    let mut is_pressed = false;
    kit::section_title(ui, "Who works here", |ui| {
        let change = Button::new("Change").named("Change who works here");
        is_pressed = ui.add(change).clicked();
    });
    if is_pressed {
        app.open_section(ui.ctx(), "agents");
    }
    let lead = flows.lead.as_ref();
    if let Some(lead) = lead {
        let about = "Leads. Writes the tasks and gives them out";
        line(app, ui, lead, (icons::CROWN, Tone::Plain), about);
    }
    for one in &flow.people {
        if Some(&one.agent) == lead {
            continue;
        }
        let sign = match one.away {
            true => (icons::WIFI_SLASH, Tone::Plain),
            false => (icons::ROBOT, Tone::Agent),
        };
        line(app, ui, &one.agent, sign, &about(one));
    }
}

fn about(one: &FlowAgent) -> String {
    let roles = one.roles.iter().map(|role| match role {
        WorkRole::Worker => "Worker",
        WorkRole::Reviewer => "Reviewer",
    });
    let roles = roles.collect::<Vec<_>>().join(" and ");
    let roles = if roles.is_empty() {
        "No role yet"
    } else {
        &roles
    };
    let on = |word: &str, keys: &[String]| {
        (!keys.is_empty()).then(|| format!("{word} {}", keys.join(", ")))
    };
    let doing = [on("Works on", &one.doing), on("Reviews", &one.reviewing)];
    let doing = doing.into_iter().flatten().collect::<Vec<_>>().join(". ");
    let doing = match (one.away, doing.is_empty()) {
        (true, _) => "Cannot be reached now",
        (_, true) => "Has no task now",
        _ => &doing,
    };
    format!("{roles} · {doing}")
}

fn line(app: &mut App, ui: &mut Ui, who: &Address, glyph: (&str, Tone), about: &str) {
    let named = app.model.named_fully(who);
    let title = app.model.title(who);
    let row = Tall {
        id: Id::unique(("works here", who)),
        name: &format!("{title}, {who}, {about}"),
        glyph: Some(glyph),
        leads: true,
    };
    let response = kit::tall_row(ui, &row, |ui| {
        kit::agent_name(ui, &named, theme::medium(theme::BODY), "");
        kit::small(ui, about);
    });
    crate::moving::agent_shown(ui, response.rect, who);
    if response.clicked() {
        app.open_agent(who.clone());
    }
}
