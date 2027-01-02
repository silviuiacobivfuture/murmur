//! The place of a task among the others: the goal that it belongs to, what comes before
//! it, and what can go wrong with it. And its text, taken apart into its fields.

use eframe::egui::{Ui, vec2};
use murmur_proto::{MAX_AFTER, Priority, Risk, TaskDraft, TaskInfo, TaskPlace, TaskPlan};

use super::task_times::Times;
use crate::{
    app::App,
    icons,
    kit::{self, Select, icon_button},
    text, theme,
};

/// What the Human writes about a task, besides what they do with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Writes {
    Text,
    Place,
}

impl Writes {
    pub const ALL: [Self; 2] = [Self::Text, Self::Place];

    pub fn icon(self) -> &'static str {
        match self {
            Self::Text => icons::PENCIL_SIMPLE,
            Self::Place => icons::STACK,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Text => "Change the text",
            Self::Place => "Goal, order, priority, time and risk",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Text => "What it is about, and when it is done.",
            Self::Place => {
                "What it belongs to, what comes before it, how important it is, when it is due, \
                 and what can go wrong."
            }
        }
    }
}

/// The parts of the text of a task, as murmur writes it (`task_text` in murmur-engine).
/// What somebody wrote in Plane in another way all goes to the first field.
pub fn read_text(title: &str, text: &str) -> TaskDraft {
    let cut = |text: &str, name: &str| -> (String, String) {
        let at = match text.starts_with(name) {
            true => Some(0),
            false => text.find(&format!("\n{name}")).map(|at| at + 1),
        };
        let parts = at.map(|at| (text[..at].trim(), text[at + name.len()..].trim()));
        let (before, after) = parts.unwrap_or((text.trim(), ""));
        (before.to_owned(), after.to_owned())
    };
    let (rest, not) = cut(text, "Not part of it: ");
    let (why, done_when) = cut(&rest, "Done when: ");
    TaskDraft {
        title: title.to_owned(),
        why: why.strip_prefix("Why: ").unwrap_or(&why).trim().to_owned(),
        done_when,
        not,
    }
}

#[derive(Default)]
pub struct Plan {
    pub is_goal: bool,
    part_of: Option<String>,
    after: Vec<String>,
    risk: Option<Risk>,
    priority: Priority,
    times: Times,
}

const CHOICES: [(Option<Risk>, &str, &str); 5] = [
    (None, "Nothing bad", "It begins without your yes."),
    (Some(Risk::Money), "Money can be lost", ""),
    (Some(Risk::PrivateData), "Private data can become known", ""),
    (Some(Risk::Access), "The wrong people can get in", ""),
    (Some(Risk::NoWayBack), "It cannot be undone", ""),
];

const PRIORITY: &str = "How important is it?";

impl Plan {
    pub fn of(place: &TaskPlace) -> Self {
        Self {
            is_goal: false,
            part_of: place.part_of.clone(),
            after: place.after.clone(),
            risk: place.careful,
            priority: place.priority,
            times: Times::of(&place.time),
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.is_goal
            && self.part_of.is_none()
            && self.after.is_empty()
            && self.risk.is_none()
            && self.priority.is_none()
            && self.times.is_empty()
    }

    /// `before` is how it is now. What is left out stays, so what was taken away is said.
    pub fn said(&self, before: Option<&TaskPlace>) -> TaskPlan {
        let had_after = before.is_some_and(|place| !place.after.is_empty());
        let had_risk = before.is_some_and(|place| place.careful.is_some());
        let time = before.map(|place| &place.time);
        let priority = before.map_or(Priority::None, |place| place.priority);
        TaskPlan {
            due: self.times.due(time),
            expect: self.times.expect(time),
            priority: Some(self.priority).filter(|one| *one != priority),
            goal: self.is_goal,
            part_of: self.part_of.clone(),
            after: (had_after || !self.after.is_empty()).then(|| self.after.clone()),
            risk: self.risk.or(had_risk.then_some(Risk::Nothing)),
            questions: Vec::new(),
        }
    }

    /// What was typed wrong.
    pub fn lacks(&self) -> Option<&'static str> {
        self.times.lacks()
    }

    /// The fields. `own` is the key of the task, and `None` for a new one.
    pub fn show(&mut self, app: &App, ui: &mut Ui, project: &str, own: Option<&str>) {
        let others = app.tasks().iter();
        let others = others.filter(|one| one.project == project && Some(one.key.as_str()) != own);
        let (goals, others): (Vec<_>, Vec<_>) = others.partition(|one| one.place.goal);
        if own.is_none() {
            let words = "This is a goal";
            if ui.checkbox(&mut self.is_goal, words).changed() {
                (self.part_of, self.after) = (None, Vec::new());
            }
            let about = "It takes several tasks. The lead plans them, and you finish the goal at \
                         the end.";
            kit::small(ui, about);
        }
        let options = Priority::ALL.map(|one| (one.word().to_owned(), String::new()));
        let now = Priority::ALL.iter().position(|one| *one == self.priority);
        if let Some(chosen) = choice(ui, PRIORITY, &options, now) {
            self.priority = Priority::ALL[chosen];
        }
        self.times.show(ui, self.is_goal);
        if self.is_goal {
            return;
        }
        if !goals.is_empty() {
            self.goal(ui, &goals);
        }
        if !others.is_empty() || !self.after.is_empty() {
            self.before(ui, &others);
        }
        let options = CHOICES.map(|(_, name, about)| (name.to_owned(), about.to_owned()));
        let now = CHOICES.iter().position(|(risk, ..)| *risk == self.risk);
        if let Some(chosen) = choice(ui, "What can go wrong?", &options, now) {
            self.risk = CHOICES[chosen].0;
        }
        if self.risk.is_some() {
            let words = "It is risky work then: you allow it before the work, and you finish it.";
            kit::note(ui, words);
        }
    }

    fn goal(&mut self, ui: &mut Ui, goals: &[&TaskInfo]) {
        let mut options = vec![("No goal".to_owned(), String::new())];
        options.extend(goals.iter().map(|one| named(one)));
        let of = |key: &String| goals.iter().position(|one| one.key == *key);
        let now = self.part_of.as_ref().and_then(of).map_or(0, |at| at + 1);
        if let Some(chosen) = choice(ui, "Part of a goal", &options, Some(now)) {
            self.part_of = chosen.checked_sub(1).map(|at| goals[at].key.clone());
        }
    }

    fn before(&mut self, ui: &mut Ui, others: &[&TaskInfo]) {
        let free = others.iter().filter(|one| !self.after.contains(&one.key));
        let free: Vec<_> = free.collect();
        let options: Vec<_> = free.iter().map(|one| named(one)).collect();
        let blocked = match (free.is_empty(), self.after.len() >= MAX_AFTER) {
            (true, _) => Some("There is no other open task"),
            (_, true) => Some("Eight are enough"),
            _ => None,
        };
        let label = "What has to be done before it?";
        let select = Select {
            id: "task after",
            name: "Add a task that comes before it",
            word: "Add a task",
            blocked,
        };
        if let Some(chosen) = beside(ui, label, |ui| select.show(ui, &options, None)) {
            self.after.push(free[chosen].key.clone());
        }
        let mut gone = None;
        for key in &self.after {
            let title = others.iter().find(|one| one.key == *key);
            let title = title.map_or_else(String::new, |one| text::plain_line(&one.title, 80));
            kit::controls(ui, |ui| {
                kit::right(ui, |ui| {
                    let name = format!("{key} does not have to come before it");
                    if icon_button(ui, icons::X, &name).clicked() {
                        gone = Some(key.clone());
                    }
                    let left = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
                    ui.with_layout(left, |ui| {
                        kit::small(ui, format!("{key} {title}"));
                    });
                });
            });
        }
        if let Some(gone) = gone {
            self.after.retain(|key| *key != gone);
        }
    }
}

fn named(task: &TaskInfo) -> (String, String) {
    (task.key.clone(), text::plain_line(&task.title, 80))
}

/// A name with its control at the right, or below it if there is no room.
fn beside<R>(ui: &mut Ui, label: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    let font = theme::medium(theme::SMALL);
    if theme::is_small(ui) {
        return ui
            .vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
                kit::text(ui, label, font, None);
                kit::controls(ui, control)
            })
            .inner;
    }
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let made = control(ui);
            let left = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
            ui.with_layout(left, |ui| kit::text(ui, label, font, None));
            made
        })
    })
}

fn choice(
    ui: &mut Ui,
    label: &str,
    options: &[(String, String)],
    now: Option<usize>,
) -> Option<usize> {
    let word = now.map_or("Choose", |now| &options[now].0);
    let select = Select {
        id: label,
        name: &format!("{label} {word}"),
        word,
        blocked: None,
    };
    beside(ui, label, |ui| select.show(ui, options, now))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_taken_apart_as_murmur_wrote_it() {
        let text = "Why: Many ask for it.\n\nDone when: - one\n- two\n\nNot part of it: refunds";
        let draft = read_text("A title", text);
        assert_eq!(draft.why, "Many ask for it.");
        assert_eq!(draft.done_when, "- one\n- two");
        assert_eq!(draft.not, "refunds");
        let other = read_text("A title", "Somebody wrote this.");
        assert_eq!(other.why, "Somebody wrote this.");
        assert!(other.done_when.is_empty() && other.not.is_empty());
    }

    #[test]
    fn only_what_changes_is_said_and_what_was_taken_away() {
        assert!(Plan::default().is_empty());
        let mut place = TaskPlace::default();
        assert_eq!(Plan::of(&place).said(Some(&place)), TaskPlan::default());
        place.after = vec!["SHOP-2".into()];
        place.careful = Some(Risk::Money);
        let said = Plan::default().said(Some(&place));
        assert_eq!(said.after, Some(Vec::new()));
        assert_eq!(said.risk, Some(Risk::Nothing));
        assert_eq!(said.priority, None);
        place.priority = Priority::High;
        let said = Plan::default().said(Some(&place));
        assert_eq!(said.priority, Some(Priority::None), "taken away");
        assert_eq!(Plan::of(&place).said(None).priority, Some(Priority::High));
    }

    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../murmur-web/page/views/task-sheet.js");
        for (_, name, _) in CHOICES {
            assert!(page.contains(&format!("'{name}'")), "{name}");
        }
        assert!(page.contains(PRIORITY));
        let page = include_str!("../../../murmur-web/page/views/task-proof.js");
        for one in Writes::ALL {
            assert!(page.contains(one.word()) && page.contains(one.about()));
        }
    }
}
