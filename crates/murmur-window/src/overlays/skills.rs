//! The skills and the commands of an agent, as its Claude has them now. It is what `/skills`
//! and `/help` are in Claude Code. The page has the same in `parts/skills.js`.

use eframe::egui::{ScrollArea, Ui};
use murmur_core::Recipient;
use murmur_proto::{AgentCommand, CommandSource, SKILLS_NOTE};

use super::{Next, Overlay, failure_lines, pin::PinPrompt};
use crate::{
    app::App,
    driving::Seat,
    icons,
    kit::{self, Button, Field},
    text::one_line,
    theme::{self, Tone},
    views::commands,
};

/// The own ones first.
const GROUPS: [(CommandSource, &str); 4] = [
    (CommandSource::Own, "Your own"),
    (CommandSource::Plugin, "From a plugin"),
    (CommandSource::Mcp, "From an MCP server"),
    (CommandSource::BuiltIn, "From Claude Code"),
];
const WRITTEN: &str = "There is a text in the chat. Send it first, or delete it";

pub struct SkillsSheet {
    seat: Seat,
    part: String,
}

pub fn open(app: &mut App, seat: Seat) {
    let is_locked = app.seat_is_locked(&seat);
    if !is_locked {
        app.driving.read_again(&seat);
    }
    let part = String::new();
    let sheet = Overlay::Skills(Box::new(SkillsSheet { seat, part }));
    app.overlay = Some(match is_locked {
        true => Overlay::Pin(PinPrompt::before(sheet)),
        false => sheet,
    });
}

impl SkillsSheet {
    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if super::title(ui, &format!("Skills and commands: {}", self.seat.who)) {
            return Next::Close;
        }
        if app.seat_is_locked(&self.seat) {
            open(app, self.seat.clone());
            return Next::Close;
        }
        let off = app.seat_is_off(&self.seat);
        if let Some(off) = &off {
            kit::sign(ui, icons::WIFI_SLASH, &format!("{off}."), Tone::Warn);
        }
        let known = app.driving.of(&self.seat);
        let failure = known.and_then(|known| known.failure.clone());
        if let Some(failure) = failure {
            failure_lines(ui, &failure);
            if ui.add(Button::new("Try again").small()).clicked() {
                app.driving.read_again(&self.seat);
            }
            return Next::Stay;
        }
        let Some(state) = app.driving.state(&self.seat) else {
            if off.is_none() {
                kit::loading(ui, "Asking its machine");
            }
            return Next::Stay;
        };
        if let Some(problem) = &state.problem {
            failure_lines(ui, problem);
            return Next::Stay;
        }
        kit::note(ui, SKILLS_NOTE);
        Field::new("skills", "Search")
            .icon(icons::MAGNIFYING_GLASS)
            .show(ui, &mut self.part);
        let part = self.part.trim().trim_start_matches('/').to_lowercase();
        let all = commands::fitting(&state.commands, &part);
        let mut chosen = None;
        ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                if all.is_empty() {
                    kit::note(ui, "No skill and no command fits.");
                }
                for (source, title) in GROUPS {
                    let of_it: Vec<_> = all.iter().filter(|one| one.source == source).collect();
                    if of_it.is_empty() {
                        continue;
                    }
                    kit::section_title(ui, title, |_| {});
                    for one in of_it {
                        if row(ui, one, off.as_deref()) {
                            chosen = Some(one.name.clone());
                        }
                    }
                }
            });
        let Some(name) = chosen else {
            return Next::Stay;
        };
        match self.take(app, &name) {
            true => Next::Close,
            false => Next::Stay,
        }
    }

    /// Puts it into the chat. What is written there stays.
    fn take(&self, app: &mut App, name: &str) -> bool {
        let with = Recipient::Agent(self.seat.who.clone());
        let draft = app.talk.drafts.entry(with.clone()).or_default();
        if !draft.text.trim().is_empty() && !draft.text.starts_with('/') {
            app.notices.refused(WRITTEN.into());
            return false;
        }
        draft.text = format!("/{name} ");
        app.write_to(with);
        true
    }
}

/// Returns whether it was chosen.
fn row(ui: &mut Ui, one: &AgentCommand, off: Option<&str>) -> bool {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let name = format!("/{}", one_line(&one.name, 80));
        kit::text(ui, name.as_str(), theme::medium(theme::BODY), None);
        kit::note(ui, commands::about(one));
        if commands::why_not(one).is_some() {
            return false;
        }
        let said = format!("Put {name} into the chat");
        let button = Button::new("Use").icon(icons::CHAT_TEXT).named(&said);
        ui.add(button.small().blocked(off)).clicked()
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../murmur-web/page/parts/skills.js");
        for (source, title) in GROUPS {
            assert!(page.contains(title), "{source:?}");
        }
        for words in [
            SKILLS_NOTE,
            WRITTEN,
            "Skills and commands: ",
            "No skill and no command fits.",
            "into the chat",
        ] {
            assert!(page.contains(words), "{words}");
        }
    }
}
