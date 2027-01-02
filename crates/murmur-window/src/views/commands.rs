//! The list of commands that opens with a slash in the field of a chat. It holds what the
//! Claude of the agent has now. One that cannot run from here stays in it, with the reason.

use eframe::egui::{Id, Key, Modifiers, RichText, ScrollArea, Stroke, StrokeKind, Ui};
use murmur_proto::{AgentCommand, ClaudeScreen, CommandSource, Typed, Usable, typed};

use crate::{
    app::App,
    driving::Seat,
    icons,
    kit::{self, Button, Tall},
    overlays::{Overlay, failure_lines, pin::PinPrompt},
    text::one_line,
    theme::{self, Palette, Tone},
};

const TALLEST: f32 = 260.0;
const AS_TEXT: &str = "To send this as a message, put a space before the slash.";

/// Which entry is marked, for the text that it was marked for.
#[derive(Default)]
pub struct Marked {
    text: String,
    index: usize,
    is_hidden: bool,
    /// It has to be seen in the next frame.
    is_moved: bool,
}

impl Marked {
    fn follow(&mut self, text: &str) {
        if self.text != text {
            *self = Self {
                text: text.to_owned(),
                ..Self::default()
            };
        }
    }
}

/// What is typed of a name, as long as nothing follows it.
fn part_of(text: &str) -> Option<String> {
    let part = text.strip_prefix('/')?;
    let is_part = !part.contains(|letter: char| letter.is_whitespace() || letter == '/');
    is_part.then(|| part.to_lowercase())
}

/// Those that begin so first, then those that have it in their name or in what they do.
pub fn fitting<'a>(all: &'a [AgentCommand], part: &str) -> Vec<&'a AgentCommand> {
    let rank = |one: &AgentCommand| {
        let name = one.name.to_lowercase();
        match () {
            () if name.starts_with(part) => 0,
            () if name.contains(part) => 1,
            () if one.about.to_lowercase().contains(part) => 2,
            () => 3,
        }
    };
    let mut all: Vec<_> = all.iter().filter(|one| rank(one) < 3).collect();
    all.sort_by_key(|one| (rank(one), is_blocked(one), one.name.clone()));
    all
}

/// murmur has a screen of its own for some.
fn screen(one: &AgentCommand) -> Option<&'static str> {
    Some(match one.screen? {
        ClaudeScreen::Context => {
            "Begins a new conversation. The agent keeps its name, room, roles, tasks and notes. \
             murmur asks you first."
        }
        ClaudeScreen::Usage => "Shows the context, the use of your plan and the cost.",
        ClaudeScreen::Status => "Shows the model, the folder, the account and the MCP servers.",
        ClaudeScreen::Servers => {
            "Shows the MCP servers. You add, change, test and turn them off there."
        }
        ClaudeScreen::Memory => "Shows the CLAUDE.md files. You read and change them there.",
        ClaudeScreen::Skills => "Shows the skills and the commands that the agent has.",
        _ => return None,
    })
}

fn is_blocked(one: &AgentCommand) -> bool {
    one.usable.is_blocked() && screen(one).is_none()
}

/// Why it cannot run from here, and what to do in place of it.
pub fn why_not(one: &AgentCommand) -> Option<String> {
    match &one.usable {
        _ if !is_blocked(one) => None,
        Usable::Blocked { why, instead } => Some(format!("{why} {instead}")),
        _ => None,
    }
}

pub fn about(one: &AgentCommand) -> String {
    if let Some(about) = screen(one) {
        return about.into();
    }
    if let Some(why) = why_not(one) {
        return why;
    }
    let with = match &one.usable {
        Usable::WithWords { why } => why.as_str(),
        _ => "",
    };
    let source = match one.source {
        CommandSource::BuiltIn => "",
        source => source.words(),
    };
    let about = one_line(&one.about, 200);
    let parts = [about.as_str(), with, source];
    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(" · ")
}

/// Puts a command into the field. It runs with Enter, so that words can follow.
fn take(app: &mut App, one: &AgentCommand, text: &mut String) -> Option<usize> {
    if let Some(why) = why_not(one) {
        let words = format!("/{} does not run from here. {why}", one.name);
        app.notices.refused(words);
        return None;
    }
    *text = format!("/{} ", one.name);
    Some(text.chars().count())
}

fn found(app: &App, seat: &Seat, part: &str) -> Vec<AgentCommand> {
    if app.seat_is_locked(seat) || app.seat_is_off(seat).is_some() {
        return Vec::new();
    }
    let state = app.driving.state(seat);
    let state = state.filter(|state| state.problem.is_none());
    state.map_or_else(Vec::new, |state| {
        fitting(&state.commands, part)
            .into_iter()
            .cloned()
            .collect()
    })
}

/// Takes the keys that are for the list, before the field gets them. Returns where the
/// cursor goes if one was chosen.
pub fn keys(app: &mut App, ui: &Ui, seat: &Seat, text: &mut String) -> Option<usize> {
    let part = part_of(text)?;
    app.driving.marked.follow(text);
    if app.driving.marked.is_hidden {
        return None;
    }
    let all = found(app, seat, &part);
    let marked = &mut app.driving.marked;
    marked.index = marked.index.min(all.len().checked_sub(1)?);
    let pressed = |key| {
        ui.input_mut(|input| input.modifiers.is_none() && input.consume_key(Modifiers::NONE, key))
    };
    let count = all.len();
    if pressed(Key::ArrowDown) {
        (marked.index, marked.is_moved) = ((marked.index + 1) % count, true);
    }
    if pressed(Key::ArrowUp) {
        (marked.index, marked.is_moved) = ((marked.index + count - 1) % count, true);
    }
    if pressed(Key::Escape) {
        marked.is_hidden = true;
        return None;
    }
    let one = &all[marked.index];
    // A whole name runs with Enter at once.
    let is_whole = one.name.to_lowercase() == part && !is_blocked(one);
    if pressed(Key::Tab) || (!is_whole && pressed(Key::Enter)) {
        return take(app, one, text);
    }
    None
}

/// The list above the field. Returns the same as `keys`. Nothing for a text that is a
/// message.
pub fn show(app: &mut App, ui: &mut Ui, seat: &Seat, text: &mut String) -> Option<usize> {
    let part = part_of(text);
    let name = match typed(text) {
        Typed::Command { name, .. } => Some(name.to_owned()),
        Typed::Text => None,
    };
    if part.is_none() && name.is_none() {
        return None;
    }
    if let Some(off) = app.seat_is_off(seat) {
        let help = format!("Commands run only while it is there. {AS_TEXT}");
        say(ui, icons::WIFI_SLASH, &off, &help);
        return None;
    }
    if app.seat_is_locked(seat) {
        let help = "A command acts as you in this agent.";
        say(ui, icons::LOCK, "Your PIN shows the commands", help);
        if ui
            .add(Button::new("Unlock").icon(icons::LOCK_OPEN).small())
            .clicked()
        {
            app.overlay = Some(Overlay::Pin(PinPrompt::unlock()));
        }
        return None;
    }
    let known = app.driving.of(seat);
    if let Some(failure) = known.and_then(|known| known.failure.clone()) {
        failure_lines(ui, &failure);
        if ui.add(Button::new("Try again").small()).clicked() {
            app.driving.read_again(seat);
        }
        return None;
    }
    let Some(state) = known.and_then(|known| known.state.as_ref()) else {
        say(ui, icons::HOURGLASS, "Asking which commands it has", "");
        return None;
    };
    if let Some(problem) = &state.problem {
        failure_lines(ui, problem);
        kit::note(ui, AS_TEXT);
        return None;
    }
    let none = |ui: &mut Ui, name: &str| {
        let title = format!("{} has no command /{}", seat.who, one_line(name, 60));
        say(ui, icons::WARNING, &title, AS_TEXT);
    };
    let Some(part) = part else {
        let name = name.unwrap_or_default();
        match state.commands.iter().find(|one| one.name == name) {
            Some(one) => say(ui, sign(one), &format!("/{name}"), &about(one)),
            None => none(ui, &name),
        }
        return None;
    };
    app.driving.marked.follow(text);
    if app.driving.marked.is_hidden {
        return None;
    }
    let all = found(app, seat, &part);
    if all.is_empty() {
        none(ui, &part);
        return None;
    }
    let chosen = rows(app, ui, &all)?;
    take(app, &all[chosen], text)
}

/// Returns the one that was pressed.
fn rows(app: &mut App, ui: &mut Ui, all: &[AgentCommand]) -> Option<usize> {
    let marked = &mut app.driving.marked;
    marked.index = marked.index.min(all.len().saturating_sub(1));
    let is_moved = std::mem::take(&mut marked.is_moved);
    let index = marked.index;
    let mut pressed = None;
    let area = ScrollArea::vertical().id_salt("commands");
    area.max_height(TALLEST).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (at, one) in all.iter().enumerate() {
            let title = format!("/{}", one.name);
            let about = about(one);
            let tone = match is_blocked(one) {
                true => Tone::Warn,
                false => Tone::Plain,
            };
            let row = Tall {
                id: Id::unique(("command", &one.name)),
                name: &format!("{title}, {about}"),
                glyph: Some((sign(one), tone)),
                leads: false,
            };
            let drawn = kit::tall_row(ui, &row, |ui| {
                let p = Palette::of(ui);
                let color = if is_blocked(one) { p.soft } else { p.text };
                ui.label(
                    RichText::new(&title)
                        .font(theme::medium(theme::BODY))
                        .color(color),
                );
                kit::small(ui, about);
            });
            if at == index {
                let stroke = Stroke::new(1.5, Palette::of(ui).accent);
                let painter = ui.painter();
                painter.rect_stroke(drawn.rect, 8.0, stroke, StrokeKind::Inside);
                if is_moved {
                    drawn.scroll_to_me(None);
                }
            }
            if drawn.clicked() {
                pressed = Some(at);
            }
        }
    });
    kit::faint(ui, "Arrows choose, Tab takes it, Enter runs it.");
    pressed
}

fn sign(one: &AgentCommand) -> &'static str {
    match is_blocked(one) {
        true => icons::PROHIBIT,
        false => icons::CARET_RIGHT,
    }
}

fn say(ui: &mut Ui, glyph: &str, title: &str, help: &str) {
    ui.horizontal_top(|ui| {
        kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            kit::text(ui, title, theme::medium(theme::BODY), None);
            if !help.is_empty() {
                kit::small(ui, help);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use murmur_proto::usable;

    use super::*;

    fn command(name: &str, about: &str) -> AgentCommand {
        let source = CommandSource::BuiltIn;
        AgentCommand {
            name: name.into(),
            about: about.into(),
            source,
            usable: usable(name, source),
            screen: None,
        }
    }

    #[test]
    fn names_that_begin_so_come_first() {
        let all = [
            command("recap", "Say what happened"),
            command("compact", "Free up context"),
            command("context", "Show what fills it"),
            AgentCommand {
                screen: Some(ClaudeScreen::Context),
                ..command("clear", "Start anew, without the old context")
            },
        ];
        let names = |part| {
            let found = fitting(&all, part).into_iter();
            found.map(|one| one.name.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(names("con"), ["context", "clear", "compact"]);
        assert_eq!(names("xyz"), Vec::<&str>::new());
        assert_eq!(names("").len(), 4);
    }

    #[test]
    fn one_with_a_screen_of_murmur_is_not_blocked() {
        let mut clear = command("clear", "Start anew");
        assert!(is_blocked(&clear) && why_not(&clear).is_some());
        clear.screen = Some(ClaudeScreen::Context);
        assert!(!is_blocked(&clear) && why_not(&clear).is_none());
        let page = include_str!("../../../murmur-web/page/drive/usage.js");
        for one in [
            ClaudeScreen::Context,
            ClaudeScreen::Usage,
            ClaudeScreen::Status,
            ClaudeScreen::Servers,
            ClaudeScreen::Memory,
            ClaudeScreen::Skills,
        ] {
            clear.screen = Some(one);
            assert!(page.contains(&about(&clear)), "{one:?}");
        }
    }

    #[test]
    fn a_path_and_words_after_it_are_no_part_of_a_name() {
        assert_eq!(part_of("/Cle").as_deref(), Some("cle"));
        assert_eq!(part_of("/").as_deref(), Some(""));
        for none in ["/clear now", "/home/dev", " /clear", "clear"] {
            assert_eq!(part_of(none), None, "{none}");
        }
    }
}
