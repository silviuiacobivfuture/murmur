//! What a change would do, before the Human says yes: one that waits, and one
//! that they make themselves. The yes is for exactly what is shown.

use eframe::egui::Ui;
use murmur_proto::{ChangeInfo, NamedChange, Outcome};

use super::{Next, Overlay, pin};
use crate::{
    app::App,
    kit::{Answer, Ask, Asking, Change},
    people, text,
    views::changes::{self, Facts},
};

enum Of {
    Waiting {
        info: Box<ChangeInfo>,
        /// The ID of its room.
        room: String,
        /// It differs from what was shown before.
        is_again: bool,
    },
    Own(NamedChange, Box<Outcome>),
}

pub struct Sheet {
    of: Of,
    asking: Asking,
}

impl Sheet {
    pub fn waiting(info: ChangeInfo, room: String, is_again: bool) -> Self {
        Self {
            of: Of::Waiting {
                info: Box::new(info),
                room,
                is_again,
            },
            asking: Asking::default(),
        }
    }

    pub fn own(change: NamedChange, outcome: Outcome) -> Self {
        Self {
            of: Of::Own(change, Box::new(outcome)),
            asking: Asking::default(),
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let answer = self.ask(app, ui);
        match (answer, &self.of) {
            (None, _) => return Next::Stay,
            (Some(Answer::Later), _) | (Some(Answer::No), Of::Own(..)) => {}
            (Some(Answer::Offer), Of::Own(change, _)) => {
                let then = pin::Then::Propose(change.clone());
                app.overlay = Some(Overlay::Pin(pin::PinPrompt::set_then(then)));
            }
            (Some(Answer::Offer), Of::Waiting { info, room, .. }) => {
                let then = pin::Then::Look(info.id, room.clone());
                app.overlay = Some(Overlay::Pin(pin::PinPrompt::set_then(then)));
            }
            (Some(Answer::Yes), Of::Own(change, outcome)) => {
                app.make_change(change.clone(), outcome.seen.clone());
            }
            (Some(answer), Of::Waiting { info, room, .. }) => {
                app.answer_change((**info).clone(), room.clone(), answer == Answer::Yes);
            }
        }
        Next::Close
    }

    fn ask(&mut self, app: &App, ui: &mut Ui) -> Option<Answer> {
        let (info, room, is_again) = match &self.of {
            Of::Waiting {
                info,
                room,
                is_again,
            } => (Some(info), room.clone(), *is_again),
            Of::Own(..) => (None, app.here(), false),
        };
        let (change, outcome) = match &self.of {
            Of::Waiting { info, .. } => (info.change.as_ref(), info.outcome.as_ref()),
            Of::Own(change, outcome) => (Some(change), Some(&**outcome)),
        };
        let title = info.map_or_else(
            || "Change this?".to_owned(),
            |info| changes::wisher_in(app, &room, info),
        );
        let why = info.map(|info| text::clean(&info.why).trim().to_owned());
        let why = why.filter(|why| !why.is_empty());
        let closed = info.and_then(|info| info.blocked.as_ref());
        let again = "Something changed since you looked. This is what would happen now.";
        let mut ask = Ask {
            title: &title,
            why: why.as_deref(),
            is_agent: why.is_some(),
            yes: "Yes, change it",
            no: info.map(|_| "No"),
            first: is_again.then_some(again),
            failure: closed,
            ..Ask::default()
        };
        let (Some(change), Some(outcome)) = (change, outcome) else {
            ask.blocked = Some("This machine cannot show what you would allow");
            ask.help = closed
                .is_none()
                .then_some("Update murmur on this machine to see it, or say no.");
            return ask.show(ui, &mut self.asking);
        };
        let Facts {
            what,
            before,
            after,
            means,
            rest,
            is_trust,
            command,
        } = changes::facts(app, &room, change);
        let mut notes: Vec<_> = means.into_iter().collect();
        if is_trust {
            notes.push("This trusts every program on the machines of these agents.".into());
        }
        if app.is_here(&room) {
            notes.extend(last_of_project(app, change));
        }
        notes.extend(outcome.notes.iter().map(|note| text::clean(note)));
        let good = (!notes.is_empty()).then_some(("Good to know:", notes));
        let groups = |is_short| {
            let mut groups = changes::flows(app, &room, outcome, is_short);
            groups.extend(good.clone());
            groups
        };
        let (short, each) = (groups(true), groups(false));
        let count = |groups: &changes::Groups| -> usize {
            groups.iter().map(|(_, lines)| lines.len()).sum()
        };
        let is_shorter = count(&short) < count(&each);
        let (short, each) = (borrowed(&short), borrowed(&each));
        let (short, each) = (titled(&short), titled(&each));
        let rows = [Change {
            what: &what,
            from: before.as_deref().unwrap_or_default(),
            to: &after,
        }];
        ask.changes = &rows;
        ask.effects = if is_shorter { &short } else { &each };
        ask.each = if is_shorter { &each } else { &[] };
        ask.rest = rest.as_deref();
        if let Some(command) = &command {
            ask.code = Some(command);
            ask.yes = "Allow once";
            ask.no = ask.no.map(|_| "Deny");
        }
        let status = app.model.status.as_deref();
        let has_pin = status.is_some_and(|status| status.pin_set);
        let is_guest = status.and_then(people::guest).is_some();
        let needs_pin = outcome.loosens && app.is_here(&room) && !has_pin;
        ask.blocked = closed
            .map(|failure| failure.message.as_str())
            .or(app.model.blocked());
        if needs_pin {
            ask.blocked = Some("This room has no PIN");
            ask.failure = None;
            ask.help = Some(
                "More would pass without you. So it needs a PIN first, or any program here could \
                 allow it.",
            );
            ask.offer = (!is_guest).then_some("Set a PIN");
        }
        ask.show(ui, &mut self.asking)
    }
}

fn borrowed(groups: &changes::Groups) -> Vec<(&str, Vec<&str>)> {
    let groups = groups.iter();
    groups
        .map(|(title, lines)| (*title, lines.iter().map(String::as_str).collect()))
        .collect()
}

fn titled<'a>(groups: &'a [(&'a str, Vec<&'a str>)]) -> Vec<(&'a str, &'a [&'a str])> {
    let groups = groups.iter();
    groups
        .map(|(title, lines)| (*title, lines.as_slice()))
        .collect()
}

/// Without its last agent the room does not reach a project any more.
fn last_of_project(app: &App, change: &NamedChange) -> Option<String> {
    let murmur_proto::Change::Work { agent, project } = change else {
        return None;
    };
    let now = app.model.work_of(agent)?.project.as_deref()?;
    if project.as_ref().is_some_and(|to| to.key == now) {
        return None;
    }
    let all = app.model.settings()?.agents.iter();
    if all
        .filter(|one| one.project.as_deref() == Some(now))
        .count()
        > 1
    {
        return None;
    }
    let (tasks, them) = match app.tasks().iter().filter(|one| one.project == now).count() {
        0 => return None,
        1 => ("1 open task stays".to_owned(), "it"),
        open => (format!("{open} open tasks stay"), "them"),
    };
    Some(format!(
        "It is the last agent of {now}. {tasks} in Plane, and no agent here works on {them} any more."
    ))
}
