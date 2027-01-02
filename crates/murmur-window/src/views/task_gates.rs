//! One check of one task or goal: as the project says, on, off, or passed once. The page
//! has the same words in `gates.js`. Less than before needs the PIN.

use eframe::egui::{Label, RichText, Ui, vec2};
use murmur_proto::{Check, Finisher, GateSet, Level, Preset, Request, TaskAsk, TaskInfo};

use super::task::part;
use crate::{
    action::Action,
    app::App,
    flow,
    kit::{self, Select},
    overlays::{Overlay, ask_first::AskFirst, pin},
    theme,
};

const SETS: [Option<GateSet>; 4] = [
    None,
    Some(GateSet::On),
    Some(GateSet::Off),
    Some(GateSet::Once),
];
const NOTE: &str = "You decide what counts here. Your agents hear it at once. Less than before \
                    needs your PIN.";
const PAST: &str = "The task is past this check";
const MENU: f32 = 176.0;

fn word(set: Option<GateSet>) -> [&'static str; 2] {
    match set {
        None => ["As the project", "The task has the checks of its project."],
        Some(GateSet::On) => ["On", "It counts for this task, whatever the project says."],
        Some(GateSet::Off) => ["Off", "It does not count for this task."],
        Some(GateSet::Once) => [
            "Pass once",
            "Off until the task is past this check. Then it counts again.",
        ],
    }
}

fn is_on(set: Option<GateSet>, in_project: bool) -> bool {
    set.map_or(in_project, |set| set == GateSet::On)
}

/// For the task or goal with this key, or for the open tasks of a project.
fn ask(task: Option<&str>, project: Option<&str>, check: Check, set: Option<GateSet>) -> Request {
    Request::Task(TaskAsk::Gate {
        task: task.map(Into::into),
        project: project.map(Into::into),
        check,
        set,
    })
}

pub fn show(app: &mut App, ui: &mut Ui, task: &TaskInfo) {
    let Some(level) = app.project(&task.project).map(|one| one.level.clone()) else {
        return;
    };
    if !task.state.is_open() || level.preset == Preset::Off {
        return;
    }
    let is_pending =
        |action: &Action| matches!(action, Action::Level { key, .. } if *key == task.key);
    let is_busy = app.is_pending(is_pending);
    let is_guest = app.model.guest().is_some();
    let blocked = app
        .model
        .blocked()
        .or(is_guest.then_some("Only the owner of the room changes this"))
        .or(is_busy.then_some("The change is on its way"));
    let by_human = app.model.settings().map(|now| now.finisher) == Some(Finisher::Human);
    let name = match task.place.goal {
        true => "Checks of this goal",
        false => "Checks of this task",
    };
    let mut chosen = None;
    part(ui, name, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        kit::note(ui, NOTE);
        for check in Check::ALL {
            let in_project = in_project(&level, by_human, check);
            let is_past = !task.place.goal && check.is_past(task.state);
            let blocked = blocked.or(is_past.then_some(PAST));
            if let Some((now, next)) = line(ui, task, check, in_project, blocked) {
                chosen = Some((check, now, next, in_project));
            }
        }
    });
    if let Some((check, now, next, in_project)) = chosen {
        choose(app, task, check, (now, next), in_project);
    }
}

fn in_project(level: &Level, by_human: bool, check: Check) -> bool {
    level.on().contains(&check) || (by_human && check == Check::YouFinish)
}

type Chosen = (Option<GateSet>, Option<GateSet>);

/// What it was and what the Human chose, if they chose something else.
fn line(
    ui: &mut Ui,
    task: &TaskInfo,
    check: Check,
    in_project: bool,
    blocked: Option<&str>,
) -> Option<Chosen> {
    let found = task.place.gates.iter().find(|gate| gate.check == check);
    let now = found.map(|gate| gate.set);
    let (is_on, said) = (is_on(now, in_project), flow::said(check));
    let shown = match (now, is_on) {
        (None, true) => format!("{}: On", word(None)[0]),
        (None, false) => format!("{}: Off", word(None)[0]),
        (set, _) => word(set)[0].to_owned(),
    };
    let mut chosen = None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        let width = (ui.available_width() - MENU - 16.0).max(0.0);
        ui.allocate_ui(vec2(width, 0.0), |ui| {
            ui.set_width(width);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                kit::text(ui, check.word(), theme::medium(theme::BODY), None);
                let words = if is_on { said.does } else { said.without };
                let words = RichText::new(words).font(theme::regular(theme::SMALL));
                ui.add(Label::new(words).wrap());
            });
        });
        let options = SETS.map(|set| {
            let [name, about] = word(set);
            (name.to_owned(), about.to_owned())
        });
        let menu = Select {
            id: check.word(),
            name: &format!("{}: {shown}", check.word()),
            word: &shown,
            blocked,
        };
        let current = SETS.iter().position(|set| *set == now);
        let next = menu.show(ui, &options, current);
        chosen = next.and_then(|next| SETS.get(next)).copied();
    });
    chosen.map(|next| (now, next))
}

/// At once if it checks as much as before. Else the Human sees what ends.
fn choose(app: &mut App, task: &TaskInfo, check: Check, (now, next): Chosen, in_project: bool) {
    let (key, name) = (&task.key, check.word());
    let action = Action::Level {
        key: key.clone(),
        said: format!("{name}: {}, for {key}", word(next)[0]),
    };
    let request = ask(Some(key), None, check, next);
    if !is_on(now, in_project) || is_on(next, in_project) {
        app.act(action, request);
        return;
    }
    let mut lines = vec![flow::said(check).without.to_owned()];
    if task.place.goal {
        lines.push("This counts for all tasks of the goal.".into());
    }
    let title = format!("Check less for {key}?");
    let ask = AskFirst {
        changes: vec![[name.into(), word(now)[0].into(), word(next)[0].into()]],
        effects: Some(("What changes".into(), lines)),
        rest: Some("the other checks, and the other tasks of the project."),
        ..AskFirst::new(title, "Check less", action, request)
    };
    pin::before(app, Overlay::AskFirst(Box::new(ask)));
}

/// Each open task of a project that is not past it yet.
pub fn pass_once(app: &mut App, key: &str, check: Check) {
    let name = check.word();
    let action = Action::Level {
        key: key.to_owned(),
        said: format!("{name}: passed once in {key}"),
    };
    let once = Some(GateSet::Once);
    let request = ask(None, Some(key), check, once);
    let later = "This counts for the tasks that are open now. Later tasks have the check again.";
    let lines = vec![flow::said(check).without.to_owned(), later.into()];
    let title = format!("Let the open tasks of {key} pass this once?");
    let ask = AskFirst {
        changes: vec![[name.into(), "On".into(), word(once)[0].into()]],
        effects: Some(("What changes".into(), lines)),
        rest: Some("the checks of the project."),
        ..AskFirst::new(title, "Pass once", action, request)
    };
    pin::before(app, Overlay::AskFirst(Box::new(ask)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../murmur-web/page/flow/gates.js");
        for set in SETS {
            for words in word(set) {
                assert!(page.contains(&format!("'{words}'")), "{words}");
            }
        }
        for words in [
            NOTE,
            PAST,
            "Checks of this goal",
            "Checks of this task",
            "This counts for all tasks of the goal.",
            "This counts for the tasks that are open now. Later tasks have the check again.",
        ] {
            assert!(page.contains(words), "{words}");
        }
    }

    #[test]
    fn only_less_than_before_asks_first() {
        assert!(is_on(None, true) && !is_on(None, false));
        assert!(is_on(Some(GateSet::On), false));
        assert!(!is_on(Some(GateSet::Off), true) && !is_on(Some(GateSet::Once), true));
    }
}
