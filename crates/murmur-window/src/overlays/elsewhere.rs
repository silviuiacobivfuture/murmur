//! Another agent for a message that the router had, from all rooms of the Human.

use eframe::egui::{Id, ScrollArea, Ui};
use murmur_proto::RouteTarget;

use super::{Next, failure_lines};
use crate::{
    app::App,
    icons,
    kit::{self, Field, Row, row},
    text,
    theme::{self, Tone},
};

const LINE: f32 = 46.0;

fn about(one: &RouteTarget) -> String {
    let lead = one.leads.then(|| "lead".to_owned());
    let closed = (!one.is_open).then(|| "closed".to_owned());
    let title = (!one.title.is_empty()).then(|| text::one_line(&one.title, 60));
    let project = one
        .project
        .as_deref()
        .map(|project| text::one_line(project, 60));
    let all = [
        Some(one.room_name.to_string()),
        project,
        lead,
        closed,
        title,
    ];
    all.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

pub fn show(app: &mut App, ui: &mut Ui) -> Next {
    if super::title(ui, "Who gets it instead?") {
        return Next::Close;
    }
    let Some(open) = &mut app.router.talk.elsewhere else {
        return Next::Close;
    };
    kit::note(
        ui,
        "The agent that has it now loses it, if it did not read it yet.",
    );
    if let Some(failure) = &open.failure {
        failure_lines(ui, failure);
    }
    Field::new("elsewhere", "Agent, room or project")
        .icon(icons::MAGNIFYING_GLASS)
        .show(ui, &mut open.query);
    let Some(targets) = &open.targets else {
        if open.failure.is_none() {
            kit::loading(ui, "Looking at all your rooms");
        }
        return Next::Stay;
    };
    let query = open.query.trim().to_lowercase();
    let is_it = |one: &&RouteTarget| {
        let name = format!("{} {}", one.to, about(one)).to_lowercase();
        name.contains(&query)
    };
    let found: Vec<_> = targets.iter().filter(is_it).cloned().collect();
    if found.is_empty() {
        let words = match targets.is_empty() {
            true => "No agent of yours can get a message now",
            false => "No agent has this name",
        };
        kit::note(ui, words);
    }
    let mut chosen = None;
    let tallest = ui.ctx().content_rect().height() * 0.5;
    ScrollArea::vertical().max_height(tallest).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for one in &found {
            let (name, about) = (one.to.to_string(), about(one));
            let line = Row {
                id: Id::unique(("elsewhere", &one.room, &name)),
                height: theme::pressable(ui, LINE - 2.0),
                selected: false,
                bleed: 0.0,
                name: &format!("Send to {name}, {}", about.replace(" · ", ", ")),
            };
            let glyph = match one.leads {
                true => icons::CROWN,
                false => icons::ROBOT,
            };
            let response = row(ui, &line, |ui| {
                kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
                kit::text(ui, name, theme::medium(theme::BODY), None);
                kit::faint(ui, about);
            });
            if response.clicked() {
                chosen = Some(one.clone());
            }
        }
    });
    if let Some(one) = chosen {
        app.send_elsewhere(&one);
    }
    Next::Stay
}
