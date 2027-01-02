//! The MCP servers of an agent. It is what `/mcp` and `claude mcp` are in Claude Code. No key
//! comes back from its machine. The page has the same in `parts/servers.js`.

use eframe::egui::Ui;
use murmur_proto::{ClaudeParts, McpServer, SERVERS_NOTE};

use super::{
    ClaudeSheet,
    form::Form,
    row::{Pressed, row},
};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    theme::{self, Tone},
};

impl ClaudeSheet {
    pub(super) fn servers(
        &mut self,
        app: &mut App,
        ui: &mut Ui,
        found: &ClaudeParts,
        blocked: Option<&str>,
    ) {
        if !found.is_live {
            let words = "The agent does not say how they stand. This is what its files say.";
            kit::sign(ui, icons::CLOCK, words, Tone::Plain);
        }
        if found.servers.is_empty() {
            kit::text(
                ui,
                "This agent has no MCP servers",
                theme::medium(theme::BODY),
                None,
            );
            kit::note(ui, SERVERS_NOTE);
        }
        let mut pressed = None;
        for one in &found.servers {
            let row = kit::well(ui, |ui| row(self, ui, one, found, blocked));
            pressed = row.or(pressed);
        }
        kit::controls(ui, |ui| {
            let add = Button::new("Add a server").icon(icons::PLUS).primary();
            if ui.add(add.blocked(blocked)).clicked() {
                self.edit(None);
            }
        });
        match pressed {
            Some(Pressed::Does(change)) => self.change(app, change, true, ""),
            Some(Pressed::Asks(change)) => self.change(app, change, false, ""),
            Some(Pressed::Edit(one)) => self.edit(Some(&one)),
            Some(Pressed::Login(name)) => {
                self.login = (self.login.as_ref() != Some(&name)).then_some(name);
            }
            Some(Pressed::Unfold(scope, name)) => {
                let one = Some((scope, name));
                self.unfolded = match self.unfolded == one {
                    true => None,
                    false => one,
                };
            }
            None => {}
        }
    }

    fn edit(&mut self, one: Option<&McpServer>) {
        self.form = Some(Box::new(Form::new(one)));
        self.done.clear();
        self.failure = None;
    }
}
