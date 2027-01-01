//! Claude helps to write a text. It gets the text of the editor and the words of the
//! Human, and gives a whole new text, shown as what it would change. Nothing is saved.

use std::time::Duration;

use eframe::egui::{Id, Key, Modifiers, Ui};
use murmur_proto::{ContextAsk, ContextOf, HelpTurn, MAX_HELP_WISH};

use super::{doc, main_if_narrow, plain, sign};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    overlays::failure_lines,
    text,
    texts::{Tab, Telling},
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    let id = doc(app).help.id.clone();
    let is_busy = !id.is_empty()
        && app.is_pending(|action| matches!(action, crate::action::Action::Telling(telling) if matches!(&**telling, Telling::Help(_, one) if *one == id)));
    if let Some(failure) = doc(app).help.failure.clone() {
        failure_lines(ui, &failure);
    }
    if is_busy {
        return busy(app, ui, &id);
    }
    let is_first = doc(app).help.text.is_none();
    if !is_first {
        proposed(app, ui);
    }
    ask(app, ui, is_first);
}

fn busy(app: &mut App, ui: &mut Ui, id: &str) {
    let help = &doc(app).help;
    sign(ui, icons::HOURGLASS, Tone::Agent, "Claude writes", false);
    plain(ui, &help.asked);
    let since = text::span(help.since, text::now());
    kit::note(
        ui,
        format!(
            "For {since}. It can take up to 3 minutes. You can look at other things in this room."
        ),
    );
    ui.ctx().request_repaint_after(Duration::from_secs(1));
    if ui.add(Button::new("Stop")).clicked() {
        // Its answer is for nobody any more.
        doc(app).help.id.clear();
        app.on_text(Telling::StopHelp, ContextAsk::StopHelp { id: id.into() });
    }
}

fn proposed(app: &mut App, ui: &mut Ui) {
    let doc = doc(app);
    let Some((new, note)) = doc.help.text.clone() else {
        return;
    };
    if !note.is_empty() {
        plain(ui, &note);
    }
    kit::diff(ui, doc.shown(), &new);
    let (mut uses, mut forgets) = (false, false);
    kit::controls(ui, |ui| {
        let button = main_if_narrow(ui, Button::new("Use this text").icon(icons::CHECK));
        uses = ui.add(button).clicked();
        forgets = ui.add(Button::new("Forget it")).clicked();
    });
    kit::note(
        ui,
        "It then stands in the editor. You can change it there before you save it.",
    );
    if forgets {
        let help = &mut doc.help;
        help.text = None;
        help.turns.clear();
    } else if uses {
        let is_narrow = theme::is_narrow(ui.ctx());
        let words = "Claude's text is in the editor, and not saved yet";
        app.replace_draft(words, |doc| {
            let wish = std::mem::take(&mut doc.help.asked);
            let text = new.clone();
            doc.help.turns.push(HelpTurn { wish, text });
            doc.help.text = None;
            doc.edit(new);
            if is_narrow {
                doc.tab = Tab::Text;
            }
        });
    }
}

/// Something that Claude gets if the Human wants it.
fn choice(ui: &mut Ui, on: &mut bool, label: &str, about: &str) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        kit::check(ui, on, label);
        ui.horizontal(|ui| {
            // Below the words, and not below the box.
            ui.add_space(15.0);
            kit::details(ui, about);
        });
    });
}

fn ask(app: &mut App, ui: &mut Ui, is_first: bool) {
    let blocked = app.model.blocked();
    let agent = match &app.texts.of {
        ContextOf::Agent(agent) => Some(app.model.title(agent)),
        ContextOf::Global | ContextOf::Room => None,
    };
    let help = &mut doc(app).help;
    let label = match is_first {
        true => "What do you want the text to say?",
        false => "What should Claude change?",
    };
    kit::text(ui, label, theme::medium(theme::BODY), None);
    let field = kit::Area {
        id: Id::unique("text wish"),
        hint: match is_first {
            true => "In your own words and language",
            false => "For example: shorter, and add the tests",
        },
        name: label,
        enabled: true,
        goes_on: false,
        limit: MAX_HELP_WISH,
    }
    .show(ui, &mut help.wish);
    if is_first {
        let mut is_told = !help.is_without_facts;
        let about = "The names, roles and projects of its agents.";
        choice(ui, &mut is_told, "Tell Claude about the room", about);
        help.is_without_facts = !is_told;
        if let Some(agent) = agent {
            let label = format!("Let Claude read the folder of {agent}");
            let about = "It cannot change it. Files with passwords stay closed.";
            choice(ui, &mut help.folder, &label, about);
        }
    }
    let is_empty = help.wish.trim().is_empty();
    let reason = blocked.or(is_empty.then_some("Say first what you want"));
    let button = Button::new(if is_first { "Ask Claude" } else { "Ask again" });
    let button = match is_first {
        true => main_if_narrow(ui, button),
        false => button,
    };
    let button = button.tip("Ask (Ctrl+Enter)").blocked(reason);
    let is_sent = field.has_focus()
        && ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Enter));
    if (kit::controls(ui, |ui| ui.add(button)).clicked() || is_sent) && reason.is_none() {
        app.ask_claude();
    }
    if is_first {
        let help = "Claude gets the text of the editor and your words. murmur saves nothing \
                    before you do. It uses your Claude plan.";
        kit::note(ui, help);
    }
}
