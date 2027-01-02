//! The account that this room uses, and the projects of the room.

use eframe::egui::{Checkbox, Label, RichText, Ui};
use murmur_proto::{Change, PlaneInfo, PlaneProject, ProjectInfo, ProjectRef};

use super::{
    fields::setting,
    plane::{ask, in_words},
    plane_accounts::Sheet,
    task::outside,
};
use crate::{
    app::App,
    board::Part,
    icons,
    kit::{self, Button},
    overlays,
    setup::{self, Setup, Wish},
    text::{self, one_line, plural},
    theme::{self, Tone},
};

/// The width of the names of facts.
const NAME: f32 = 128.0;

pub fn show(app: &mut App, ui: &mut Ui, plane: &PlaneInfo) {
    let is_here = plane.connection.is_some();
    if let Some(problem) = &plane.problem {
        kit::block(ui, |ui| {
            let title = problem_title(&problem.code);
            kit::text(ui, title, theme::bold(theme::BODY), None);
            overlays::failure_lines(ui, problem);
            if !is_here {
                type_it(app, ui, plane);
            }
        });
    }
    kit::block(ui, |ui| facts(ui, plane));
    if is_here {
        part(ui, "Projects of this room", |ui| projects_here(app, ui));
    }
}

fn problem_title(code: &str) -> &'static str {
    match code {
        "plane.key_lost" => "You need a new key",
        "plane.key_away" | "plane.no_key" => "The key is not here yet",
        _ => "Plane does not answer",
    }
}

/// The key comes by itself later, or the Human gives it once.
fn type_it(app: &mut App, ui: &mut Ui, plane: &PlaneInfo) {
    let blocked = app.model.blocked();
    let (mut types, mut ends) = (false, false);
    ui.horizontal_wrapped(|ui| {
        let button = Button::new("Type the key here").primary().blocked(blocked);
        types = ui.add(button).clicked();
        let button = Button::new("Use no account here").blocked(blocked);
        ends = ui.add(button).clicked();
    });
    if types {
        app.board.setup = Setup::key_for(&plane.address, &plane.workspace, None);
    } else if ends {
        app.overlay = Some(Sheet::use_here(None));
    }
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
    let called = plane.connection.as_ref();
    let called = called.map(|(_, name)| ("Called", name.to_string()));
    let mut all: Vec<_> = called.into_iter().collect();
    all.push(("Address", format!("{}/{}", plane.address, plane.workspace)));
    if !plane.account.name.is_empty() {
        all.push(("Account", one_line(&plane.account.name, 60)));
    }
    all.extend([
        (
            "You",
            you.unwrap_or("Not chosen. Every task from Plane waits for your yes".into()),
        ),
        (
            "The key is on",
            match keepers.is_empty() {
                true => "no machine that was on yet".into(),
                false => keepers,
            },
        ),
        ("Last answer", seen.unwrap_or("None yet".into())),
    ]);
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

fn is_used(app: &App, key: &str) -> bool {
    let mut agents = app.model.settings().into_iter().flat_map(|now| &now.agents);
    agents.any(|one| one.project.as_deref() == Some(key))
}

fn projects_here(app: &mut App, ui: &mut Ui) {
    let settings = app.model.settings();
    let used = settings.map_or(Vec::new(), |settings| settings.projects.clone());
    let all = app.board.setup.projects.clone();
    let is_picking = app.board.setup.picked.is_some();
    match &all {
        Some(all) if is_picking => pick(app, ui, all),
        _ => {
            for project in &used {
                ui.horizontal_wrapped(|ui| {
                    kit::text(ui, &project.key, theme::bold(theme::BODY), None);
                    let name = one_line(&project.name, 60);
                    kit::text(ui, name, theme::regular(theme::BODY), None);
                    kit::faint(ui, format!("{} open", project.open));
                    if !is_used(app, &project.key) {
                        kit::faint(ui, "no agent yet");
                    }
                });
                for lack in project.plane_lacks() {
                    kit::small(ui, lack);
                }
            }
            if used.is_empty() {
                kit::note(
                    ui,
                    "There is none yet. Choose them here, then give one to an agent, and turn \
                     tasks on in the room.",
                );
            }
        }
    }
    if let Some(all) = all.as_ref().filter(|_| !is_picking) {
        let is_wide = all
            .iter()
            .any(|one| used.iter().all(|used| used.id != one.id));
        let title = match is_wide {
            true => "The key also opens projects that this room does not use",
            false => "The key opens only what this room uses",
        };
        kit::text(ui, title, theme::medium(theme::BODY), None);
        projects(app, ui, all);
        // The Human works in many projects themselves, so there is nothing to take away.
        let plane = app.model.status.as_ref().and_then(|now| now.plane.as_ref());
        let is_own =
            plane.is_some_and(|now| now.you.as_ref().is_some_and(|you| you.id == now.account.id));
        if is_wide {
            kit::note(
                ui,
                match is_own {
                    true => "Your agents cannot reach these through murmur.",
                    false => {
                        "Your agents cannot reach these through murmur. But somebody who has the \
                         key can reach them. So take the account out of those that no room of \
                         yours uses."
                    }
                },
            );
        }
    }
    if let Some(failure) = &app.board.setup.failure {
        overlays::failure_lines(ui, failure);
    }
    match all.filter(|_| is_picking) {
        Some(all) => picked(app, ui, &all),
        None => ways(app, ui, &used),
    }
}

/// What can be done while nothing is being chosen.
fn ways(app: &mut App, ui: &mut Ui, used: &[ProjectInfo]) {
    let guest = app.model.guest();
    let blocked = app.model.blocked().or(guest.as_deref());
    let is_busy = app.board.setup.busy.is_some();
    let blocked = blocked.or(is_busy.then_some("It is on its way"));
    let mut choose = Button::new(if is_busy {
        "Looking"
    } else {
        "Choose the projects"
    })
    .blocked(blocked);
    if used.is_empty() {
        choose = choose.primary();
    }
    let (mut picks, mut gives, mut looks) = (false, false, false);
    ui.horizontal_wrapped(|ui| {
        picks = ui.add(choose).clicked();
        gives = ui.add(Button::new("Give one to an agent")).clicked();
        let look = Button::new("Look what the key opens").blocked(blocked);
        looks = ui.add(look).clicked();
    });
    if gives {
        app.open_section(ui.ctx(), "agents");
    } else if picks || looks {
        let now = used.iter().map(|one| one.id.clone()).collect();
        app.board.setup.picked = picks.then_some(now);
        ask(app, Wish::Projects);
    }
}

fn pick(app: &mut App, ui: &mut Ui, all: &[PlaneProject]) {
    for one in all {
        let is_used = is_used(app, &one.key);
        let Some(picked) = &mut app.board.setup.picked else {
            return;
        };
        let was = is_used || picked.contains(&one.id);
        let mut is = was;
        let why = match (one.writes, is_used) {
            (false, _) => ", only to read, agents cannot work there",
            (_, true) => ", an agent works in it",
            _ => "",
        };
        let words = format!("{} · {}{why}", one.key, one_line(&one.name, 60));
        let words = RichText::new(words).font(theme::regular(theme::BODY));
        ui.spacing_mut().interact_size.y = theme::control(ui);
        let is_open = one.writes && !is_used;
        ui.add_enabled(is_open, Checkbox::new(&mut is, words));
        if is && !was {
            picked.push(one.id.clone());
        } else if was && !is {
            picked.retain(|id| *id != one.id);
        }
    }
}

fn picked(app: &mut App, ui: &mut Ui, all: &[PlaneProject]) {
    let guest = app.model.guest();
    let blocked = app.model.blocked().or(guest.as_deref());
    let (mut saves, mut ends) = (false, false);
    ui.horizontal_wrapped(|ui| {
        let save = Button::new("Save").primary().blocked(blocked);
        saves = ui.add(save).clicked();
        ends = ui.add(Button::new("Cancel")).clicked();
    });
    if !saves && !ends {
        return;
    }
    let chosen = app.board.setup.picked.take().unwrap_or_default();
    if ends {
        return;
    }
    let all = all.iter().filter(|one| one.writes);
    let all = all.filter(|one| chosen.contains(&one.id) || is_used(app, &one.key));
    let projects = all.map(|one| ProjectRef {
        id: one.id.clone(),
        key: one.key.clone(),
        review: one.review.clone(),
    });
    let projects = projects.collect();
    app.board.setup.projects = None;
    app.propose(Change::Projects { projects });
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

#[cfg(test)]
mod tests {
    use murmur_proto::{PlanePart, ProjectInfo};

    #[test]
    fn the_page_has_the_same_words_for_what_is_missing() {
        let page = include_str!("../../../murmur-web/page/views/plane.js");
        let project = ProjectInfo {
            off: vec![PlanePart::Module, PlanePart::Estimate],
            missing: vec![murmur_proto::TaskState::Review],
            ..serde_json::from_str(
                r#"{"id": "p", "key": "SHOP", "name": "Shop", "review": null, "open": 0}"#,
            )
            .expect("a project of an older murmur")
        };
        let lacks = project.plane_lacks();
        assert_eq!(lacks.len(), 2);
        for lack in &lacks {
            let (words, _) = lack.split_once(": ").unwrap_or_default();
            assert!(page.contains(words), "{words}");
        }
        for part in project.off {
            assert!(page.contains(&format!("'{}'", part.word())), "{part:?}");
        }
    }
}
