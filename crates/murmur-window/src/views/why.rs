//! Why a message waits for the Human: which setting decides about it.

use eframe::egui::{Ui, accesskit::Live};
use murmur_core::{Line, Policy};
use murmur_proto::{Item, Request, TeamAsk};

use crate::{
    app::{App, View},
    kit::{self, Button},
    manage::Manage,
    threads,
};

/// Says why a message waits, once the Human asks.
pub fn show(app: &mut App, ui: &mut Ui, room: &str, item: &Item) {
    let Some(message) = threads::message(item) else {
        return;
    };
    let names = app.names_in(room);
    let Some(from) = names.author(item, message) else {
        return;
    };
    let to = names.receiver(message);
    let Some(verdict) = app.managing.verdicts.get(&item.id).cloned() else {
        let ask = Button::new("Why does it wait?").bare().small();
        if ui.add(ask.blocked(app.model.blocked())).clicked() {
            let request = Request::Team(TeamAsk::Why { from, to });
            app.act_in(room, Manage::Why(item.id).into(), request);
        }
        return;
    };
    let (agent, machine) = (&to.agent, &to.machine);
    let says = match &verdict.because {
        _ if verdict.policy != Policy::Ask => "It would pass now. It waits because it came before \
                                               that, or because agents wrote for long without you."
            .into(),
        Line::Member { team } => format!("{agent} is set to Ask in @{team}."),
        Line::Agent => format!("{to} is set to Ask."),
        Line::Team { team } => format!("@{team} is set to Ask between its members."),
        Line::Machine => format!("Agents on {machine} are set to Ask."),
        Line::Default => format!("Nothing is set for {to}, and murmur then asks you."),
    };
    let mut goes = false;
    ui.horizontal_wrapped(|ui| {
        let said = kit::note(ui, says);
        ui.ctx().accesskit_node_builder(said.id, |node| {
            node.set_live(Live::Polite);
        });
        if app.is_here(room) && verdict.policy == Policy::Ask {
            goes = ui.add(Button::new("Change that").small()).clicked();
        }
    });
    if !goes {
        return;
    }
    match verdict.because {
        Line::Member { team } | Line::Team { team } => app.open_team(team),
        _ => app.go(View::Settings),
    }
}
