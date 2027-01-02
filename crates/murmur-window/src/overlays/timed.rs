//! An approval setting with an end: after a time, at a time, or with a task.

use eframe::egui::{Key, Ui};
use jiff::{Timestamp, civil::DateTime, tz::TimeZone};
use murmur_core::{Address, Label, Policy};
use murmur_proto::{ApprovalOf, Change, Ends, read_length, rule_words};

use super::{Next, focus_once};
use crate::{
    app::App,
    kit::{self, Checked, Refused, Select},
    look, text,
    views::fields::setting,
};

const WRONG_LENGTH: &str = "Write a time such as 90m, 2h or 3d";
const WRONG_TIME: &str = "Choose a time that comes, in the next year";
const NO_TASK: &str = "Choose a task first";
const NOTE: &str = "Then what was set before counts again. murmur tells you before the end.";
const POLICIES: [Policy; 4] = [Policy::Auto, Policy::Inbox, Policy::Ask, Policy::Block];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    After,
    At,
    Task,
}

const WAYS: [(Way, &str); 3] = [
    (Way::After, "After a time"),
    (Way::At, "At a time"),
    (Way::Task, "With a task"),
];

pub struct Timed {
    of: ApprovalOf<Address, Label>,
    policy: Policy,
    way: Way,
    after: String,
    at: String,
    task: Option<String>,
    focused: bool,
}

/// A local date and time such as 2027-01-05 18:30.
fn moment(typed: &str, zone: TimeZone) -> Option<u64> {
    let time: DateTime = typed.trim().parse().ok()?;
    let time: Timestamp = time.to_zoned_datetime(zone).ok()?.timestamp();
    u64::try_from(time.as_millisecond()).ok()
}

impl Timed {
    pub fn new(of: ApprovalOf<Address, Label>, policy: Policy) -> Self {
        Self {
            of,
            policy,
            way: Way::After,
            after: "2h".into(),
            at: String::new(),
            task: None,
            focused: false,
        }
    }

    fn ends(&self, now: u64) -> Result<Ends, &'static str> {
        let (ends, wrong) = match self.way {
            Way::After => {
                let minutes = read_length(&self.after).ok_or(WRONG_LENGTH)?;
                (Ends::After { minutes }, WRONG_LENGTH)
            }
            Way::At => {
                let at = moment(&self.at, TimeZone::system()).ok_or(WRONG_TIME)?;
                (Ends::At { at }, WRONG_TIME)
            }
            Way::Task => {
                let key = self.task.clone().ok_or(NO_TASK)?;
                (Ends::Task { key, id: None }, NO_TASK)
            }
        };
        ends.check(now).map_err(|_| wrong)?;
        Ok(ends)
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if super::title(ui, "A rule that ends by itself") {
            return Next::Close;
        }
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        kit::note(ui, rule_words(&self.of, self.policy));
        self.policy(ui);
        if let Some(way) = kit::segmented(ui, &WAYS, Some(self.way)) {
            (self.way, self.focused) = (way, false);
        }
        let ends = self.ends(text::now());
        let wrong = ends.as_ref().err().map(|what| Refused {
            what: (*what).into(),
            why: String::new(),
            instead: None,
        });
        match self.way {
            Way::After => {
                let field = Checked::new("timed after", "It ends after")
                    .help(Some("Such as 90m, 2h or 3d. It counts from your yes."))
                    .refused(wrong.as_ref())
                    .show(ui, &mut self.after);
                focus_once(&mut self.focused, &field);
            }
            Way::At => {
                let field = Checked::new("timed at", "It ends at")
                    .hint("2027-01-05 18:30")
                    .help(Some("In the time of this device."))
                    .refused(wrong.as_ref())
                    .show(ui, &mut self.at);
                focus_once(&mut self.focused, &field);
            }
            Way::Task => self.task(app, ui),
        }
        kit::note(ui, NOTE);
        let blocked = app.model.blocked().or(ends.as_ref().err().copied());
        let (pressed, next) = super::buttons(ui, "Go on", blocked);
        if (pressed || enter)
            && next == Next::Stay
            && blocked.is_none()
            && let Ok(ends) = ends
        {
            app.propose(Change::Timed {
                of: self.of.clone(),
                policy: self.policy,
                ends,
                before: None,
            });
            return Next::Close;
        }
        next
    }

    fn policy(&mut self, ui: &mut Ui) {
        let word = look::policy(self.policy).word;
        let options = POLICIES.map(|policy| {
            let about = look::explain_policy(policy).to_owned();
            (look::policy(policy).word.into_owned(), about)
        });
        let now = POLICIES.iter().position(|policy| *policy == self.policy);
        let about = look::explain_policy(self.policy);
        let chosen = setting(ui, "Messages", about, |ui| {
            let select = Select {
                id: "timed policy",
                name: &format!("Messages: {word}"),
                word: &word,
                blocked: None,
            };
            select.show(ui, &options, now)
        });
        if let Some(policy) = chosen.and_then(|at| POLICIES.get(at)) {
            self.policy = *policy;
        }
    }

    fn task(&mut self, app: &App, ui: &mut Ui) {
        let open = app.tasks().iter().filter(|task| task.state.is_open());
        let open: Vec<_> = open
            .map(|task| (task.key.clone(), text::plain_line(&task.title, 80)))
            .collect();
        let now = open
            .iter()
            .position(|(key, _)| self.task.as_ref() == Some(key));
        let about = "When this task is done or cancelled.";
        let chosen = setting(ui, "It ends with", about, |ui| {
            let word = self.task.as_deref();
            let select = Select {
                id: "timed task",
                name: &format!("Task: {}", word.unwrap_or("none yet")),
                word: word.unwrap_or("Choose a task"),
                blocked: open.is_empty().then_some("There is no open task"),
            };
            select.show(ui, &open, now)
        });
        if let Some((key, _)) = chosen.and_then(|at| open.get(at)) {
            self.task = Some(key.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_end_that_comes_can_be_sent() {
        let now = text::now();
        let mut sheet = Timed::new(ApprovalOf::Room, Policy::Auto);
        assert_eq!(sheet.ends(now), Ok(Ends::After { minutes: 120 }));
        for typed in ["", "soon", "0m", "400d"] {
            sheet.after = typed.into();
            assert_eq!(sheet.ends(now), Err(WRONG_LENGTH), "{typed}");
        }
        sheet.way = Way::At;
        for typed in [
            "",
            "18",
            "2001-01-01 10:00",
            "9000-01-01 10:00",
            "2027-02-30 10:00",
        ] {
            sheet.at = typed.into();
            assert_eq!(sheet.ends(now), Err(WRONG_TIME), "{typed}");
        }
        sheet.way = Way::Task;
        assert_eq!(sheet.ends(now), Err(NO_TASK));
        sheet.task = Some("SHOP-7".into());
        assert!(sheet.ends(now).is_ok());
    }

    /// An hour that the clocks skip has a moment too, and one that comes twice has one.
    #[test]
    fn a_typed_time_follows_the_clocks_of_the_place() {
        let zone = TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
        let at = |typed: &str| moment(typed, zone.clone()).unwrap();
        let hour = 3_600_000;
        let noon = at("2027-03-27 12:00");
        assert_eq!(at("2027-03-28 12:00") - noon, 23 * hour);
        assert_eq!(at("2027-03-28 02:30"), at("2027-03-28 03:30"));
        assert!(at("2027-10-31 02:30") < at("2027-10-31 03:00"));
    }

    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../murmur-web/page/limits/rules.js");
        for (_, word) in WAYS {
            assert!(page.contains(word), "{word}");
        }
        for words in [WRONG_LENGTH, WRONG_TIME, NO_TASK, NOTE] {
            assert!(page.contains(words), "{words}");
        }
    }
}
