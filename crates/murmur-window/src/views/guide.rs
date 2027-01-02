//! The steps to the first answer of an agent, and what can be added later: the list of
//! `murmur_proto::Guide`, which the page and the terminal show with the same words. It is
//! all that there is without a room, and the Inbox has it until an agent answered.

use std::sync::Arc;

use eframe::egui::Ui;
use murmur_core::{Policy, Recipient};
use murmur_proto::{
    ADD_OPEN, ApprovalOf, ArrangeAsk, CREATE, Change, GUIDE, Guide, GuideLine, GuideMark,
    GuideStep, LOG_IN, Request, START, Status, Step,
};

use super::{all_rooms, home, humans, joining, places, room_ready, serving};
use crate::{
    action::{Action, PinChange},
    app::{App, View},
    icons,
    kit::{self, Button, Went, icon_button},
    manage::Manage,
    overlays::{Overlay, finder::Finder, on_phone::OnPhone, own, pin::PinPrompt, room},
    theme,
};

pub fn of(app: &App) -> Option<(Arc<Status>, Guide)> {
    let status = app.model.status.clone()?;
    let guide = Guide::of(&status)?;
    Some((status, guide))
}

/// Whether the Inbox shows the list, which then says what else would be said there.
pub fn is_on_home(app: &App) -> bool {
    of(app).is_some_and(|(_, guide)| guide.is_on_home())
}

/// Why there is no list.
fn none(app: &App, ui: &mut Ui) {
    let status = app.model.status.as_ref();
    let is_in_room = status.is_some_and(|status| status.room.is_some());
    kit::note(
        ui,
        match is_in_room {
            true => "murmur on this machine is too old for the list. Update it.",
            false => "Make or join a room first. The list then shows the next step.",
        },
    );
}

/// Where this machine is in no room yet.
pub fn without_room(app: &mut App, ui: &mut Ui) {
    let about = "A room connects your machines and their agents. Three steps lead to the first \
                 answer of an agent.";
    kit::empty(
        ui,
        icons::LAPTOP,
        "This machine is not in a room yet",
        about,
    );
    let Some((status, guide)) = of(app) else {
        all_rooms::begin(app, ui);
        return;
    };
    kit::column(ui, "setup", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        kit::section_title(ui, GUIDE, |ui| {
            kit::faint(ui, guide.progress());
        });
        kit::block(ui, |ui| list(app, ui, &status, &guide.steps, false));
        kit::controls(ui, |ui| places::accept(app, ui));
    });
}

/// The list as a view of its own.
pub fn show(app: &mut App, ui: &mut Ui) {
    let height = if theme::is_small(ui) { 44.0 } else { 36.0 };
    let found = of(app);
    kit::line(ui, height, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "Back (Esc)").clicked() {
            app.go_back();
        }
        kit::text(ui, GUIDE, theme::bold(theme::PAGE), None);
        if let Some((_, guide)) = &found {
            kit::faint(ui, guide.progress());
        }
    });
    let Some((status, guide)) = found else {
        none(app, ui);
        return;
    };
    kit::column(ui, "guide", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        let (extra, needed): (Vec<_>, Vec<_>) =
            guide.steps.iter().cloned().partition(|step| step.is_extra);
        kit::block(ui, |ui| list(app, ui, &status, &needed, true));
        kit::section_title(ui, "If you want", |_| {});
        kit::block(ui, |ui| list(app, ui, &status, &extra, true));
        if guide.hidden && !guide.is_ready {
            let show = Button::new("Show this list in the Inbox");
            if ui.add(show.blocked(app.model.blocked())).clicked() {
                set(app, false, skipped(&guide));
            }
        }
    });
}

/// The same in the Inbox, with the controls of the step that is next.
pub fn part(app: &mut App, ui: &mut Ui) {
    let Some((status, guide)) = of(app).filter(|(_, guide)| guide.is_on_home()) else {
        return;
    };
    kit::section_title(ui, GUIDE, |ui| {
        let hide = Button::new("Hide").small();
        let hide = hide.tip("You find the list again under Settings");
        if ui.add(hide.blocked(app.model.blocked())).clicked() {
            set(app, true, skipped(&guide));
        }
        kit::faint(ui, guide.progress());
    });
    kit::block(ui, |ui| {
        let needed = guide.steps.iter().filter(|step| !step.is_extra);
        list(
            app,
            ui,
            &status,
            &needed.cloned().collect::<Vec<_>>(),
            false,
        );
        let more = "Your phone, a PIN, tasks and more.";
        let is_small = theme::is_small(ui);
        if is_small {
            kit::note(ui, more);
        }
        kit::controls(ui, |ui| {
            if ui.add(Button::new("Show all steps")).clicked() {
                app.go(View::Guide);
            }
            if !is_small {
                kit::note(ui, more);
            }
        });
    });
    ui.add_space(home::AFTER);
}

/// At most one line, once the room works.
pub fn quiet(app: &mut App, ui: &mut Ui) {
    let Some((_, guide)) = of(app) else { return };
    let Some(text) = &guide.quiet else { return };
    ui.horizontal_wrapped(|ui| {
        kit::faint(ui, text);
        if ui.add(Button::new("Open").small()).clicked() {
            app.go(View::Guide);
        }
        let hide = Button::new("Hide").small();
        if ui.add(hide.blocked(app.model.blocked())).clicked() {
            set(app, true, skipped(&guide));
        }
    });
}

/// In the settings: how far it is, and the way to the list.
pub fn setting(app: &mut App, ui: &mut Ui) {
    let Some((_, guide)) = of(app) else {
        none(app, ui);
        return;
    };
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            if ui.add(Button::new("Open the list")).clicked() {
                app.go(View::Guide);
            }
            let state = match guide.now() {
                Some(step) => format!("{}. Next: {}", guide.progress(), step.title),
                None => "All steps are done".into(),
            };
            ui.with_layout(
                eframe::egui::Layout::left_to_right(eframe::egui::Align::Center),
                |ui| kit::text(ui, state, theme::regular(theme::BODY), None),
            );
        });
    });
}

fn skipped(guide: &Guide) -> Vec<Step> {
    let skipped = guide.steps.iter();
    let skipped = skipped.filter(|step| step.mark == GuideMark::Skipped);
    skipped.map(|step| step.step).collect()
}

fn set(app: &mut App, hidden: bool, skipped: Vec<Step>) {
    let request = Request::Arrange(ArrangeAsk::SetGuide { hidden, skipped });
    app.act(Manage::Guide.into(), request);
}

/// `all` also shows how to do what is not next.
fn list(app: &mut App, ui: &mut Ui, status: &Status, steps: &[GuideStep], all: bool) {
    let drawn: Vec<_> = steps
        .iter()
        .map(|step| kit::Step {
            title: step.title,
            went: match step.mark {
                GuideMark::Done => Went::Done,
                GuideMark::Now => Went::Now,
                _ if step.is_extra => Went::Optional,
                _ if all => Went::Open,
                _ => Went::Later,
            },
            said: (step.mark != GuideMark::Done).then_some(step.word),
        })
        .collect();
    kit::steps(ui, &drawn, |ui, index| {
        body(app, ui, status, &steps[index], all);
    });
}

fn body(app: &mut App, ui: &mut Ui, status: &Status, step: &GuideStep, all: bool) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let is_done = step.mark == GuideMark::Done;
    if !is_done {
        kit::note(ui, step.why);
    }
    kit::details(ui, &step.state);
    if is_done && !all {
        return;
    }
    for line in &step.lines {
        shown(app, ui, line);
    }
    if step.action.is_none() && !step.can_skip {
        return;
    }
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = eframe::egui::vec2(8.0, 8.0);
        buttons(app, ui, status, step);
        if step.can_skip {
            skip(app, ui, status, step);
        }
    });
}

fn skip(app: &mut App, ui: &mut Ui, status: &Status, step: &GuideStep) {
    let is_skipped = step.mark == GuideMark::Skipped;
    let word = if is_skipped { "Do not skip" } else { "Skip" };
    let name = format!("{word}: {}", step.title);
    let button = Button::new(word).named(&name);
    if !ui.add(button.blocked(app.model.blocked())).clicked() {
        return;
    }
    let facts = status.guide.clone().unwrap_or_default();
    let mut skipped = facts.skipped;
    skipped.retain(|one| *one != step.step);
    if !is_skipped {
        skipped.push(step.step);
    }
    set(app, facts.hidden, skipped);
}

/// A line about how to do it. What has to be typed has a button that copies it.
fn shown(app: &mut App, ui: &mut Ui, line: &GuideLine) {
    let Some(copy) = &line.copy else {
        kit::note(ui, &line.text);
        return;
    };
    kit::note(ui, &line.text);
    if joining::command_line(ui, copy) {
        copied(app, ui, copy);
    }
}

fn copied(app: &mut App, ui: &Ui, text: &str) {
    ui.ctx().copy_text(text.to_owned());
    app.notices.done("Copied. Paste it there".into(), None);
}

fn buttons(app: &mut App, ui: &mut Ui, status: &Status, step: &GuideStep) {
    let Some(word) = step.action else { return };
    let guest = app.model.guest();
    let blocked = app.model.blocked();
    let button = match step.mark {
        GuideMark::Now => Button::new(word).primary(),
        _ => Button::new(word),
    };
    match step.step {
        Step::Roles if word == "Choose the lead" => {
            return room_ready::choose_lead(app, ui, word, word, None);
        }
        Step::Roles if word == "Choose a worker" => {
            return room_ready::choose_worker(app, ui, status);
        }
        Step::Pin => {
            let blocked = blocked.or(guest.as_deref());
            if ui.add(button.blocked(blocked)).clicked() {
                app.overlay = Some(Overlay::Pin(PinPrompt::edit(PinChange::Set)));
            }
            return;
        }
        // Copying works without the daemon.
        Step::Machines | Step::Keys => {
            if ui.add(button).clicked()
                && let Some(copy) = step.lines.iter().find_map(|line| line.copy.as_ref())
            {
                copied(app, ui, copy);
            }
            return;
        }
        _ => {}
    }
    if ui.add(button.blocked(blocked)).clicked() {
        press(app, status, step.step, word);
    }
    if let Some(other) = step.other {
        let button = Button::new(other).blocked(app.model.blocked());
        if ui.add(button).clicked() {
            press(app, status, step.step, other);
        }
    }
}

fn approve(app: &mut App, policy: Policy) {
    app.propose(Change::Approval {
        of: ApprovalOf::Room,
        policy: Some(policy),
    });
}

/// Each opens the dialog that is there for it anyway. `word` is on the button, for steps
/// with two of them.
fn press(app: &mut App, status: &Status, step: Step, word: &str) {
    match step {
        Step::Passing if word == "Use Auto" => approve(app, Policy::Auto),
        Step::Room if word == LOG_IN => app.open_own(own::What::Find),
        Step::Room if word == CREATE => app.edit_room(room::What::Create),
        Step::Room => app.edit_room(room::What::Join),
        Step::Talk if word == START => app.new_agent(),
        Step::Talk if word == ADD_OPEN => app.choose_members(),
        Step::Agents | Step::Roles => app.choose_members(),
        Step::Passing => approve(app, Policy::Ask),
        Step::Talk => match status.lead.clone() {
            Some(lead) => app.open(Recipient::Agent(lead)),
            None => app.overlay = Some(Overlay::Finder(Finder::write())),
        },
        Step::Phone if serving::address(status).is_none() => {
            app.act(Action::Web(true), Request::SetWeb { enabled: true });
        }
        Step::Phone => {
            app.overlay = Some(Overlay::OnPhone(OnPhone::new(status.phones.clone())));
        }
        Step::Tasks => app.go(View::Plane),
        Step::Colleague => humans::invite_somebody(app),
        // The person does what Tailscale needs.
        Step::Net | Step::Machines | Step::Keys | Step::Pin => {}
    }
}
