//! What is connected to Plane, and disconnecting it.

use eframe::egui::{Label, RichText, Ui};
use murmur_proto::{PlaneAsk, PlaneInfo, PlaneProject, Request};

use super::{
    fields::setting,
    plane::{ask, in_words},
    plane_steps::what_is_sent,
    task::outside,
};
use crate::{
    action::Action,
    app::App,
    board::Part,
    icons,
    kit::{self, Answer, Ask, Asking, Button},
    overlays::{self, Next, Overlay},
    setup::{self, KEY_STEP, Wish},
    text::{self, one_line, plural},
    theme::{self, Tone},
};

/// The width of the names of facts.
const NAME: f32 = 128.0;

pub fn show(app: &mut App, ui: &mut Ui, plane: &PlaneInfo) {
    if let Some(problem) = &plane.problem {
        kit::block(ui, |ui| {
            let title = "Plane does not answer";
            kit::text(ui, title, theme::bold(theme::BODY), None);
            overlays::failure_lines(ui, problem);
        });
    }
    kit::block(ui, |ui| facts(ui, plane));
    part(ui, "Projects of your agents", |ui| used(app, ui));
    part(ui, "The key", |ui| key(app, ui, plane));
    what_is_sent(ui);
}

/// How much is checked in each project, in the settings.
pub fn checks(app: &mut App, ui: &mut Ui) {
    for project in app.task_projects().to_vec() {
        let name = format!("Checks of {}", one_line(&project.name, 40));
        let level = project.level.preset.word();
        let about = format!("{} in this room: {level}", project.key);
        let label = format!("Change the checks of {}", project.key);
        let button = Button::new("Change").named(&label);
        if setting(ui, &name, &about, |ui| ui.add(button).clicked()) {
            app.show_project(&project.key, Part::Checks);
        }
    }
}

fn part(ui: &mut Ui, title: &str, contents: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        kit::section_title(ui, title, |_| {});
        kit::block(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            contents(ui);
        });
    });
}

pub fn state(ui: &mut Ui, plane: &PlaneInfo) {
    match plane.problem {
        Some(_) => kit::badge(
            ui,
            icons::WARNING_CIRCLE,
            "Connected, with a problem",
            Tone::Bad,
        ),
        None => kit::badge(ui, icons::CHECK_CIRCLE, "Connected", Tone::Good),
    };
}

fn facts(ui: &mut Ui, plane: &PlaneInfo) {
    kit::controls(ui, |ui| {
        state(ui, plane);
        let page = setup::page(&plane.address, &plane.workspace);
        kit::right(ui, |ui| outside(ui, "Open Plane", &page));
    });
    let keepers = in_words(&plane.keepers);
    let asker = plane.asker.as_ref();
    let asker = asker.map_or(String::new(), |asker| format!(", to {asker}"));
    let seen = plane
        .at
        .map(|at| format!("{}{asker}", text::when(at, text::now())));
    let you = plane.you.as_ref().map(|you| one_line(&you.name, 60));
    let mut all = vec![
        ("Address", format!("{}/{}", plane.address, plane.workspace)),
        ("Account", one_line(&plane.account.name, 60)),
        (
            "You",
            you.unwrap_or("Not chosen. Every task from Plane waits for your yes".into()),
        ),
        (
            "The key is on",
            match keepers.is_empty() {
                true => "no machine. Type it again".into(),
                false => keepers,
            },
        ),
        ("Last answer", seen.unwrap_or("None yet".into())),
    ];
    if plane.unsent > 0 {
        let changes = plural(plane.unsent as u64, "change", "changes");
        all.push(("Not sent yet", changes));
    }
    ui.add_space(4.0);
    ui.spacing_mut().item_spacing.y = 8.0;
    for (name, words) in all {
        let value = |ui: &mut Ui| {
            let words = RichText::new(words).font(theme::regular(theme::BODY));
            ui.add(Label::new(words).wrap().selectable(true));
        };
        if theme::is_small(ui) {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                kit::faint(ui, name);
                value(ui);
            });
            continue;
        }
        ui.horizontal_top(|ui| {
            let left = ui.cursor().left();
            let font = theme::regular(theme::BODY);
            kit::text(ui, name, font, Some(Tone::Plain));
            ui.add_space((left + NAME + 4.0 - ui.cursor().left()).max(0.0));
            value(ui);
        });
    }
}

fn used(app: &mut App, ui: &mut Ui) {
    let settings = app.model.settings();
    let used = settings.map_or(Vec::new(), |settings| settings.projects.clone());
    for project in &used {
        ui.horizontal_wrapped(|ui| {
            let font = theme::bold(theme::BODY);
            kit::text(ui, &project.key, font, None);
            let name = one_line(&project.name, 60);
            kit::text(ui, name, theme::regular(theme::BODY), None);
            kit::faint(ui, format!("{} open", project.open));
        });
    }
    let change = match used.is_empty() {
        true => {
            kit::note(
                ui,
                "No agent has a project yet. Choose one for an agent, and turn tasks on in the \
                 room. The agent then gets tasks from it, and from no other.",
            );
            Button::new("Choose a project for an agent").primary()
        }
        false => Button::new("Change it in the room"),
    };
    if ui.add(change).clicked() {
        app.open_section(ui.ctx(), "agents");
    }
}

fn key(app: &mut App, ui: &mut Ui, plane: &PlaneInfo) {
    match app.board.setup.projects.clone() {
        Some(all) => {
            let is_wide = all.iter().any(|project| !project.connected);
            let title = match is_wide {
                true => "It also opens projects that no agent uses",
                false => "It opens only what your agents use",
            };
            kit::text(ui, title, theme::medium(theme::BODY), None);
            projects(app, ui, &all);
            if is_wide {
                kit::note(
                    ui,
                    "Your agents cannot reach these through murmur. But somebody who has the \
                     key can reach them. So take the account out of them in Plane.",
                );
            }
        }
        None => {
            kit::note(
                ui,
                "Check from time to time if it opens more than your agents need.",
            );
        }
    }
    if let Some(failure) = &app.board.setup.failure {
        overlays::failure_lines(ui, failure);
    }
    let guest = app.model.guest();
    let blocked = app.model.blocked().or(guest.as_deref());
    let is_busy = app.board.setup.busy.is_some();
    let waits = is_busy.then_some("It is on its way");
    ui.horizontal_wrapped(|ui| {
        let word = if is_busy {
            "Looking"
        } else {
            "Look what it opens"
        };
        if ui
            .add(Button::new(word).blocked(blocked.or(waits)))
            .clicked()
        {
            ask(app, Wish::Projects);
        }
        if ui
            .add(Button::new("Use another key").blocked(blocked))
            .clicked()
        {
            let setup = &mut app.board.setup;
            setup.again = true;
            setup.typed = setup::page(&plane.address, &plane.workspace);
            setup.go(KEY_STEP);
        }
        if ui
            .add(Button::new("Disconnect").danger().blocked(blocked))
            .clicked()
        {
            app.overlay = Some(Overlay::Disconnect(Asking::default()));
        }
    });
}

pub fn projects(app: &App, ui: &mut Ui, all: &[PlaneProject]) {
    for project in all {
        ui.horizontal_wrapped(|ui| {
            let (glyph, tone) = match project.writes {
                true => (icons::CHECK, Tone::Good),
                false => (icons::PROHIBIT, Tone::Plain),
            };
            kit::icon(ui, glyph, theme::ICON, tone);
            let name = one_line(&project.name, 60);
            kit::text(ui, name, theme::medium(theme::BODY), None);
            kit::faint(ui, &project.key);
            if !project.writes {
                kit::faint(ui, "only to read, agents cannot work there");
            }
            if project.connected {
                let agents = app.model.settings().into_iter().flat_map(|now| &now.agents);
                let uses = agents.filter(|one| one.project.as_ref() == Some(&project.key));
                let names: Vec<_> = uses.map(|one| app.model.words(&one.agent)).collect();
                let names = match names.is_empty() {
                    true => "another room".into(),
                    false => in_words(&names),
                };
                kit::faint(ui, format!("used by {names}"));
            }
        });
    }
}

/// What disconnecting does, before it happens.
pub fn disconnect(app: &mut App, ui: &mut Ui, asking: &mut Asking) -> Next {
    let status = app.model.status.clone();
    let Some(plane) = status.as_ref().and_then(|status| status.plane.as_ref()) else {
        return Next::Close;
    };
    let keepers = match plane.keepers.is_empty() {
        true => "every machine".into(),
        false => in_words(&plane.keepers),
    };
    let mut lines = vec![
        format!("The key is deleted on {keepers}."),
        "Your agents get no more tasks, and this list is empty.".into(),
    ];
    if plane.unsent > 0 {
        let changes = plural(plane.unsent as u64, "change", "changes");
        let are = if plane.unsent == 1 { "is" } else { "are" };
        lines.push(format!(
            "{changes} that Plane does not have yet {are} lost."
        ));
    }
    let lines: Vec<_> = lines.iter().map(String::as_str).collect();
    let page = setup::page(&plane.address, "settings/profile/api-tokens");
    let machines = status.iter().flat_map(|status| &status.machines);
    let own = machines.into_iter().find(|machine| machine.is_this);
    let own = own.map(|machine| machine.name.to_string());
    let rest = format!(
        "all tasks stay in Plane, as they are. Agents keep their projects. Delete the key in \
         Plane too: {page}"
    );
    let ask = Ask {
        title: "Disconnect Plane?",
        effects: &[("From then on:", &lines)],
        rest: Some(&rest),
        on: own.as_deref(),
        yes: "Disconnect",
        is_danger: true,
        blocked: app.model.blocked(),
        ..Ask::default()
    };
    match ask.show(ui, asking) {
        None => Next::Stay,
        Some(Answer::Yes) => {
            app.act(Action::PlaneOff, Request::Plane(PlaneAsk::Disconnect));
            Next::Close
        }
        Some(_) => Next::Close,
    }
}
