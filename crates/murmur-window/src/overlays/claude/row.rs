//! One MCP server in the list of an agent, and what can be done with it.

use eframe::egui::Ui;
use murmur_proto::{
    ClaudeChange, ClaudeParts, ClaudeScope, LOGIN_NOTE, McpServer, McpState, login_command,
};

use super::ClaudeSheet;
use crate::{
    icons,
    kit::{self, Button},
    text::one_line,
    theme::Tone,
};

const CLOSED: &str = "The agent is closed, or its Claude Code is too old for this";
/// murmur itself is one of them, and an agent without it is none any more.
const OWN: &str = "plugin:murmur:murmur";

/// What was pressed in a row.
pub(super) enum Pressed {
    Does(ClaudeChange),
    /// What the machine says comes first.
    Asks(ClaudeChange),
    Edit(Box<McpServer>),
    Login(String),
    Unfold(ClaudeScope, String),
}

pub(super) fn row(
    sheet: &ClaudeSheet,
    ui: &mut Ui,
    one: &McpServer,
    found: &ClaudeParts,
    blocked: Option<&str>,
) -> Option<Pressed> {
    ui.spacing_mut().item_spacing.y = 6.0;
    let name = one_line(&one.name, 80);
    let (glyph, tone) = sign(one.state);
    kit::sentence(ui, &name);
    kit::sign(ui, glyph, one.state.title(), tone);
    if let Some(shown) = &one.shown {
        kit::details(ui, one_line(&shown.line(), 400));
    }
    kit::note(ui, facts(one));
    if !one.state.help().is_empty() {
        kit::note(ui, one.state.help());
    }
    let live = blocked.or((!found.is_live).then_some(CLOSED));
    let mut pressed = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let mut small = |glyph: &str, label: &str, blocked: Option<&str>| {
            let said = format!("{label}: {name}");
            let button = Button::new(label).icon(glyph).named(&said).small();
            ui.add(button.blocked(blocked)).clicked()
        };
        let is_off = one.state == McpState::Disabled;
        let is_asked = one.state == McpState::Unapproved;
        let (glyph, label) = match is_off {
            true => (icons::CHECK, "Turn on"),
            false => (icons::PROHIBIT, "Turn off"),
        };
        if !is_asked && one.name != OWN && small(glyph, label, live) {
            let name = one.name.clone();
            pressed = Some(Pressed::Does(ClaudeChange::TurnServer { name, on: is_off }));
        }
        if !is_off && !is_asked && small(icons::ARROWS_CLOCKWISE, "Connect again", live) {
            let name = one.name.clone();
            pressed = Some(Pressed::Does(ClaudeChange::ReconnectServer { name }));
        }
        if one.state == McpState::NeedsAuth && small(icons::KEY, "Log in", None) {
            pressed = Some(Pressed::Login(one.name.clone()));
        }
        if !one.tools.is_empty() && small(icons::WRENCH, "Tools", None) {
            pressed = Some(Pressed::Unfold(one.scope, one.name.clone()));
        }
        if one.scope == ClaudeScope::Other {
            return;
        }
        let can_edit = one.shown.as_ref().is_some_and(|shown| !shown.fixed);
        if can_edit && small(icons::PENCIL_SIMPLE, "Change", blocked) {
            pressed = Some(Pressed::Edit(Box::new(one.clone())));
        }
        if small(icons::X, "Remove", blocked) {
            let (name, scope) = (one.name.clone(), one.scope);
            pressed = Some(Pressed::Asks(ClaudeChange::RemoveServer { name, scope }));
        }
    });
    if sheet.unfolded.as_ref() == Some(&(one.scope, one.name.clone())) {
        let tools: Vec<_> = one.tools.iter().map(|tool| one_line(tool, 80)).collect();
        kit::note(ui, tools.join(", "));
    }
    if sheet.login.as_ref() == Some(&one.name) {
        let command = login_command(&found.folder, &one.name);
        login(ui, &command.unwrap_or_else(|| "claude mcp".into()));
    }
    pressed
}

fn login(ui: &mut Ui, command: &str) {
    kit::note(ui, LOGIN_NOTE);
    kit::command(ui, command);
    let copy = Button::new("Copy the command").icon(icons::COPY).small();
    if ui.add(copy).clicked() {
        ui.ctx().copy_text(command.to_owned());
    }
}

/// For whom it counts, and the names of what it gets.
fn facts(one: &McpServer) -> String {
    let mut all = vec![one.scope.title().to_owned()];
    match one.tools.len() {
        0 => {}
        1 => all.push("1 tool".into()),
        count => all.push(format!("{count} tools")),
    }
    if let Some(shown) = &one.shown {
        for (title, names) in [("Variables", &shown.env), ("Headers", &shown.headers)] {
            if !names.is_empty() {
                all.push(format!("{title}: {}", one_line(&names.join(", "), 400)));
            }
        }
    }
    all.join(" · ")
}

pub(crate) fn sign(how: McpState) -> (&'static str, Tone) {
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
    use murmur_proto::{LOGIN_NOTE, SERVERS_NOTE};

    use super::super::{
        WAITS,
        form::{PASTE, PASTE_HELP, STAYS},
    };

    #[test]
    fn the_page_has_the_same_words() {
        let page = concat!(
            include_str!("../../../../murmur-web/page/parts/sheet.js"),
            include_str!("../../../../murmur-web/page/parts/servers.js"),
            include_str!("../../../../murmur-web/page/parts/form.js"),
        );
        let window = [
            include_str!("../claude.rs"),
            include_str!("question.rs"),
            include_str!("servers.rs"),
            include_str!("row.rs"),
            include_str!("form.rs"),
        ];
        // Without this list itself.
        let window = window.map(|file| file.split("#[cfg(test)]").next().unwrap_or_default());
        let window = window.concat();
        for words in [PASTE, PASTE_HELP, STAYS, SERVERS_NOTE, LOGIN_NOTE, WAITS] {
            assert!(page.contains(words), "{words}");
        }
        for words in [
            "Add a server",
            "This agent has no MCP servers",
            "The agent does not say how they stand. This is what its files say.",
            "The agent is closed, or its Claude Code is too old for this",
            "What is in it is missing here.",
            "does it when its turn is over. The chat shows what comes of it.",
            "This decides what runs on that machine, so the PIN is not enough.",
            "Enter your murmur password first",
            "What happens:",
            "For whom it counts",
            "Arguments, one on each line",
            "Nobody sees a value here again.",
            "Give it a name first",
            "Type its command first",
            "Type its address first",
            "Turn off",
            "Connect again",
            "Log in",
            "Copy the command",
            "Fill in the form",
        ] {
            assert!(page.contains(words) && window.contains(words), "{words}");
        }
    }
}
