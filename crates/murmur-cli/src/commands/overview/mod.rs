//! Everything in one look, for a person at a terminal: whose room it is, what
//! waits for the Human, the machines with their agents, and what is wrong. The
//! live view shows the same rows and lets the Human choose one.

mod line;
mod machines;
mod waiting;

use murmur_core::{Address, Label};
use murmur_proto::{EntryId, Failure, Holding, Leading, Status};

use super::{files, guide, members, rooms, status, welcome::foreign_owner};
use crate::{
    look::{Look, Tone},
    text::{clean, reflow, width, wrap},
};

pub use line::Line;
pub use waiting::Waits;

/// Lines that are longer are hard to follow.
const WIDEST: usize = 140;
/// More would push the machines off the screen.
const SHOWN: usize = 5;

/// What a row is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Something that waits for the Human.
    Waits(EntryId),
    /// A task that waits for them, by its key.
    Task(String),
    Machine(Label),
    Agent(Address),
    /// A project, by its key.
    Project(String),
}

pub struct Row {
    pub text: String,
    /// `None` for what cannot be chosen, such as a heading.
    pub at: Option<Target>,
}

/// Collects rows of one width.
pub struct Rows<'a> {
    look: &'a Look,
    width: usize,
    rows: Vec<Row>,
    /// In the live view, keys do what commands do elsewhere.
    live: bool,
}

impl<'a> Rows<'a> {
    fn line(&self) -> Line<'a> {
        Line::new(self.look, self.width)
    }

    fn push(&mut self, line: Line, at: Option<Target>) {
        self.rows.push(Row {
            text: line.end(),
            at,
        });
    }

    /// Begins a line with a word for what follows.
    fn label(&self, name: &str) -> Line<'a> {
        self.line().put(Tone::Quiet, name).to(LABELS)
    }

    fn blank(&mut self) {
        self.rows.push(Row {
            text: String::new(),
            at: None,
        });
    }

    /// A title with a rule behind it, so that parts are found at a glance.
    fn heading(&mut self, tone: Tone, title: &str, more: &str) {
        self.blank();
        let line = self
            .line()
            .put(tone, title)
            .put(Tone::Quiet, &format!("  {more}"));
        let line = line.rule();
        self.push(line, None);
    }

    /// A whole sentence, as many lines as it needs.
    fn text(&mut self, tone: Tone, by: usize, text: &str) {
        for line in wrap(text, Some(self.width.saturating_sub(by))) {
            let line = format!("{}{}", " ".repeat(by), self.look.commands(tone, &line));
            self.rows.push(Row {
                text: line,
                at: None,
            });
        }
    }

    /// What another view has drawn.
    fn drawn(&mut self, text: &str) {
        for line in reflow(text.trim_end(), Some(self.width)).lines() {
            self.rows.push(Row {
                text: line.to_owned(),
                at: None,
            });
        }
    }
}

/// `live` leaves out how to do things with commands.
pub fn rows(look: &Look, status: &Status, live: bool) -> Vec<Row> {
    let width = look.width.unwrap_or(100).clamp(20, WIDEST);
    // The live view marks the chosen row in front of it.
    let width = if live { width - 2 } else { width };
    let narrower = Look {
        width: Some(width),
        ..look.clone()
    };
    let mut rows = Rows {
        look: &narrower,
        width,
        rows: Vec::new(),
        live,
    };
    head(&mut rows, status);
    waiting::show(&mut rows, status);
    problems(&mut rows, &status.problems);
    machines::show(&mut rows, status);
    machines::projects(&mut rows, status);
    let look = rows.look;
    if let Some(moving) = files::moving(look, status) {
        rows.blank();
        rows.drawn(&moving);
    }
    if let Some(paste) = &status.paste {
        rows.blank();
        rows.drawn(&status::paste_view(look, paste));
    }
    if status.rooms.len() > 1 {
        rows.heading(Tone::Title, "Your rooms", "");
        rows.drawn(&rooms::view(look, status));
    }
    rows.rows
}

/// The rows as text, with hints at the end.
pub fn view(look: &Look, status: &Status) -> String {
    let rows = rows(look, status, false);
    let mut text: String = rows.iter().map(|row| format!("{}\n", row.text)).collect();
    text.push('\n');
    text + &hints(look)
}

/// One line, with as many hints as fit.
fn hints(look: &Look) -> String {
    let mut line = Line::new(look, look.width.unwrap_or(100));
    for (index, (command, what)) in [
        ("murmur status --live", "answer and look around"),
        ("murmur concepts", "what is what"),
        ("murmur ui", "the window"),
        ("murmur --help", "all commands"),
    ]
    .into_iter()
    .enumerate()
    {
        let gap = if index == 0 { 0 } else { 3 };
        if line.left() < gap + width(command) + 1 + width(what) {
            break;
        }
        line = line
            .put(Tone::Plain, &" ".repeat(gap))
            .put(Tone::Code, command)
            .put(Tone::Quiet, &format!(" {what}"));
    }
    line.end()
}

const LABELS: usize = 14;

fn head(rows: &mut Rows, status: &Status) {
    let room = status.room.as_ref().map_or("none", Label::as_str);
    let mut line = rows.label("Room").put(Tone::Title, room);
    line = match foreign_owner(status) {
        Some(owner) => line.put(Tone::Guest, &format!("  belongs to {owner}, not to you")),
        None => line.put(Tone::Good, "  yours"),
    };
    if let Some(net) = &status.net {
        line = line.put(Tone::Quiet, &format!("  on the net {net}"));
    }
    rows.push(line, None);

    let this = status.machines.iter().find(|machine| machine.is_this);
    let this = this.map(|machine| &machine.name);
    if let Some(this) = this {
        let line = rows.label("This machine").put(Tone::Strong, this.as_str());
        rows.push(line, None);
    }
    if let Some(main) = &status.roles.main {
        let mut line = rows
            .label("Main machine")
            .put(Tone::Strong, main.machine.as_str());
        if Some(&main.machine) == this {
            line = line.put(Tone::Quiet, "  this one");
        }
        let (tone, state) = holding(main.state, main.standing_in.as_ref());
        rows.push(line.put(tone, &state), None);
    }
    let page = status.web.as_ref().or(status.roles.page_url.as_ref());
    let line = rows.label("Page");
    let line = match page {
        Some(page) => line.put(Tone::Code, &clean(page)),
        None if rows.live => line.put(Tone::Quiet, "off"),
        None => line
            .put(Tone::Quiet, "off  ")
            .put(Tone::Code, "murmur web enable")
            .put(Tone::Quiet, " shows murmur on your phone"),
    };
    rows.push(line, None);
    let words = who_leads(status).into_iter();
    let line = words.fold(rows.label("Lead"), |line, (tone, text)| {
        line.put(tone, &text)
    });
    rows.push(line, None);
    if let Some(step) = guide::next(status) {
        let line = rows.label("Next step").put(Tone::Strong, step);
        let line = match rows.live {
            true => line,
            false => line
                .put(Tone::Plain, "  ")
                .put(Tone::Code, "murmur setup")
                .put(Tone::Quiet, " leads you"),
        };
        rows.push(line, None);
    } else if let Some(what) = members::missing(status) {
        let line = rows.label("Not ready").put(Tone::Warn, "needs ");
        let line = line.put(Tone::Warn, what);
        let line = match rows.live {
            true => line,
            false => line
                .put(Tone::Plain, "  ")
                .put(Tone::Code, "murmur room agents")
                .put(Tone::Quiet, " adds some"),
        };
        rows.push(line, None);
    }
}

/// The lead and how it is doing.
pub fn who_leads(status: &Status) -> [(Tone, String); 2] {
    let (agent, tone, about) = match (&status.lead, &status.roles.leading) {
        (_, Leading::Away { agent, .. }) => (Some(agent), Tone::Warn, "  is gone".into()),
        (_, Leading::Waiting { agent }) => {
            let about = "  is gone, and you wait for it";
            (Some(agent), Tone::Warn, about.into())
        }
        (_, Leading::Starting { machine }) => {
            (None, Tone::Warn, format!("a new one starts on {machine}"))
        }
        (Some(agent), _) => (
            Some(agent),
            Tone::Quiet,
            "  coordinates the other agents".into(),
        ),
        (None, _) => {
            let about = "none yet. The first agent becomes it";
            (None, Tone::Quiet, about.into())
        }
    };
    let name = agent.map_or(String::new(), ToString::to_string);
    [(Tone::Lead, name), (tone, about)]
}

/// How the main machine is doing, after its name.
pub fn holding(state: Holding, standing_in: Option<&Label>) -> (Tone, String) {
    match (state, standing_in) {
        (Holding::Replaced, Some(other)) => {
            (Tone::Warn, format!("  is gone. {other} stands in for it"))
        }
        (Holding::Replaced | Holding::Missing, _) => (Tone::Warn, "  cannot be reached".into()),
        (Holding::Returning, _) => (Tone::Warn, "  is back, and asks for its role soon".into()),
        (Holding::Moving, _) => (Tone::Move, "  the role is moving".into()),
        (Holding::Here | Holding::Unknown, _) => (Tone::Quiet, String::new()),
    }
}

fn problems(rows: &mut Rows, problems: &[Failure]) {
    if problems.is_empty() {
        return;
    }
    rows.heading(Tone::Bad, "Problems", &problems.len().to_string());
    for problem in problems {
        rows.text(Tone::Bad, 0, &format!("! {}", clean(&problem.message)));
        rows.text(Tone::Quiet, 2, &format!("why: {}", clean(&problem.why)));
        rows.text(Tone::Plain, 2, &format!("fix: {}", clean(&problem.fix)));
    }
}
