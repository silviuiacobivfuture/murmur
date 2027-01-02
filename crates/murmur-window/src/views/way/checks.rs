//! What murmur checks in one project: a level, or each check on its own, and the command
//! that has to end well. Less than before needs the PIN, and more does not.

use eframe::egui::{Id, Ui, vec2};
use murmur_proto::{Check, Finisher, Level, Preset, ProjectInfo, Request, TaskAsk};

use super::APART;
use crate::{
    action::Action,
    app::App,
    flow, icons,
    kit::{self, Button, Edited, Refused, Tall, ValueRow},
    overlays::{Overlay, ask_first::AskFirst, pin},
    theme::{self, Tone},
};

const MAX_COMMAND: usize = 400;

pub fn show(app: &mut App, ui: &mut Ui, key: &str) {
    let Some(project) = app.project(key).cloned() else {
        let title = "This project is not in the room";
        kit::empty(
            ui,
            icons::SHIELD_CHECK,
            title,
            "Give an agent this project first.",
        );
        ui.add_space(4.0);
        ui.vertical_centered(|ui| super::show_agents(app, ui, true));
        return;
    };
    let is_level =
        |action: &Action| matches!(action, Action::Level { key: busy, .. } if busy == key);
    let is_busy = app.is_pending(is_level);
    let is_guest = app.model.guest().is_some();
    let blocked = app
        .model
        .blocked()
        .or(is_guest.then_some("Only the owner of the room changes this"))
        .or(is_busy.then_some("The change is on its way"));
    kit::column(ui, "checks", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        levels(app, ui, &project, blocked);
        way(app, ui, &project);
        ui.add_space(APART);
        each(app, ui, &project, blocked);
        ui.add_space(APART);
        program(app, ui, &project, blocked);
        if project.level.preset != Preset::Off {
            ui.add_space(APART);
            super::pace::show(app, ui, &project, blocked);
        }
    });
}

fn levels(app: &mut App, ui: &mut Ui, project: &ProjectInfo, blocked: Option<&str>) {
    kit::section_title(ui, "How much murmur checks", |_| {});
    kit::note(
        ui,
        "More checks find more mistakes, and take more time. This counts for all machines of the \
         room.",
    );
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for preset in Preset::ALL {
            let is_now = project.level.preset == preset;
            let about = match preset {
                Preset::Own if !is_now => "Choose each check below.",
                other => other.about(),
            };
            let name = match is_now {
                true => format!("{}, chosen. {about}", preset.word()),
                false => format!("{}. {about}", preset.word()),
            };
            let glyph = match is_now {
                true => (icons::CHECK_CIRCLE, Tone::Accent),
                false => (icons::CIRCLE_DASHED, Tone::Plain),
            };
            let row = Tall {
                id: Id::unique(("level", &project.key, preset.word())),
                name: &name,
                glyph: Some(glyph),
                leads: false,
            };
            let mut response = kit::tall_row(ui, &row, |ui| {
                kit::text(ui, preset.word(), theme::medium(theme::BODY), None);
                kit::small(ui, about);
            });
            if let Some(reason) = blocked {
                response = response.on_hover_text(reason);
            }
            if response.clicked() && !is_now && blocked.is_none() {
                let checks = match preset {
                    Preset::Own => project.level.on(),
                    _ => Vec::new(),
                };
                choose(app, project, Level { preset, checks });
            }
        }
    });
}

/// Which states a task goes through then.
fn way(app: &App, ui: &mut Ui, project: &ProjectInfo) {
    if let Some(now) = app.model.settings() {
        kit::note(ui, now.rules_of(&project.key).way_words());
    }
}

fn each(app: &mut App, ui: &mut Ui, project: &ProjectInfo, blocked: Option<&str>) {
    kit::section_title(ui, "Each check", |_| {});
    kit::note(
        ui,
        match project.level.preset {
            Preset::Off => "All checks are off. Turn one on, and this becomes your own choice.",
            _ => "Turn one on or off, and this becomes your own choice.",
        },
    );
    let on = project.level.on();
    let finisher = app.model.settings().map(|now| now.finisher);
    let is_forced = finisher == Some(Finisher::Human) && project.level.preset != Preset::Off;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 16.0;
        for check in Check::ALL {
            let is_forced = is_forced && check == Check::YouFinish;
            line(
                app,
                ui,
                project,
                check,
                on.contains(&check),
                is_forced,
                blocked,
            );
        }
    });
}

fn line(
    app: &mut App,
    ui: &mut Ui,
    project: &ProjectInfo,
    check: Check,
    is_set: bool,
    is_forced: bool,
    blocked: Option<&str>,
) {
    const SWITCH: f32 = 84.0;
    let said = flow::said(check);
    let is_on = is_set || is_forced;
    let why = is_forced
        .then_some("It is set for the whole room")
        .or(blocked);
    let (mut is_turned, mut is_passed) = (false, false);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        let width = ui.available_width() - SWITCH - 16.0;
        ui.allocate_ui(vec2(width, 0.0), |ui| {
            ui.set_width(width);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                kit::text(ui, check.word(), theme::medium(theme::BODY), None);
                let words = if is_on { said.does } else { said.without };
                let words = eframe::egui::RichText::new(words).font(theme::regular(theme::SMALL));
                ui.add(eframe::egui::Label::new(words).wrap());
                if is_on && !is_forced {
                    kit::small(ui, format!("Costs: {}", said.cost));
                }
                if check == Check::Program && is_on && project.program.is_none() {
                    let word = "There is no command yet, so nothing is checked";
                    kit::sign(ui, icons::WARNING, word, Tone::Warn);
                }
                if is_set && why.is_none() {
                    let tip = "The tasks that are open now do not need it";
                    let once = Button::new("Pass once").small().tip(tip);
                    let named = format!("Pass once: {}", check.word());
                    is_passed = ui.add(once.named(&named)).clicked();
                }
                if is_forced {
                    kit::small(ui, "The room says so for all projects.");
                    if ui.add(Button::new("Open the room").small()).clicked() {
                        app.open_section(ui.ctx(), "tasks");
                    }
                }
            });
        });
        is_turned = kit::switch(ui, check.word(), is_on, why);
    });
    if is_passed {
        crate::views::task_gates::pass_once(app, &project.key, check);
    }
    if is_turned {
        choose(app, project, project.level.with(check, !is_set));
    }
}

fn set(key: &str, level: Option<Level>, program: Option<String>) -> Request {
    Request::Task(TaskAsk::Levels {
        project: Some(key.to_owned()),
        set: level,
        program,
    })
}

/// At once if it checks more. Else the Human sees what ends, and gives the PIN.
fn choose(app: &mut App, project: &ProjectInfo, next: Level) {
    let (key, before) = (&project.key, &project.level);
    let action = Action::Level {
        key: key.clone(),
        said: format!("Checks of {key}: {}", next.preset.word()),
    };
    let request = set(key, Some(next.clone()), None);
    if !next.is_looser_than(before) {
        app.act(action, request);
        return;
    }
    let on = next.on();
    let ends = before.on().into_iter().filter(|check| !on.contains(check));
    let ends = ends.map(|check| flow::said(check).without.to_owned());
    let mut lines: Vec<_> = ends.collect();
    if before.is_all_careful() && !next.is_all_careful() {
        let first = "Only risky tasks need your yes. The others begin without you.";
        lines.insert(0, first.into());
    }
    let is_off = next.preset == Preset::Off;
    let (title, yes, rest) = match is_off {
        true => (
            format!("Let agents work free in {key}?"),
            "Turn the checks off",
            "the tasks in Plane. You can turn the checks on again at any time.",
        ),
        false => (
            format!("Check less in {key}?"),
            "Check less",
            "the tasks themselves, and all other checks.",
        ),
    };
    let word = |level: &Level| level.preset.word().to_owned();
    let ask = AskFirst {
        changes: vec![["Checks".into(), word(before), word(&next)]],
        effects: Some(("What changes".into(), lines)),
        rest: Some(rest),
        ..AskFirst::new(title, yes, action, request)
    };
    pin::before(app, Overlay::AskFirst(Box::new(ask)));
}

fn program(app: &mut App, ui: &mut Ui, project: &ProjectInfo, blocked: Option<&str>) {
    kit::section_title(ui, "Check command", |_| {});
    kit::note(
        ui,
        "One command that shows whether the project still works, such as its tests. It counts \
         while “Program check” is on.",
    );
    let id = format!("program {}", project.key);
    let row = ValueRow {
        none: Some("None yet"),
        help: Some("Leave it empty to take it away. A change needs your PIN."),
        blocked,
        ..ValueRow::new(
            &id,
            "Command",
            project.program.as_deref().unwrap_or_default(),
        )
    };
    let check = |typed: &str| {
        (typed.chars().count() > MAX_COMMAND).then(|| Refused {
            what: "This is too long. Put it into a file, and write its name here.".into(),
            why: String::new(),
            instead: None,
        })
    };
    if let Some(Edited::Saved(typed)) = row.show(ui, check) {
        save(app, project, typed.trim());
    }
}

fn save(app: &mut App, project: &ProjectInfo, typed: &str) {
    let key = &project.key;
    let or_none = |text: &str| match text {
        "" => "None".to_owned(),
        text => text.to_owned(),
    };
    let before = or_none(project.program.as_deref().unwrap_or_default());
    let is_none = typed.is_empty();
    let (title, yes, said) = match is_none {
        true => (
            format!("Take the check command of {key} away?"),
            "Take it away",
            format!("{key} has no check command now"),
        ),
        false => (
            format!("Change the check command of {key}?"),
            "Use this command",
            format!("New check command for {key}"),
        ),
    };
    let lines: &[&str] = match is_none {
        true => &["No command has to end well any more."],
        false => &[
            "Each worker runs this command on its own machine before it finishes a task.",
            "It runs with the permissions of that agent.",
        ],
    };
    let lines = lines.iter().map(|line| (*line).to_owned()).collect();
    let action = Action::Level {
        key: key.clone(),
        said,
    };
    let request = set(key, None, Some(typed.to_owned()));
    let ask = AskFirst {
        changes: vec![["Check command".into(), before, or_none(typed)]],
        effects: Some(("What it means".into(), lines)),
        is_danger: is_none,
        ..AskFirst::new(title, yes, action, request)
    };
    pin::before(app, Overlay::AskFirst(Box::new(ask)));
}
