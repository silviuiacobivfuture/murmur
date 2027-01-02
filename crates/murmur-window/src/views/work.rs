//! What an agent did, newest at the end, with everything to open. Beside it,
//! what it exchanged with others, and everything about it.

use eframe::egui::{Align, Layout, Rect, Ui, UiBuilder, Vec2};
use murmur_core::{Address, Label, Recipient};
use murmur_proto::Failure;

use super::{
    agent_about, agent_acts, composer, fleet, other_side, painted, subagent, subagents,
    work_entry::Wish, work_lines, work_list, work_talks, work_tree,
};
use crate::{
    action::PinChange,
    app::App,
    herdr::{self, look},
    icons,
    kit::{self, Button, icon_button},
    overlays::{Overlay, login, pin::PinPrompt},
    text, theme,
    work::{STEP, Tab, talks::Filter},
};

/// The room for how an agent is, and whose it is, after its name.
const STATE: f32 = 220.0;

const FILTERS: [(Filter, &str); 3] = [
    (Filter::All, "Everybody"),
    (Filter::Human, "Human"),
    (Filter::Agents, "Agents"),
];

/// Shows the agent that `App::open_work` was called for.
pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(who) = app.work.who.clone() else {
        let help = "Choose one in Agents.";
        return kit::empty(ui, icons::ROBOT, "No agent is chosen", help);
    };
    if let Some(id) = app.work.subagent.clone() {
        return subagent::show(app, ui, &who, &id);
    }
    let with = Recipient::Agent(who.clone());
    let title = app.model.title(&who);
    let named = app.model.named(&who);
    let whose = app.model.look_of(&who, None);
    let filter = app.work.talks.filter;
    // The choice is beside the title where there is room.
    let beside = !theme::is_narrow(ui.ctx());
    kit::controls(ui, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "Back").clicked() {
            app.go_back();
        }
        kit::right(ui, |ui| {
            agent_acts::button(app, ui, &with);
            if beside {
                tabs(app, ui, filter);
            }
            if !beside {
                other_side::about(app, ui, &with);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let name = |ui: &mut Ui| {
                    kit::who_name(ui, &whose, &named, theme::bold(theme::PAGE), "")
                        .on_hover_text(&title);
                };
                if !beside {
                    return name(ui);
                }
                // How it is belongs to the name, and not to the tabs.
                ui.scope(|ui| {
                    ui.set_max_width((ui.available_width() - STATE).max(80.0));
                    name(ui);
                });
                other_side::about(app, ui, &with);
            });
        });
    });
    let is_talk = matches!(app.work.tab, Tab::Work | Tab::With);
    if is_talk {
        other_side::whereabouts(app, ui, &with, true);
    }
    if !beside {
        tabs(app, ui, filter);
    }
    // What it may do is no conversation.
    if is_talk {
        kit::foot(ui, "composer", |ui| composer::show(app, ui, &with));
    }
    match app.work.tab {
        Tab::About => agent_about::show(app, ui, &who),
        Tab::Subagents => subagents::show(app, ui, &who),
        Tab::Work => {
            if !(cannot_read(app, ui, &who) || nothing_read(app, ui, &who, &title)) {
                list(app, ui, &who, work_tree::work);
            }
        }
        Tab::With => {
            if let Some(filter) = choice(ui, "filter", &FILTERS, filter) {
                app.work.choose(Tab::With, filter);
            }
            let talks = &app.work.talks;
            if talks.is_loaded || talks.failure.is_some() {
                list(app, ui, &who, work_talks::lines);
            } else {
                kit::loading(ui, "Loading messages");
            }
        }
    }
}

/// The work alone, as a pane of the layout herdr shows it.
pub fn pane(app: &mut App, ui: &mut Ui, who: &Address, title: &str) {
    if !(cannot_read(app, ui, who) || nothing_read(app, ui, who, title)) {
        list(app, ui, who, herdr::entry::lines);
    }
}

fn tabs(app: &mut App, ui: &mut Ui, filter: Filter) {
    let found = app.work.who.as_ref().and_then(|who| app.model.agent(who));
    let running = found.map_or(0, |(machine, agent)| subagents::running(machine, agent));
    let subagents = match running {
        0 => "Subagents".to_owned(),
        count => format!("Subagents {count}"),
    };
    let tabs = [
        (Tab::Work, "Work"),
        (Tab::Subagents, &subagents),
        (Tab::With, "With others"),
        (Tab::About, "Its settings"),
    ];
    if let Some(tab) = choice(ui, "tab", &tabs, app.work.tab) {
        app.work.choose(tab, filter);
    }
}

fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    options: &[(T, &str)],
    current: T,
) -> Option<T> {
    // Changes the spacing, which is not for what comes after it.
    ui.push_id(name, |ui| kit::segmented(ui, options, Some(current)))
        .inner
}

pub fn list(
    app: &mut App,
    ui: &mut Ui,
    who: &Address,
    make: fn(&App, &Address) -> work_lines::Lines,
) {
    let place = ui.available_rect_before_wrap();
    let mut wish = None;
    let is_near = work_list::show(app, ui, who, make, &mut wish);
    if app.work.list.is_at_end() {
        app.work.fresh = 0;
    } else if app.work.fresh > 0 {
        below(app, ui, place);
    }
    if let Some(wish) = wish {
        carry_out(app, ui, wish);
    } else if is_near {
        earlier(app, ui, who);
    }
}

/// What came while the Human was reading further up.
fn below(app: &mut App, ui: &mut Ui, list: Rect) {
    let label = format!("{} new below", app.work.fresh);
    if look::is_on(ui) {
        let label = format!("↓ {} new", app.work.fresh);
        if herdr::entry::below(ui, list, &label) {
            app.work.list.go_to_end();
            app.work.fresh = 0;
            ui.ctx().request_repaint();
        }
        return;
    }
    let height = theme::pressable(ui, 26.0);
    let top = list.bottom() - height - 10.0;
    let place = Rect::from_min_size(
        eframe::egui::pos2(list.left(), top),
        Vec2::new(list.width(), height),
    );
    let builder = UiBuilder::new().id_salt("fresh").max_rect(place);
    let mut above = ui.new_child(builder.layout(Layout::top_down(Align::Center)));
    let button = Button::new(&label).icon(icons::ARROW_DOWN).primary();
    if above.add(button.small()).clicked() {
        app.work.list.go_to_end();
        app.work.fresh = 0;
        ui.ctx().request_repaint();
    }
}

pub fn carry_out(app: &mut App, ui: &Ui, wish: Wish) {
    match wish {
        Wish::Toggle(place) => app.work.toggle(place),
        Wish::More(track, piece) => app.load_block(&track, &piece),
        Wish::LookAgain(track, step) => app.look_again(&track, &step),
        Wish::Earlier(track) => {
            app.retry_work(&track);
            app.load_work(&track);
        }
        Wish::Through(text) => {
            if let (Some(who), Some(id)) = (app.work.who.clone(), app.work.subagent.clone()) {
                app.tell(who, id, text, true);
            }
        }
        Wish::Go(goes) => painted::go(app, ui, goes),
        Wish::EarlierTalks => {
            app.work.talks.failure = None;
            app.load_talks(true);
        }
    }
}

/// Shows more when the start comes near.
fn earlier(app: &mut App, ui: &Ui, who: &Address) {
    let has_hidden = match (app.work.tab, app.work.track(&None)) {
        _ if app.work.subagent.is_some() => return,
        (_, None) | (Tab::About | Tab::Subagents, _) => return,
        (Tab::Work, Some(track)) if track.stuck.is_some() => return,
        (Tab::Work, Some(track)) => track.blocks.len() > app.work.shown,
        (Tab::With, Some(track)) => app.work.talks.merged(track).len() > app.work.shown,
    };
    if has_hidden {
        app.work.shown += STEP;
        app.work.version += 1;
        ui.ctx().request_repaint();
    } else if app.work.tab == Tab::With {
        app.load_talks(true);
    } else if app.machine_of(who).is_some() {
        app.load_work(&None);
    }
}

/// Why the work cannot be shown at all, with what helps.
pub fn cannot_read(app: &mut App, ui: &mut Ui, who: &Address) -> bool {
    let Some(machine) = app.machine_of(who) else {
        let title = "This agent is not enabled now";
        kit::empty(
            ui,
            icons::ROBOT,
            title,
            "Its work can be read again once it is back.",
        );
        return true;
    };
    if let Some(human) = crate::people::other(machine) {
        let title = format!("Only {human} can read this");
        let help = "What an agent did stays with the Human it belongs to. You see what it \
                    exchanged with others.";
        kit::empty(ui, icons::LOCK, &title, help);
        return true;
    }
    if app.model.is_locked() {
        let help = "What an agent did can hold secrets, so it needs your PIN.";
        kit::empty(ui, icons::LOCK, "Locked", help);
        let unlock = Button::new("Unlock").icon(icons::LOCK_OPEN).primary();
        if ui.vertical_centered(|ui| ui.add(unlock)).inner.clicked() {
            app.overlay = Some(Overlay::Pin(PinPrompt::unlock()));
        }
        return true;
    }
    false
}

/// Why the work of an agent was not read: a sign, that in a few words, and what helps.
pub fn not_read(failure: &Failure, name: &str, on: &Label) -> (&'static str, String, String) {
    match failure.code.as_str() {
        "work.pin_needed" => (
            icons::LOCK,
            "This needs a PIN".to_owned(),
            format!(
                "{name} runs on {on}. What it did can hold secrets, so another machine shows it \
                 only in a room with a PIN."
            ),
        ),
        "login.needed" => (
            icons::LOCK,
            "You are not logged in".to_owned(),
            "What an agent did can hold secrets, so it needs your login.".into(),
        ),
        "work.outdated" => (
            icons::DOWNLOAD_SIMPLE,
            format!("murmur on {on} is too old for this"),
            "Update that machine to see what its agents do.".into(),
        ),
        "work.missing" => (
            icons::HOURGLASS,
            "Nothing to show yet".into(),
            "It appears after the current turn of the agent. If it never does, start the agent \
             again."
                .into(),
        ),
        "work.away" => (
            icons::WIFI_SLASH,
            format!("{on} cannot be reached"),
            "What an agent did stays on its machine. It appears here when that machine is back."
                .into(),
        ),
        _ => {
            let (what, why, fix) = (&failure.message, &failure.why, &failure.fix);
            (
                icons::WARNING_CIRCLE,
                "The work was not loaded".into(),
                text::clean(&format!("{what}. {why}. Fix: {fix}.")),
            )
        }
    }
}

/// Why there is nothing yet, or why it could not be read.
fn nothing_read(app: &mut App, ui: &mut Ui, who: &Address, name: &str) -> bool {
    let Some(track) = app.work.track(&None) else {
        return true;
    };
    let Some(stuck) = &track.stuck else {
        if !track.is_loaded {
            kit::loading(ui, &format!("Reading what {name} did"));
        }
        return !track.is_loaded;
    };
    let Some(machine) = app.machine_of(who).cloned() else {
        return true;
    };
    if !track.pieces.is_empty() {
        return false;
    }
    let failure = stuck.failure.clone();
    let (glyph, title, help) = not_read(&failure, name, &machine.name);
    kit::empty(ui, glyph, &title, &help);
    let blocked = app.model.blocked();
    let has_pin = app.model.status.as_ref().is_some_and(|s| s.pin_set);
    ui.vertical_centered(|ui| {
        if failure.code == "work.pin_needed" && !has_pin {
            let set = Button::new("Set a PIN").icon(icons::LOCK).primary();
            if ui.add(set.blocked(blocked)).clicked() {
                app.overlay = Some(Overlay::Pin(PinPrompt::edit(PinChange::Set)));
            }
            return;
        }
        if failure.code == "login.needed" {
            let log_in = Button::new("Log in").icon(icons::LOCK_OPEN).primary();
            if ui.add(log_in.blocked(blocked)).clicked() {
                login::hold(&mut app.overlay, None, &failure.code);
            }
            return;
        }
        if failure.code == "work.outdated" {
            fleet::update_button(app, ui, &machine);
            fleet::too_old_part(app, ui, &machine);
        }
        if ui.add(Button::new("Try again").blocked(blocked)).clicked() {
            app.retry_work(&None);
        }
    });
    true
}
