//! Who gave this Human access, and what each guest had done here, also after the end of
//! their access.

use eframe::egui::{Id, Ui};
use murmur_core::{Address, Label, Recipient};
use murmur_proto::GuestDone;

use crate::{
    app::App,
    icons,
    kit::{self, Button},
    looks::Whose,
    share::{Borrowed, words},
    text,
    theme::{self, Palette, Tone},
};

const FIRST: usize = 5;
const MORE: usize = 20;

/// A way to the room of somebody who gave access in this one.
pub fn gave(app: &mut App, ui: &mut Ui, one: &Borrowed) {
    let title = format!("{} gave you access", one.owner());
    let state = one.state(text::now());
    let name = format!("{title}. {state}");
    let row = kit::Tall {
        id: Id::unique(("gave access", &one.key)),
        name: &name,
        glyph: None,
        leads: true,
    };
    let response = kit::tall_row(ui, &row, |ui| {
        ui.horizontal_top(|ui| {
            kit::who_icon(ui, Whose::Shared, theme::ICON_LIST);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let color = Palette::of(ui).shared;
                kit::text_in(ui, title, theme::medium(theme::BODY), color);
                kit::small(ui, state);
            });
        });
    });
    if response.clicked() {
        app.open_shared(&one.key, None);
    }
}

/// It is asked for while this is looked at.
pub fn did(app: &mut App, ui: &mut Ui, name: &Label) {
    app.want_done(name);
    let here = app.here();
    let has_access = app.shares.given_to(&here, name).is_some();
    let Some(did) = app.shares.did(&here, name) else {
        return;
    };
    // Somebody who never had access has no list, so that is no news.
    let is_told = has_access || !did.list.is_empty();
    let failure = did.failure.as_ref().filter(|_| is_told);
    let failure = failure.map(|failure| text::clean(&failure.message));
    if did.list.is_empty() && failure.is_none() {
        return;
    }
    let count = FIRST + did.more;
    let all: Vec<_> = did.list.iter().take(count).cloned().collect();
    let left = did.list.len() - all.len();
    ui.add_space(8.0);
    kit::heading(ui, &format!("What {name} did"));
    if let Some(failure) = failure {
        let words = format!("The newest may be missing: {failure}");
        kit::sign(ui, icons::WARNING_CIRCLE, &words, Tone::Bad);
    }
    for (index, one) in all.iter().enumerate() {
        row(app, ui, (name, index), one);
    }
    if left > 0 {
        let label = format!("Show {} more", left.min(MORE));
        let long = format!("Show more of what {name} did");
        if ui.add(Button::new(&label).named(&long)).clicked() {
            app.shares.more_done(&here, name, MORE);
        }
    }
}

/// An agent that is still there can be opened.
fn row(app: &mut App, ui: &mut Ui, place: (&Label, usize), one: &GuestDone) {
    let (glyph, said, agent) = words::done(one.act.as_ref());
    let when = text::when(one.at.millis, text::now());
    let who = agent.map(|agent| Address {
        agent: agent.clone(),
        machine: one.machine.clone(),
    });
    let who = who.filter(|who| app.model.agent(who).is_some());
    let name = match &who {
        Some(who) => format!("{said}, {when}. Open {who}"),
        None => format!("{said}, {when}"),
    };
    let row = kit::Tall {
        id: Id::unique(("what a guest did", place)),
        name: &name,
        glyph: None,
        leads: who.is_some(),
    };
    let contents = |ui: &mut Ui| {
        ui.horizontal_top(|ui| {
            let color = Whose::Shared.color(&Palette::of(ui));
            kit::icon_in(ui, glyph, theme::ICON_LIST, color);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                kit::two_lines(ui, &said);
                let words = format!("{when} · {}", one.machine);
                kit::small(ui, words).on_hover_text(text::exact(one.at.millis));
            });
        });
    };
    match who {
        Some(who) => {
            if kit::tall_row(ui, &row, contents).clicked() {
                app.open(Recipient::Agent(who));
            }
        }
        // Nothing to press.
        None => {
            ui.push_id(row.id, |ui| {
                ui.add_space(8.0);
                contents(ui);
                ui.add_space(8.0);
            });
        }
    }
}
