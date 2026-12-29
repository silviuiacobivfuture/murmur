//! What is connected to Plane, and disconnecting it.

use eframe::egui::{Label, RichText, Ui};
use murmur_proto::{PlaneAsk, PlaneInfo, PlaneProject, Request};

use super::{
    home,
    plane::{ask, in_words},
    plane_steps::what_is_sent,
    task::outside,
};
use crate::{
    action::Action,
    app::{App, View},
    icons,
    kit::{self, Answer, Ask, Asking, Button},
    overlays::{self, Next, Overlay},
    setup::{self, KEY_STEP, Wish},
    text::{self, one_line, plural},
    theme::{self, Palette, Tone},
};

/// The width of the names of facts.
const NAME: f32 = 128.0;

pub fn show(app: &mut App, ui: &mut Ui, plane: &PlaneInfo) {
    if let Some(problem) = &plane.problem {
        kit::notice(ui, Palette::of(ui).bad, |ui| {
            let title = "Plane does not answer";
            kit::text(ui, title, theme::bold(theme::BODY), None);
            overlays::failure_lines(ui, problem);
        });
    }
    kit::card(ui, |ui| facts(ui, plane));
    part(ui, "Projects of your teams", |ui| teams(app, ui));
    part(ui, "The key", |ui| key(app, ui, plane));
    what_is_sent(ui);
}

fn part(ui: &mut Ui, title: &str, contents: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        home::part(ui, title, |_| {});
        kit::card(ui, |ui| {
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

fn teams(app: &mut App, ui: &mut Ui) {
    let teams = app.model.status.iter().flat_map(|status| &status.teams);
    let projects = teams.flat_map(|team| {
        let settings = team.settings.iter();
        let projects = settings.flat_map(|settings| &settings.projects);
        projects.map(|project| (team.name.clone(), project.clone()))
    });
    let used: Vec<_> = projects.collect();
    for (team, project) in &used {
        ui.horizontal_wrapped(|ui| {
            let font = theme::bold(theme::BODY);
            kit::text(ui, format!("@{team}"), font, None);
            let name = one_line(&project.name, 60);
            kit::text(ui, name, theme::regular(theme::BODY), None);
            kit::faint(ui, format!("{} · {} open", project.key, project.open));
        });
    }
    let change = match used.is_empty() {
        true => {
            kit::note(
                ui,
                "No team has a project yet. Choose one in a team, and turn its tasks on. Agents \
                 then get tasks from it, and from no other.",
            );
            Button::new("Choose a project for a team").primary()
        }
        false => Button::new("Change in the teams"),
    };
    if ui.add(change).clicked() {
        app.go(View::Teams);
    }
}

fn key(app: &mut App, ui: &mut Ui, plane: &PlaneInfo) {
    match app.board.setup.projects.clone() {
        Some(all) => {
            let is_wide = all.iter().any(|project| !project.connected);
            let title = match is_wide {
                true => "It also opens projects that no team uses",
                false => "It opens only what your teams use",
            };
            kit::text(ui, title, theme::medium(theme::BODY), None);
            projects(app, ui, &all);
            if is_wide {
                kit::note(
                    ui,
                    "Your agents cannot reach these through murmur. Still, take the account out \
                     of them in Plane, in case the key gets lost.",
                );
            }
        }
        None => {
            kit::note(
                ui,
                "Look now and then whether it opens more than your teams need.",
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
                let teams = app.model.status.iter().flat_map(|status| &status.teams);
                let uses = teams.filter(|team| {
                    let settings = team.settings.as_ref();
                    settings.is_some_and(|s| s.projects.iter().any(|one| one.id == project.id))
                });
                let names: Vec<_> = uses.map(|team| format!("@{}", team.name)).collect();
                let names = match names.is_empty() {
                    true => "a team".into(),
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
        "all tasks stay in Plane, as they are. Teams keep their projects. Delete the key in \
         Plane too: {page}"
    );
    let ask = Ask {
        title: "Disconnect Plane?",
        effects: Some(("From then on:", &lines)),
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
