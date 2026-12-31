//! The rows of the first screen, each of which leads to a place in a room.

use eframe::egui::{Align, Id, Label, Layout, RichText, Ui, text::LayoutJob};
use murmur_core::{Address, Recipient};
use murmur_proto::{
    AgentInfo, AgentStatus, Event, InboxItem, MachineInfo, RoomInfo, Status, Waiting,
};

use super::{
    conversations, guide, home,
    joining::{self, Missing},
};
use crate::{
    app::{App, View},
    icons,
    inbox::{answerer, key_of},
    kit::{self, Button, Row},
    names, people,
    place::{MAX_RECENT, Spot},
    text::{self, one_line, plural},
    theme::{self, Actor, Palette, Tone},
    whose::Named,
};

const LEAST: f32 = 48.0;
/// The same for a finger.
const LEAST_SMALL: f32 = 52.0;
/// Above and below the contents of a row.
const PADDING: f32 = 6.0;
/// How many of those at work are shown.
const MAX_WORKING: usize = 5;
const SMALL_LINE: f32 = 16.0;
const LINE: f32 = 18.0;

/// Rows one below the other, without anything between them.
pub fn list(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        contents(ui);
    });
}

/// Returns whether it was chosen. It says why if its room cannot be shown
/// now.
fn row(app: &App, ui: &mut Ui, room: &str, line: &Row<'_>, contents: impl FnOnce(&mut Ui)) -> bool {
    let reason = app.cannot_go(room);
    let line = Row {
        height: line.height.max(match theme::is_small(ui) {
            true => LEAST_SMALL,
            false => LEAST,
        }),
        bleed: kit::PADDING,
        ..*line
    };
    let response = kit::row(ui, &line, |ui| {
        if reason.is_some() {
            ui.set_opacity(0.6);
        }
        contents(ui);
    });
    match reason {
        Some(reason) => {
            kit::tip(response, reason);
            false
        }
        None => response.clicked(),
    }
}

/// Text of a few lines, and how high it is.
fn few_lines(ui: &Ui, text: String, color: eframe::egui::Color32, width: f32) -> (LayoutJob, f32) {
    let mut job = LayoutJob::simple(text, theme::regular(theme::SMALL), color, width);
    job.wrap.max_rows = 2;
    let height = ui.painter().layout_job(job.clone()).size().y;
    (job, height)
}

/// Where the Human was last, without those that are in the list of who works now,
/// if there is one.
/// On a small window one line has to do while something waits.
pub fn places(app: &mut App, ui: &mut Ui, waiting: usize, has_working: bool) {
    let status = app.model.status.clone();
    let working: Vec<_> = at_work(status.as_deref())
        .take(if has_working { MAX_WORKING } else { 0 })
        .map(|(machine, agent)| Recipient::Agent(names::address(machine, agent)))
        .collect();
    let is_known = |spot: &&Spot| match (&spot.who, app.is_here(&spot.room)) {
        (Some(who), true) => {
            let has_messages = app.model.sorted.thread(who).is_some();
            let is_there = app.model.recipients().contains(who);
            !working.contains(who) && (is_there || has_messages && !app.model.is_removed(who))
        }
        _ => app.rooms().iter().any(|room| room.id == spot.room),
    };
    let known: Vec<_> = app.recent.iter().filter(is_known).cloned().collect();
    if known.is_empty() {
        return;
    }
    let most = match theme::is_small(ui) && waiting > 0 {
        true => 1,
        false => MAX_RECENT,
    };
    kit::section_title(ui, "Continue", |_| {});
    let mut chosen = None;
    list(ui, |ui| {
        for spot in known.into_iter().take(most) {
            if place(app, ui, &spot) {
                chosen = Some(spot);
            }
        }
    });
    ui.add_space(home::AFTER);
    if let Some(spot) = chosen {
        app.go_to(ui.ctx(), spot);
    }
}

fn place(app: &App, ui: &mut Ui, spot: &Spot) -> bool {
    let is_here = app.is_here(&spot.room);
    let named = match &spot.who {
        Some(Recipient::Agent(agent)) => app.named_in(&spot.room, agent),
        Some(group) => only(group.to_string()),
        None => only(spot.view.name().to_owned()),
    };
    let title = named.words();
    let talk = match is_here {
        true => Some(&app.talk),
        false => app.elsewhere.get(&spot.room),
    };
    let mut about = Vec::new();
    if let Some(who) = &spot.who {
        let draft = talk.and_then(|talk| talk.drafts.get(who));
        if draft.is_some_and(|draft| !draft.is_empty()) {
            about.push("Draft".to_owned());
        }
    }
    if app.rooms().len() > 1 {
        about.push(app.room_called(&spot.room));
    }
    let about = about.join(" · ");
    let (glyph, tone) = match &spot.who {
        Some(who) if is_here || matches!(who, Recipient::Group(_)) => {
            conversations::glyph(app, who)
        }
        Some(_) => (icons::ROBOT, Tone::Plain),
        None => (spot.view.icon(), Tone::Plain),
    };
    let line = Row {
        id: Id::unique(("continue", &spot.room, &spot.who)),
        height: LEAST,
        selected: false,
        bleed: kit::PADDING,
        name: &format!("Continue with {title}, {about}"),
    };
    row(app, ui, &spot.room, &line, |ui| {
        kit::icon(ui, glyph, theme::ICON_LIST, tone);
        kit::agent_name(ui, &named, theme::medium(theme::BODY), "");
        kit::faint(ui, about);
    })
}

/// What is not on a machine.
fn only(title: String) -> Named {
    Named { title, place: None }
}

/// What an agent answered. Returns whether it was chosen.
pub fn answer(app: &App, ui: &mut Ui, entry: &InboxItem) -> bool {
    let (Waiting::Answer { item }, Some((Recipient::Agent(who), _))) =
        (&entry.what, answerer(app, entry))
    else {
        return false;
    };
    let Event::Answer(answer) = &item.event else {
        return false;
    };
    let named = app.named_in(&entry.room, &who);
    let title = format!("{} answered you", named.words());
    let (said, name) = (one_line(&answer.text, 240), &entry.room_name);
    let several = app.rooms().len() > 1;
    let p = Palette::of(ui);
    let width = ui.available_width() - theme::ICON_LIST - 10.0;
    let (said, tall) = few_lines(ui, said, p.soft, width);
    let below = if several { SMALL_LINE + 2.0 } else { 0.0 };
    let line = Row {
        id: Id::unique(("answer", key_of(entry))),
        height: LINE + 2.0 + tall + below + 2.0 * PADDING,
        selected: false,
        bleed: kit::PADDING,
        name: &format!("{title}, {name}: {}", one_line(&answer.text, 200)),
    };
    row(app, ui, &entry.room, &line, |ui| {
        kit::icon_in(ui, icons::ROBOT, theme::ICON_LIST, p.actor(Actor::Agent));
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(PADDING);
            kit::line(ui, LINE, |ui| {
                kit::right(ui, |ui| {
                    let time = item.timestamp.millis;
                    kit::faint(ui, text::when(time, text::now()));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let font = theme::medium(theme::BODY);
                        kit::agent_name(ui, &named, font, "answered you");
                    });
                });
            });
            ui.add(Label::new(said).wrap());
            if several {
                kit::line(ui, SMALL_LINE, |ui| home::whose(app, ui, entry));
            }
        });
    })
}

/// Who is at work now in the room that is shown.
fn at_work(status: Option<&Status>) -> impl Iterator<Item = (&MachineInfo, &AgentInfo)> {
    let machines = status.into_iter().flat_map(|status| &status.machines);
    let online = machines.filter(|machine| machine.online);
    online.flat_map(|machine| {
        let working = |agent: &&AgentInfo| agent.status == AgentStatus::Working;
        let agents = machine.agents.iter().filter(working);
        agents.map(move |agent| (machine, agent))
    })
}

/// Beside what waits.
pub fn working(app: &mut App, ui: &mut Ui) {
    let status = app.model.status.clone();
    let all: Vec<_> = at_work(status.as_deref()).collect();
    if all.is_empty() {
        return;
    }
    let mut wants_all = false;
    kit::section_title(ui, "Working now", |ui| {
        if all.len() > MAX_WORKING {
            let name = format!("All {}", all.len());
            wants_all = ui.add(Button::new(&name).small()).clicked();
        }
    });
    let mut chosen = None;
    list(ui, |ui| {
        for (machine, agent) in all.iter().take(MAX_WORKING) {
            let address = names::address(machine, agent);
            if works(app, ui, &address, agent) {
                chosen = Some(address);
            }
        }
    });
    ui.add_space(home::AFTER);
    if wants_all {
        app.go(View::Agents);
    } else if let Some(agent) = chosen {
        app.open_agent(agent);
    }
}

fn works(app: &App, ui: &mut Ui, address: &Address, agent: &AgentInfo) -> bool {
    let named = app.model.named(address);
    let about = match one_line(&agent.activity, 160) {
        activity if activity.is_empty() => "Working".into(),
        activity => activity,
    };
    let least = if theme::is_small(ui) {
        LEAST_SMALL
    } else {
        LEAST
    };
    let line = Row {
        id: Id::unique(("working", address)),
        height: (LINE + 2.0 + SMALL_LINE + 2.0 * PADDING).max(least),
        selected: false,
        bleed: kit::PADDING,
        name: &format!("{}, {address}, {about}", named.title),
    };
    let response = kit::row(ui, &line, |ui| {
        kit::icon(ui, icons::LIGHTNING, theme::ICON_LIST, Tone::Agent);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space((ui.available_height() - LINE - SMALL_LINE - 2.0) / 2.0);
            kit::line(ui, LINE, |ui| {
                kit::agent_name(ui, &named, theme::medium(theme::BODY), "");
            });
            let small = theme::regular(theme::SMALL);
            kit::text(ui, about, small, Some(Tone::Agent));
        });
    });
    let since = text::lasting("Working", agent.since, text::now());
    response
        .on_hover_text(format!("{address}\n{since}"))
        .clicked()
}

pub fn rooms(app: &mut App, ui: &mut Ui) {
    let all = app.rooms().to_vec();
    if all.is_empty() {
        return;
    }
    let several = all.len() > 1;
    let title = if several { "Rooms" } else { "Room" };
    kit::section_title(ui, title, |_| {});
    let mut chosen = None;
    list(ui, |ui| {
        for one in &all {
            if room(app, ui, one, several) {
                chosen = Some(one.id.clone());
            }
        }
    });
    let is_loaded = app.model.status.is_some();
    if is_loaded && app.model.agents().next().is_none() && !guide::is_on_home(app) {
        joining::explain(ui, &Missing::Agents, &joining::command(&app.model));
    }
    if let Some(room) = chosen {
        let spot = Spot {
            room,
            view: View::Agents,
            who: None,
        };
        app.go_to(ui.ctx(), spot);
    }
}

fn room(app: &App, ui: &mut Ui, room: &RoomInfo, several: bool) -> bool {
    let p = Palette::of(ui);
    let mark = people::mark(room);
    let new = app.inbox.new_answers();
    let new = new.iter().filter(|entry| entry.room == room.id);
    let machines = plural(room.machines as u64, "machine", "machines");
    let mut about = format!("{machines}, {} online", room.online);
    match new.count() {
        0 => {}
        new => about += &format!(" · {}", plural(new as u64, "new answer", "new answers")),
    }
    let waiting = match room.waiting {
        0 => None,
        count => Some(format!("{count} waiting")),
    };
    let badge = waiting.as_ref().map_or(0.0, |word| {
        let font = theme::medium(theme::SMALL);
        let word = ui.painter().layout_no_wrap(word.clone(), font, p.warn);
        word.size().x + theme::ICON_SMALL + 27.0
    });
    let width = ui.available_width() - theme::ICON_LIST - 10.0 - badge;
    let color = p.faint;
    let (facts, tall) = few_lines(ui, about.clone(), color, width);
    let name = [
        Some(room.name.to_string()),
        mark.clone(),
        Some(about),
        waiting.clone(),
    ];
    let name = name.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let height = LINE + 2.0 + tall;
    let line = Row {
        id: Id::unique(("room", &room.id)),
        height: height + 2.0 * PADDING,
        selected: room.is_shown && several,
        bleed: kit::PADDING,
        name: &name,
    };
    row(app, ui, &room.id, &line, |ui| {
        let color = if mark.is_some() { p.guest } else { p.soft };
        kit::icon_in(ui, icons::STACK, theme::ICON_LIST, color);
        kit::right(ui, |ui| {
            if let Some(waiting) = &waiting {
                kit::badge(ui, icons::BELL_RINGING, waiting, Tone::Warn);
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space((ui.available_height() - height) / 2.0);
                kit::line(ui, LINE, |ui| {
                    let mark = mark.map(|mark| {
                        let mark = RichText::new(mark).font(theme::regular(theme::SMALL));
                        mark.color(p.guest)
                    });
                    kit::text(ui, room.name.as_str(), theme::medium(theme::BODY), None);
                    if let Some(mark) = mark {
                        ui.add(Label::new(mark).truncate());
                    }
                });
                ui.add(Label::new(facts).wrap());
            });
        });
    })
}
