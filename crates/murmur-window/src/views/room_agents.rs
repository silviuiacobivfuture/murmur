//! Who works in the room: the agents of each project, those without one, and those
//! of others. Each line opens its agent.

use eframe::egui::{Align, Id, Layout, Ui};
use murmur_core::{Address, Policy};
use murmur_proto::{Status, TaskInfo, TaskState};

use super::{home_rows, joining, reach};
use crate::{
    app::App,
    icons,
    kit::{self, Row},
    look, moving, names, people,
    text::{self, one_line},
    theme::{self, Tone},
};

const LINE: f32 = 18.0;
const TITLE: f32 = 24.0;
const PADDING: f32 = 9.0;

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let now = &status.settings;
    if now.agents.is_empty() {
        kit::block(ui, |ui| {
            kit::note(ui, "No agent of yours is in this room yet.");
            joining::begin(app, ui, None);
        });
    }
    let mut left: Vec<_> = now.agents.iter().collect();
    left.sort_by_key(|one| status.lead.as_ref() != Some(&one.agent));
    let mut projects: Vec<_> = now.projects.iter().collect();
    projects.sort_by(|one, other| one.key.cmp(&other.key));
    for project in projects {
        let of = |one: &&murmur_proto::Work| one.project.as_ref() == Some(&project.key);
        let agents: Vec<_> = left.extract_if(.., |one| of(one)).collect();
        let agents: Vec<_> = agents.iter().map(|one| one.agent.clone()).collect();
        let title = format!("{} · {}", project.key, one_line(&project.name, 60));
        group(app, ui, &title, &agents);
    }
    let left: Vec<_> = left.iter().map(|one| one.agent.clone()).collect();
    group(app, ui, "Without a project", &left);
    let foreign = status.machines.iter().filter(|machine| machine.is_foreign);
    let foreign = foreign.flat_map(|machine| {
        let agents = machine.agents.iter();
        agents.map(move |agent| names::address(machine, agent))
    });
    group(app, ui, "Of others", &foreign.collect::<Vec<_>>());
    if people::guest(status).is_none() {
        kit::section(
            ui,
            "New agents start with",
            |_| {},
            |ui| {
                super::tuning::new_agents(app, ui);
            },
        );
    }
}

fn group(app: &mut App, ui: &mut Ui, title: &str, agents: &[Address]) {
    if agents.is_empty() {
        return;
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        kit::section_title(ui, title, |_| {});
        home_rows::list(ui, |ui| {
            for who in agents {
                line(app, ui, who);
            }
        });
    });
}

/// The task that an agent has now: what it works on, or what it reviews.
pub fn task_of<'a>(app: &'a App, who: &Address) -> Option<&'a TaskInfo> {
    let has = |task: &&TaskInfo| match task.state {
        TaskState::InWork => task.worker.as_ref() == Some(who),
        TaskState::Review => task.reviewer.as_ref() == Some(who),
        _ => false,
    };
    app.tasks().iter().find(has)
}

/// Its state and since when, and what it does.
fn doing(app: &App, who: &Address) -> (String, Option<String>) {
    let Some((machine, agent)) = app.model.agent(who) else {
        return ("Not enabled now".into(), None);
    };
    let state = look::agent_of(machine, agent).word;
    let since = text::lasting(&state, agent.since, text::now());
    let task = task_of(app, who);
    let task = task.map(|task| format!("{} {}", task.key, text::plain_line(&task.title, 80)));
    let activity = text::plain_line(&agent.activity, 120);
    let activity = Some(activity).filter(|activity| !activity.is_empty());
    (since, task.or(activity))
}

/// Where it runs, and who reaches it if this Human decides that.
fn place(app: &App, who: &Address) -> (String, Option<Policy>) {
    let Some((machine, agent)) = app.model.agent(who) else {
        return (who.machine.to_string(), None);
    };
    let away = if machine.online { "" } else { ", offline" };
    let place = format!("{}{away}", machine.name);
    let reach = (!machine.is_foreign).then(|| reach::of(app, machine, agent, who).0);
    (place, reach)
}

fn line(app: &mut App, ui: &mut Ui, who: &Address) {
    let is_lead = app.model.is_lead(who);
    let found = app.model.agent(who);
    let look = found.map(|(machine, agent)| look::agent_of(machine, agent));
    let (glyph, tone) = look.map_or((icons::WARNING, Tone::Warn), |look| (look.icon, look.tone));
    let other = found.and_then(|(machine, _)| people::other(machine));
    let other = other.map(str::to_owned);
    let (since, task) = doing(app, who);
    let (place, policy) = place(app, who);
    let mut about = vec![since];
    about.extend(task);
    let about = about.join(" · ");
    let mut below = vec![place];
    below.extend(policy.map(|policy| reach::sentence(policy).to_owned()));
    if is_lead {
        below.insert(1, "Covers all projects".into());
    }
    let below_name = below.join(" · ");
    // Who reaches it is never cut off, so it gets a line of its own where it is narrow.
    let sentence = match theme::is_small(ui) && policy.is_some() {
        true => below.pop(),
        false => None,
    };
    let below = below.join(" · ");
    let lines = if sentence.is_some() { 3.0 } else { 2.0 };
    let roles = app.model.work_of(who).map(|work| work.roles.clone());
    let roles: Option<Vec<_>> = roles.map(|all| all.iter().map(|role| role.word()).collect());
    let mut name = vec![format!("Open {}", app.model.title(who)), who.to_string()];
    name.extend(is_lead.then(|| "lead".to_owned()));
    name.extend(roles.iter().flatten().map(|role| (*role).to_owned()));
    name.extend([about.clone(), below_name]);
    let row = Row {
        id: Id::unique(("room agent", who)),
        height: TITLE + lines * (LINE + 2.0) + 2.0 * PADDING,
        selected: false,
        bleed: kit::PADDING,
        name: &name.join(", "),
    };
    let named = app.model.named_fully(who);
    let pressed = kit::row(ui, &row, |ui| {
        kit::icon(ui, glyph, theme::ICON_LIST, tone);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(PADDING);
            kit::line(ui, TITLE, |ui| {
                kit::right(ui, |ui| {
                    match roles.as_deref() {
                        None => {}
                        Some([]) if is_lead => {}
                        Some([]) => {
                            kit::faint(ui, "No role yet");
                        }
                        Some(roles) => {
                            // Put from the right, so the last one first.
                            let roles: Vec<_> = roles.iter().rev().copied().collect();
                            kit::role_chips(ui, &roles);
                        }
                    }
                    if is_lead {
                        super::fleet::lead_badge(ui);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let of = other.as_ref().map(|other| format!("of {other}"));
                        let gap = ui.spacing().item_spacing.x;
                        let beside = of
                            .as_ref()
                            .map_or(0.0, |of| kit::badge_width(ui, icons::USER, of) + gap);
                        ui.scope(|ui| {
                            ui.set_max_width((ui.available_width() - beside).max(0.0));
                            kit::agent_name(ui, &named, theme::medium(theme::BODY), "");
                        });
                        if let Some(of) = &of {
                            kit::guest_badge(ui, of);
                        }
                    });
                });
            });
            let small = || theme::regular(theme::SMALL);
            kit::line(ui, LINE, |ui| {
                kit::text(ui, about, small(), None);
            });
            kit::line(ui, LINE, |ui| {
                kit::text(ui, below, small(), Some(Tone::Plain));
            });
            if let Some(sentence) = sentence {
                kit::line(ui, LINE, |ui| {
                    kit::text(ui, sentence, small(), Some(Tone::Plain));
                });
            }
        });
    });
    moving::agent_shown(ui, pressed.rect, who);
    if pressed.clicked() {
        app.open_about(who.clone());
    }
}
