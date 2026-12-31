//! The way to the map. What waits comes first and can fill the screen, so a line above it
//! says that the map is there.

use eframe::egui::{Align, Id, Pos2, Rect, Ui, vec2};

use crate::{
    app::App,
    icons,
    kit::{self, Button},
    text::plural,
};

/// In the second one the agent has the focus, and asks to be seen itself.
const FRAMES: u8 = 2;

fn wanted() -> Id {
    Id::unique("go to the map")
}

pub fn way(app: &App, ui: &mut Ui) {
    let machines = app.model.status.iter().flat_map(|now| &now.machines);
    let count = machines.map(|one| one.agents.len()).sum::<usize>() as u64;
    if count == 0 {
        return;
    }
    let words = format!("Go to the map: {}", plural(count, "agent", "agents"));
    let go = Button::new(&words).icon(icons::ARROW_DOWN);
    if ui.add(go).clicked() {
        ui.data_mut(|data| data.insert_temp(wanted(), FRAMES));
    }
}

/// Shows the map from its title on, if the Human asked for it. The arrow keys go on
/// from its marked agent.
pub fn reach(ui: &Ui, title: Pos2, marked: Option<Id>) {
    let Some(left) = ui.data_mut(|data| data.remove_temp::<u8>(wanted())) else {
        return;
    };
    if left == FRAMES
        && let Some(id) = marked
    {
        kit::marks::mark(ui.ctx(), id);
    }
    if left > 1 {
        ui.data_mut(|data| data.insert_temp(wanted(), left - 1));
        ui.ctx().request_repaint();
    }
    let top = Rect::from_min_size(title, vec2(1.0, ui.clip_rect().height()));
    ui.scroll_to_rect(top, Some(Align::TOP));
}
