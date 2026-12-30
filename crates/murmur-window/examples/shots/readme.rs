//! The pictures of the README, so that it never shows other words than the
//! window. They go to `docs/images`.

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use murmur_proto::WorkRole;

use super::{
    Shots, open,
    support::{State, board, cards, data, herdr, managed, settings},
    widths,
};

const SIZE: (f32, f32) = (1280.0, 800.0);

pub fn all(shots: &Shots) {
    let mut stage = open(Some(widths::state()), SIZE);
    stage.view("Agents");
    shots.save(&mut stage, "overview");

    for (size, name) in [(SIZE, "approvals"), ((390.0, 800.0), "phone")] {
        let mut state = data::busy();
        state.status.approvals.clear();
        state.status.lead = Some("reviewer@desk".parse().unwrap());
        state.status.settings.lacks.clear();
        state.status.dialogs = vec![cards::permission(1, cards::COMMAND, false)];
        let mut stage = open(Some(state), size);
        stage.ctrl(Key::Num1);
        shots.save(&mut stage, name);
    }

    let mut stage = open(Some(shop()), (700.0, 900.0));
    stage.view("Tasks");
    shots.save(&mut stage, "tasks");

    let mut state = shop();
    state.status.approvals.clear();
    let mut stage = open(Some(state), (1280.0, 900.0));
    stage.room("home");
    let last = stage
        .window
        .get_all_by_label_contains("Frontend: settings page");
    last.last().unwrap().scroll_to_me();
    shots.save(&mut stage, "room");

    let mut state = herdr::state();
    // It has some HTML to test with.
    for line in state.work.transcripts.values_mut().flatten() {
        let end = line.text.find(" <img").unwrap_or(line.text.len());
        line.text.truncate(end);
    }
    let mut stage = herdr::open(Some(state), herdr::LARGE, "dark", |builder| builder.wgpu());
    shots.save(&mut stage, "panes");
}

/// A room that is ready, with tasks of two projects.
fn shop() -> State {
    let mut state = data::busy();
    assert!(board::play("tasks", &mut state.status));
    managed::managed(&mut state.status);
    settings::own_only(&mut state.status);
    let settings = &mut state.status.settings;
    settings.lacks.clear();
    for one in &mut settings.agents {
        one.counts = true;
    }
    let mut agents = settings.agents.iter_mut();
    let lead = agents.find(|one| one.agent.agent.as_str() == "design-tokens");
    let lead = lead.unwrap();
    lead.roles = Vec::<WorkRole>::new();
    lead.project = None;
    state.status.lead = Some(lead.agent.clone());
    state
}
