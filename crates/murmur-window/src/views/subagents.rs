//! The subagents of an agent as a small tree: what they do, and how they ended.

use eframe::egui::{Id, Label, Pos2, RichText, Stroke, Ui, pos2, vec2};
use murmur_core::Address;
use murmur_proto::{AgentInfo, EndedSubagent, MachineInfo, Subagent, SubagentEnd};

use crate::{
    app::App,
    icons,
    kit::{self, Row, row},
    look, model, people,
    text::{self, one_line, plain_line},
    theme::{self, Palette, Tone},
};

/// From the line of the tree to what hangs on it.
const BRANCH: f32 = 26.0;

/// One that runs, or one that ended a short time ago.
pub enum One {
    Runs(Subagent),
    Ended(EndedSubagent),
}

impl One {
    pub fn id(&self) -> &str {
        match self {
            Self::Runs(one) => &one.id,
            Self::Ended(one) => &one.id,
        }
    }

    pub fn kind(&self) -> String {
        let kind = match self {
            Self::Runs(one) => &one.kind,
            Self::Ended(one) => &one.kind,
        };
        match one_line(kind, 40) {
            kind if kind.is_empty() => "Subagent".into(),
            kind => kind,
        }
    }

    /// Its task, or its kind if nothing is known of that.
    pub fn title(&self) -> String {
        match self.task() {
            task if task.is_empty() => self.kind(),
            task => task,
        }
    }

    fn task(&self) -> String {
        match self {
            Self::Runs(one) => plain_line(&one.task, 160),
            Self::Ended(one) => plain_line(&one.task, 160),
        }
    }

    /// Its last tool, or its last words.
    fn last(&self) -> String {
        match self {
            Self::Runs(one) => plain_line(&one.doing, 160),
            Self::Ended(one) if one.said.is_empty() => String::new(),
            Self::Ended(one) => format!("“{}”", one_line(&crate::format::plain(&one.said), 160)),
        }
    }

    pub fn state(&self) -> (&'static str, Tone, &'static str) {
        match self {
            Self::Runs(_) => (icons::LIGHTNING, Tone::Agent, "Works"),
            Self::Ended(one) => match one.how {
                SubagentEnd::Done => (icons::CHECK_CIRCLE, Tone::Good, "Done"),
                SubagentEnd::Failed => (icons::WARNING_CIRCLE, Tone::Bad, "Stopped by an error"),
                SubagentEnd::WithClaude => {
                    (icons::CIRCLE_DASHED, Tone::Plain, "Ended with its Claude")
                }
            },
        }
    }

    /// Its state with the time.
    fn lasted(&self) -> String {
        let (_, _, state) = self.state();
        let now = text::now();
        match self {
            Self::Runs(one) => format!("{state} for {}", text::span(one.since, now)),
            Self::Ended(one) => {
                let when = text::when(one.at, now);
                format!("{state} {when}, after {}", took(one))
            }
        }
    }

    /// The same without when it ended, for beside its title.
    pub fn took(&self) -> String {
        match self {
            Self::Runs(_) => self.lasted(),
            Self::Ended(one) => format!("{}, after {}", self.state().2, took(one)),
        }
    }
}

fn took(one: &EndedSubagent) -> String {
    match one.at.saturating_sub(one.since) / 60_000 {
        0 => "under a minute".into(),
        minutes => format!("{minutes} min"),
    }
}

/// Those that run first, and then the newest that ended.
pub fn all(machine: &MachineInfo, agent: &AgentInfo) -> Vec<One> {
    let Some(facts) = machine.facts.as_ref().filter(|_| machine.online) else {
        return Vec::new();
    };
    let runs = facts.subagents.get(&agent.name).into_iter().flatten();
    let ended = facts.ended_subagents.get(&agent.name).into_iter().flatten();
    runs.cloned()
        .map(One::Runs)
        .chain(ended.rev().cloned().map(One::Ended))
        .collect()
}

pub fn running(machine: &MachineInfo, agent: &AgentInfo) -> usize {
    let facts = machine.facts.as_ref().filter(|_| machine.online);
    let running = facts.and_then(|facts| facts.subagents.get(&agent.name));
    running.map_or(0, Vec::len)
}

pub fn show(app: &mut App, ui: &mut Ui, who: &Address) {
    let found = app.model.agent(who);
    let Some((machine, agent)) = found.map(|(m, a)| (m.clone(), a.clone())) else {
        let help = "Its subagents appear again once it is back.";
        return kit::empty(ui, icons::ROBOT, "This agent is not enabled now", help);
    };
    if let Some(human) = people::other(&machine) {
        let help = "What an agent does in detail stays with the Human it belongs to.";
        return kit::empty(ui, icons::LOCK, &format!("Only {human} sees these"), help);
    }
    if !machine.online {
        let title = format!("{} cannot be reached", machine.name);
        let help = "Its subagents appear here when that machine is back.";
        return kit::empty(ui, icons::WIFI_SLASH, &title, help);
    }
    let all = all(&machine, &agent);
    if all.is_empty() {
        let help = format!(
            "When {} gives a part of its work to a subagent, you see it here. You can write to \
             it while it runs.",
            model::title(&agent)
        );
        return kit::empty(ui, icons::TREE_STRUCTURE, "No subagents now", &help);
    }
    kit::column(ui, "subagents", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let trunk = root(ui, &machine, &agent);
        let mut from = trunk;
        for one in &all {
            from = branch(app, ui, one, from);
        }
        ui.add_space(24.0);
    });
}

/// The agent itself. Returns where the line of the tree begins.
fn root(ui: &mut Ui, machine: &MachineInfo, agent: &AgentInfo) -> Pos2 {
    let look = look::agent_of(machine, agent);
    let line = kit::line(ui, 32.0, |ui| {
        let mark = kit::icon(ui, look.icon, theme::ICON_LIST, look.tone);
        kit::text(ui, model::title(agent), theme::medium(theme::BODY), None);
        let words = match running(machine, agent) {
            0 => "No subagent works for it now".into(),
            count => {
                let works = text::plural(count as u64, "subagent works", "subagents work");
                format!("{works} for it")
            }
        };
        let small = theme::regular(theme::SMALL);
        kit::text(ui, words, small, Some(Tone::Plain));
        mark.rect
    });
    line.center_bottom() + vec2(0.0, 4.0)
}

/// Returns where the line goes on.
fn branch(app: &mut App, ui: &mut Ui, one: &One, from: Pos2) -> Pos2 {
    let (glyph, tone, _) = one.state();
    let (title, kind, lasted, last) = (one.title(), one.kind(), one.lasted(), one.last());
    let kind = match one.task().is_empty() {
        true => String::new(),
        false => format!("{kind} · "),
    };
    let all = ui.available_width();
    let left = from.x - ui.cursor().left() + BRANCH;
    let width = all - left - theme::ICON_LIST - 12.0 - theme::ICON - 12.0;
    // As high as its words need. No text takes more than two lines.
    let p = Palette::of(ui);
    let lines = |ui: &Ui, text: &str, font: eframe::egui::FontId, color| {
        let mut job = eframe::egui::text::LayoutJob::simple(text.into(), font, color, width);
        job.wrap.max_rows = 2;
        ui.painter().layout_job(job)
    };
    let title_of_it = lines(ui, &title, theme::medium(theme::BODY), p.text);
    let mut state = eframe::egui::text::LayoutJob::default();
    let small = theme::regular(theme::SMALL);
    let plain = eframe::egui::TextFormat::simple(small.clone(), p.soft);
    state.append(&kind, 0.0, plain);
    let toned = eframe::egui::TextFormat::simple(small.clone(), p.tone(tone));
    state.append(&lasted, 0.0, toned);
    state.wrap.max_width = width;
    let state = ui.painter().layout_job(state);
    let last = (!last.is_empty()).then(|| lines(ui, &last, small, p.soft));
    let below = last.as_ref().map_or(0.0, |last| last.size().y + 1.0);
    let high = 20.0 + title_of_it.size().y + 1.0 + state.size().y + below;
    let line = Row {
        id: Id::unique(("subagent", one.id())),
        height: high.max(56.0),
        selected: false,
        bleed: kit::PADDING,
        name: &format!("{title}, {kind}{lasted}"),
    };
    let top = ui.cursor().top();
    let pressed = kit::indented(ui, left, |ui| {
        row(ui, &line, |ui| {
            ui.with_layout(
                eframe::egui::Layout::left_to_right(eframe::egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.vertical(|ui| {
                        ui.set_width(theme::ICON_LIST);
                        ui.add_space(11.0);
                        kit::icon(ui, glyph, theme::ICON_LIST, tone);
                    });
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add_space(10.0);
                        for part in [Some(title_of_it), Some(state), last].into_iter().flatten() {
                            ui.add(Label::new(part).selectable(false));
                        }
                    });
                    ui.vertical(|ui| {
                        ui.add_space(12.0);
                        kit::leads(ui);
                    });
                },
            );
        })
    });
    // From above down and round to the sign.
    let stroke = Stroke::new(1.5, p.faint);
    let turn = pos2(from.x, top + 21.0);
    let round = 8.0;
    let painter = ui.painter();
    painter.line_segment([from, turn - vec2(0.0, round)], stroke);
    let bend = [turn - vec2(0.0, round), turn, turn + vec2(round, 0.0)];
    painter.add(
        eframe::egui::epaint::QuadraticBezierShape::from_points_stroke(
            bend,
            false,
            eframe::egui::Color32::TRANSPARENT,
            stroke,
        ),
    );
    painter.line_segment(
        [turn + vec2(round, 0.0), turn + vec2(BRANCH - 10.0, 0.0)],
        stroke,
    );
    if pressed.clicked() {
        app.open_subagent(Some(one.id().to_owned()));
    }
    turn - vec2(0.0, round)
}

/// Small text that may take several lines.
pub fn small(ui: &mut Ui, words: &str, tone: Tone) {
    let color = Palette::of(ui).tone(tone);
    let words = RichText::new(words).font(theme::regular(theme::SMALL));
    ui.add(Label::new(words.color(color)).wrap());
}
