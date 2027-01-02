//! The panel "Usage and status" of an agent. It is what `/usage` and `/status` are in
//! Claude Code. The page has the same in `drive/usage.js`.

use eframe::egui::{Ui, vec2};
use murmur_proto::{
    AgentSpent, AgentState, ClaudeScreen, ContextUse, Fill, MONEY_NOTE, McpState, NoPlan,
    PLAN_WINDOWS, PlanUse, Spending, WindowNow,
};

use super::{Next, Overlay, failure_lines, pin::PinPrompt};
use crate::{
    app::App,
    driving::{Later, Seat},
    icons,
    kit::{self, Button},
    text::{clean, local, now, one_line},
    theme::{self, Palette, Tone},
    views::{machines, plan},
};

pub struct UsageSheet {
    seat: Seat,
    /// Which part comes first.
    first: ClaudeScreen,
}

impl UsageSheet {
    pub fn new(seat: Seat, first: ClaudeScreen) -> Self {
        Self { seat, first }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let who = self.seat.who.clone();
        if super::title(ui, &format!("Usage and status: {who}")) {
            return Next::Close;
        }
        if app.model.agent(&who).is_none() {
            kit::note(ui, format!("{who} is not enabled now."));
            return Next::Stay;
        }
        let is_locked = app.seat_is_locked(&self.seat);
        let off = app.seat_is_off(&self.seat);
        if let Some(off) = &off {
            let words = format!("{off}. These are the last values.");
            kit::sign(ui, icons::WIFI_SLASH, &words, Tone::Warn);
        }
        if is_locked {
            kit::note(ui, "Your PIN shows the cost and the status.");
            let button = Button::new("Unlock").icon(icons::LOCK_OPEN).small();
            if ui.add(button).clicked() {
                let again = Self::new(self.seat.clone(), self.first);
                let again = Overlay::Usage(Box::new(again));
                app.overlay = Some(Overlay::Pin(PinPrompt::before(again)));
                return Next::Close;
            }
        }
        let known = (!is_locked).then(|| app.driving.of(&self.seat)).flatten();
        let failure = known.and_then(|known| known.failure.clone());
        let state = known.and_then(|known| known.state.clone());
        if let Some(failure) = &failure {
            failure_lines(ui, failure);
            if ui.add(Button::new("Try again").small()).clicked() {
                app.driving.read_again(&self.seat);
            }
        } else if state.is_none() && !is_locked && off.is_none() {
            kit::loading(ui, "Asking its machine");
        }
        let problem = state.as_ref().and_then(|state| state.problem.as_ref());
        let problem = problem.map(|problem| clean(&problem.message));
        let blocked = app.model.blocked().map(str::to_owned).or(off).or(problem);
        let mut does = None;
        let parts = match self.first {
            ClaudeScreen::Status => [false, true],
            _ => [true, false],
        };
        for is_usage in parts {
            if is_usage {
                let used = state.as_ref().and_then(|state| state.used.as_deref());
                does = does.or(self.usage(app, ui, used, blocked.as_deref()));
            } else if let Some(state) = &state {
                status(ui, state);
            }
        }
        match does {
            Some(later) => {
                app.look_then(self.seat.clone(), later);
                Next::Close
            }
            None => Next::Stay,
        }
    }

    fn usage(
        &self,
        app: &App,
        ui: &mut Ui,
        used: Option<&AgentSpent>,
        blocked: Option<&str>,
    ) -> Option<Later> {
        let status = app.model.status.as_ref()?;
        let context = used.and_then(|used| used.context.clone());
        let context = context.or_else(|| status.context_of(&self.seat.who).cloned());
        let context = context.unwrap_or_default();
        let found = status.plan_of(&self.seat.who);
        let mut does = None;
        kit::section(
            ui,
            "Usage",
            |_| {},
            |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                filled(ui, "Context", context.percent(), &words_of(&context));
                kit::small_controls(ui, |ui| {
                    let compact = Button::new("Compact").icon(icons::ARROWS_DOWN_UP).small();
                    let compact = compact.tip("A summary takes the place of the conversation");
                    if ui.add(compact.blocked(blocked)).clicked() {
                        does = Some(Later::Compact);
                    }
                    let fresh = Button::new("New conversation").icon(icons::PLUS).small();
                    if ui.add(fresh.blocked(blocked)).clicked() {
                        does = Some(Later::Fresh);
                    }
                });
                plan_lines(ui, &found);
                if let Some(used) = used {
                    spent(ui, used);
                }
            },
        );
        does
    }
}

fn words_of(context: &ContextUse) -> String {
    let words = context.words();
    match words.ends_with('.') {
        true => words,
        false => words + ".",
    }
}

fn filled(ui: &mut Ui, name: &str, percent: Option<u32>, words: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let look = percent.and_then(plan::look);
        ui.horizontal(|ui| {
            kit::text(ui, name, theme::medium(theme::BODY), None);
            let word = percent.and_then(|percent| Fill::of(percent).word());
            if let (Some((glyph, tone)), Some(word)) = (look, word) {
                kit::badge(ui, glyph, word, tone);
            }
            if let Some(percent) = percent {
                let font = theme::medium(theme::BODY);
                kit::right(ui, |ui| kit::text(ui, format!("{percent}%"), font, None));
            }
        });
        if let Some(percent) = percent {
            let p = Palette::of(ui);
            let color = look.map_or(p.accent, |(_, tone)| p.tone(tone));
            let size = vec2(ui.available_width(), 5.0);
            let (rect, _) = ui.allocate_exact_size(size, eframe::egui::Sense::hover());
            let share = percent.min(100) as f32 / 100.0;
            machines::bar(ui, rect.min, rect.width(), (share, color));
        }
        kit::small(ui, words);
    });
}

fn plan_lines(ui: &mut Ui, found: &Result<PlanUse, NoPlan>) {
    let plan = match found {
        Ok(plan) => plan,
        Err(why) => return filled(ui, &format!("Plan: {}", why.short()), None, why.words()),
    };
    let now = now();
    for (kind, name) in PLAN_WINDOWS {
        match plan.window(kind, now) {
            WindowNow::Used { percent, resets } => {
                let again = resets.map(|at| local(at, "%a %-d %b %Y, %H:%M"));
                let again = again.map_or_else(
                    || "Claude did not say when it begins again.".to_owned(),
                    |at| format!("It begins again {at}."),
                );
                filled(ui, name, Some(percent), &again);
            }
            other => filled(ui, name, None, &other.words(|_| String::new())),
        }
    }
    kit::small(ui, plan::age(plan, now));
}

fn spent(ui: &mut Ui, used: &AgentSpent) {
    let one = |ui: &mut Ui, name: &str, one: &Spending| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            kit::text(ui, name, theme::medium(theme::BODY), None);
            kit::small(ui, one.words());
            if !one.subagents.is_none() {
                kit::small(ui, format!("Subagents: {}.", one.subagents.words()));
            }
            if one.cost.is_some() {
                kit::small(ui, one.cost_words());
            }
        });
    };
    one(ui, "This conversation", &used.talk);
    one(ui, "Today", &used.today);
    one(ui, "In all", &used.all);
    if used.all.cost.is_some() {
        kit::note(ui, MONEY_NOTE);
    }
}

fn status(ui: &mut Ui, state: &AgentState) {
    let Some(about) = &state.about else { return };
    let or = |text: String| match text.trim().is_empty() {
        true => "Not known".to_owned(),
        false => text,
    };
    kit::section(
        ui,
        "Status",
        |_| {},
        |ui| {
            for (name, text) in [
                ("Model", or(one_line(&state.now.words(), 60))),
                ("Folder", or(one_line(&about.folder, 300))),
                ("Claude Code", or(one_line(&about.version, 40))),
                ("Account", about.account.words().to_owned()),
            ] {
                kit::labelled_in(ui, 110.0, name, |ui| {
                    kit::note(ui, text);
                });
            }
            kit::text(ui, "MCP servers", theme::medium(theme::BODY), None);
            match (about.knows_servers, about.servers.is_empty()) {
                (false, _) => {
                    let why = "Not known. The Claude of this agent did not say so yet.";
                    kit::note(ui, why);
                }
                (true, true) => {
                    kit::note(ui, "None.");
                }
                (true, false) => {
                    for (name, how) in &about.servers {
                        let (glyph, tone) = sign(*how);
                        let words = format!("{}: {}", one_line(name, 80), how.title());
                        kit::sign(ui, glyph, &words, tone);
                    }
                }
            }
        },
    );
}

fn sign(how: McpState) -> (&'static str, Tone) {
    match how {
        McpState::Connected => (icons::CHECK_CIRCLE, Tone::Good),
        McpState::Pending => (icons::HOURGLASS, Tone::Plain),
        McpState::Failed => (icons::WARNING_CIRCLE, Tone::Bad),
        McpState::NeedsAuth => (icons::KEY, Tone::Warn),
        McpState::Unapproved => (icons::HAND_PALM, Tone::Warn),
        McpState::Disabled | McpState::Unknown => (icons::CIRCLE_DASHED, Tone::Plain),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../murmur-web/page/drive/usage.js");
        for words in [
            "Usage and status: ",
            "These are the last values.",
            "Your PIN shows the cost and the status.",
            "Asking its machine",
            "A summary takes the place of the conversation",
            "Claude did not say when it begins again.",
            "This conversation",
            "Not known. The Claude of this agent did not say so yet.",
        ] {
            assert!(page.contains(words), "{words}");
        }
    }
}
