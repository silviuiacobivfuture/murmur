//! Starting agents, and their subagents, at the widths of a phone and a computer.

use eframe::egui::{self, Key, accesskit::Role};
use egui_kittest::kittest::Queryable;
use murmur_proto::StartStep;

use super::{
    Shots, open,
    support::{State, board, data, people, stage::Stage, starts, talks, work},
};

const AGENT: &str = "api-refactor@desk";

fn state() -> State {
    let mut state = data::busy();
    state.starting.password = true;
    state.status.approvals.clear();
    assert!(board::play("tasks", &mut state.status));
    state.work = work::sample();
    state.history = talks::talks();
    for command in ["subagents", "stopped", "start background"] {
        assert!(starts::play(
            command,
            &mut state.starting,
            &mut state.status
        ));
    }
    let told = starts::subagents::told(&state.status, "desk", "api-refactor");
    state.history.splice(0..0, told.into_iter().rev());
    state.pin = Some(starts::PIN.into());
    state.status.pin_set = true;
    state
}

fn unlock(stage: &mut Stage) {
    stage.click("Unlock");
    stage.write(starts::PIN);
    stage.key(Key::Enter);
    stage.settle();
}

pub fn all(shots: &Shots) {
    let wanted = std::env::var("SIZES").unwrap_or("360,390,430,1280".into());
    let sizes = wanted.split(',').map(|width| match width {
        "360" => (360.0, 780.0),
        "390" => (390.0, 844.0),
        "430" => (430.0, 932.0),
        _ => (1280.0, 800.0),
    });
    for size in sizes {
        for (theme, look) in [(egui::Theme::Light, "light"), (egui::Theme::Dark, "dark")] {
            let new = |state: State| {
                let mut stage = open(Some(state), size);
                stage.window.ctx.set_theme(theme);
                stage.view("Agents");
                stage
            };
            let name = |name: &str| format!("{name}-{}-{look}", size.0);
            sheet(shots, new, name);
            refused(shots, new, name);
            pages(shots, new, name);
        }
    }
}

fn sheet(shots: &Shots, new: impl Fn(State) -> Stage, name: impl Fn(&str) -> String) {
    let mut stage = new(state());
    shots.save(&mut stage, &name("agents"));
    stage.click("By project");
    shots.save(&mut stage, &name("agents-project"));
    stage.click("By machine");
    stage.click("New agent");
    shots.save(&mut stage, &name("locked"));
    unlock(&mut stage);
    stage.wait_for("Choose another folder");
    shots.save(&mut stage, &name("form"));
    stage.reach("Roles, project, model and effort, ");
    stage.scroll(600.0);
    shots.save(&mut stage, &name("form-more"));
    stage.scroll(-900.0);
    stage.reach("Choose another folder");
    shots.save(&mut stage, &name("folders"));
    stage.click("projects");
    shots.save(&mut stage, &name("folders-in"));
    stage.click("Cancel");
    stage.reach("Machine: ");
    shots.save(&mut stage, &name("machines"));
    stage
        .window
        .get_by_role_and_label(Role::MenuItemRadio, "laptop")
        .click();
    stage.settle();
    stage.wait_for("laptop does not start agents yet");
    shots.save(&mut stage, &name("allow"));
    stage.click("Allow it");
    shots.save(&mut stage, &name("permit"));
    stage.key(Key::Escape);
    stage.wait_for("laptop does not start agents yet");
    stage.key(Key::Escape);
    stage.click("New agent");
    stage.wait_for("Choose another folder");
    stage.click("Start agent");
    shots.save(&mut stage, &name("asked"));
    for (step, failure, hint, picture) in [
        (StartStep::Opened, None, Some(starts::trust()), "hint"),
        (
            StartStep::Opened,
            Some(starts::not_signed_in()),
            None,
            "failed",
        ),
        (StartStep::Joined, None, None, "joined"),
    ] {
        stage.daemon.as_ref().unwrap().change(|state| {
            let mut info = starts::info("s1", "shop", step);
            (info.failure, info.hint) = (failure, hint);
            starts::put(&mut state.status, "desk", info);
        });
        shots.save(&mut stage, &name(picture));
    }
}

fn refused(shots: &Shots, new: impl Fn(State) -> Stage, name: impl Fn(&str) -> String) {
    let mut bare = state();
    bare.pin = None;
    bare.status.pin_set = false;
    let mut stage = new(bare);
    stage.click("New agent");
    shots.save(&mut stage, &name("nopin"));
    for command in ["start missing", "start no-window", "start refuse"] {
        let mut state = state();
        starts::play(command, &mut state.starting, &mut state.status);
        let mut stage = new(state);
        stage.click("New agent");
        unlock(&mut stage);
        if command == "start refuse" {
            stage.click("Start agent");
        }
        shots.save(&mut stage, &name(&command[6..]));
    }
    let mut state = state();
    state.status.machines[1].online = false;
    let mut stage = new(state);
    stage.click("New agent");
    stage.pick("Machine: ", "laptop");
    shots.save(&mut stage, &name("away"));

    let mut members = data::busy();
    members.starting.allowed.push("build-box".parse().unwrap());
    for machine in &mut members.status.machines {
        machine.online = true;
    }
    let mut stage = new(members);
    stage.ctrl(Key::K);
    stage.write("Add agents");
    stage.key(Key::Enter);
    stage.wait_for("Price list");
    shots.save(&mut stage, &name("members"));

    let mut stage = new(people::shared());
    stage.click("New agent");
    let daemon = stage.daemon.as_ref().unwrap().state.clone();
    let theirs = {
        let state = daemon.lock().unwrap();
        let mut machines = state.status.machines.iter();
        machines
            .find(|one| one.is_foreign)
            .unwrap()
            .name
            .to_string()
    };
    stage.pick("Machine: ", &theirs);
    shots.save(&mut stage, &name("foreign"));
    let mut state = people::shared();
    starts::asked(&mut state.status);
    shots.save(&mut new(state), &name("answers"));
}

fn pages(shots: &Shots, new: impl Fn(State) -> Stage, name: impl Fn(&str) -> String) {
    let mut state = state();
    starts::wish(&mut state.status, "desk");
    starts::play("start hint", &mut state.starting, &mut state.status);
    let mut stage = new(state);
    shots.save(&mut stage, &name("rows"));
    stage.open_work(AGENT);
    unlock(&mut stage);
    shots.save(&mut stage, &name("work"));
    stage.click(&format!("More for {AGENT}"));
    shots.save(&mut stage, &name("menu"));
    stage.key(Key::Escape);
    stage.click("Its settings");
    shots.save(&mut stage, &name("about"));
    stage.click("Subagents 2");
    shots.save(&mut stage, &name("subagents"));
    stage.click_on("Find where the login is checked, ");
    shots.save(&mut stage, &name("subagent"));
    stage.click("Back");
    stage.click_on("Plan the new basket, ");
    shots.save(&mut stage, &name("subagent-over"));
}
